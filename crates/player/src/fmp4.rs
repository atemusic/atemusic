//! Parser de fMP4 (init y fragmentos) con metadatos CENC/CBCS.
//! Toda lectura comprueba límites; ningún dato de entrada provoca pánico.

use crate::decode::Codec;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    None,
    Cenc,
    Cbcs,
}

/// Primera entrada no vacía de `edts/elst`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditList {
    /// Inicio de la presentación en el timescale de la pista (`mdhd`).
    pub media_time: i64,
    /// Duración de la presentación en el timescale de la película (`mvhd`).
    pub segment_duration: u64,
}

impl InitInfo {
    /// Init sin cifrado ni edit list (fuentes de audio plano como ADTS o MP3).
    pub fn plain(codec: Codec, asc: Vec<u8>, sample_rate: u32, channels: u16) -> InitInfo {
        InitInfo {
            codec,
            audio_specific_config: asc,
            sample_rate,
            channels,
            timescale: sample_rate,
            movie_timescale: sample_rate,
            edit: None,
            scheme: Scheme::None,
            default_kid: None,
            default_iv_size: 0,
            constant_iv: None,
            pattern: None,
            default_sample_duration: 0,
            default_sample_size: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitInfo {
    pub codec: Codec,
    pub audio_specific_config: Vec<u8>,
    pub sample_rate: u32,
    pub channels: u16,
    pub timescale: u32,
    pub movie_timescale: u32,
    pub edit: Option<EditList>,
    pub scheme: Scheme,
    pub default_kid: Option<[u8; 16]>,
    pub default_iv_size: u8,
    pub constant_iv: Option<Vec<u8>>,
    pub pattern: Option<(u8, u8)>,
    pub default_sample_duration: u32,
    pub default_sample_size: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sample {
    pub data: Vec<u8>,
    pub iv: Vec<u8>,
    pub subsamples: Vec<(u16, u32)>,
    pub duration: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mp4Error {
    Truncated { kind: String },
    Missing(&'static str),
    SampleCountMismatch { trun: usize, senc: usize },
    Unsupported(String),
    SubsampleMismatch { sum: u64, len: usize },
}

impl fmt::Display for Mp4Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Mp4Error::Truncated { kind } => write!(f, "mp4 truncado en '{kind}'"),
            Mp4Error::Missing(what) => write!(f, "mp4: falta {what}"),
            Mp4Error::SampleCountMismatch { trun, senc } => {
                write!(f, "trun tiene {trun} muestras y senc {senc}")
            }
            Mp4Error::Unsupported(s) => write!(f, "mp4 no soportado: {s}"),
            Mp4Error::SubsampleMismatch { sum, len } => {
                write!(f, "los subsamples suman {sum} bytes y la muestra tiene {len}")
            }
        }
    }
}

impl std::error::Error for Mp4Error {}

fn trunc(kind: &str) -> Mp4Error {
    Mp4Error::Truncated { kind: kind.to_string() }
}

/// Lector secuencial con límites comprobados.
struct Rd<'a> {
    buf: &'a [u8],
    pos: usize,
    kind: &'a str,
}

impl<'a> Rd<'a> {
    fn new(buf: &'a [u8], kind: &'a str) -> Self {
        Rd { buf, pos: 0, kind }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], Mp4Error> {
        let end = self.pos.checked_add(n).ok_or_else(|| trunc(self.kind))?;
        let s = self.buf.get(self.pos..end).ok_or_else(|| trunc(self.kind))?;
        self.pos = end;
        Ok(s)
    }
    fn skip(&mut self, n: usize) -> Result<(), Mp4Error> {
        self.take(n).map(|_| ())
    }
    fn u8(&mut self) -> Result<u8, Mp4Error> {
        Ok(self.take(1)?.first().copied().unwrap_or(0))
    }
    fn u16(&mut self) -> Result<u16, Mp4Error> {
        let b = self.take(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Result<u32, Mp4Error> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn u64(&mut self) -> Result<u64, Mp4Error> {
        let b = self.take(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(b);
        Ok(u64::from_be_bytes(a))
    }
    fn rest(&mut self) -> &'a [u8] {
        let s = self.buf.get(self.pos..).unwrap_or(&[]);
        self.pos = self.buf.len();
        s
    }
    /// version y flags de una FullBox.
    fn full(&mut self) -> Result<(u8, u32), Mp4Error> {
        let v = self.u32()?;
        Ok(((v >> 24) as u8, v & 0x00FF_FFFF))
    }
}

struct BoxRef<'a> {
    kind: [u8; 4],
    /// Desplazamiento absoluto del inicio de la caja en el buffer padre.
    start: usize,
    payload: &'a [u8],
}

/// Acota un contador leído del fichero antes de iterar o reservar memoria:
/// `count * min_bytes` debe caber en `remaining`; si las entradas no ocupan
/// bytes (`min_bytes == 0`), `count` no puede superar `fallback_limit`.
fn check_count(count: u32, min_bytes: usize, remaining: usize, fallback_limit: usize, kind: &str) -> Result<usize, Mp4Error> {
    let count = count as usize;
    let ok = if min_bytes == 0 {
        count <= fallback_limit
    } else {
        count.checked_mul(min_bytes).is_some_and(|n| n <= remaining)
    };
    if ok {
        Ok(count)
    } else {
        Err(trunc(kind))
    }
}

fn kind_str(k: &[u8; 4]) -> String {
    k.iter().map(|&c| if c.is_ascii_graphic() { c as char } else { '?' }).collect()
}

/// Itera las cajas de un buffer; devuelve error si alguna está truncada.
fn boxes(buf: &[u8]) -> Result<Vec<BoxRef<'_>>, Mp4Error> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < buf.len() {
        let mut r = Rd::new(buf.get(pos..).unwrap_or(&[]), "box header");
        let size32 = r.u32()?;
        let k = r.take(4)?;
        let kind = [k[0], k[1], k[2], k[3]];
        let mut hdr = 8usize;
        let size: u64 = match size32 {
            0 => (buf.len() - pos) as u64,
            1 => {
                hdr = 16;
                r.u64()?
            }
            n => n as u64,
        };
        let name = kind_str(&kind);
        let remaining = (buf.len() - pos) as u64;
        if size < hdr as u64 || size > remaining {
            return Err(trunc(&name));
        }
        let size = size as usize;
        let payload = buf.get(pos + hdr..pos + size).ok_or_else(|| trunc(&name))?;
        out.push(BoxRef { kind, start: pos, payload });
        pos += size;
    }
    Ok(out)
}

fn find<'a>(list: &'a [BoxRef<'a>], kind: &[u8; 4]) -> Option<&'a BoxRef<'a>> {
    list.iter().find(|b| &b.kind == kind)
}

fn child<'a>(payload: &'a [u8], kind: &[u8; 4]) -> Result<Option<&'a [u8]>, Mp4Error> {
    Ok(boxes(payload)?.into_iter().find(|b| &b.kind == kind).map(|b| b.payload))
}

fn need<'a>(payload: &'a [u8], kind: &[u8; 4], name: &'static str) -> Result<&'a [u8], Mp4Error> {
    child(payload, kind)?.ok_or(Mp4Error::Missing(name))
}

/// Longitud variable de descriptores MPEG-4 (hasta 4 bytes).
fn desc_len(r: &mut Rd) -> Result<usize, Mp4Error> {
    let mut len = 0usize;
    for _ in 0..4 {
        let b = r.u8()?;
        len = (len << 7) | (b & 0x7F) as usize;
        if b & 0x80 == 0 {
            return Ok(len);
        }
    }
    Ok(len)
}

fn parse_esds(payload: &[u8]) -> Result<Vec<u8>, Mp4Error> {
    let mut r = Rd::new(payload, "esds");
    r.full()?;
    // ES_Descriptor (0x03)
    if r.u8()? != 0x03 {
        return Err(Mp4Error::Unsupported("esds sin ES_Descriptor".into()));
    }
    desc_len(&mut r)?;
    r.skip(2)?; // ES_ID
    let flags = r.u8()?;
    if flags & 0x80 != 0 {
        r.skip(2)?;
    }
    if flags & 0x40 != 0 {
        let n = r.u8()? as usize;
        r.skip(n)?;
    }
    if flags & 0x20 != 0 {
        r.skip(2)?;
    }
    // DecoderConfigDescriptor (0x04)
    if r.u8()? != 0x04 {
        return Err(Mp4Error::Missing("DecoderConfigDescriptor"));
    }
    desc_len(&mut r)?;
    r.skip(13)?; // objectType, streamType, bufferSize, maxBitrate, avgBitrate
    // DecoderSpecificInfo (0x05)
    if r.u8()? != 0x05 {
        return Err(Mp4Error::Missing("DecoderSpecificInfo"));
    }
    let n = desc_len(&mut r)?;
    Ok(r.take(n)?.to_vec())
}

/// Lee la primera entrada no vacía de `elst` dentro de `edts`, o `None` si no hay.
fn parse_elst(edts: &[u8]) -> Result<Option<EditList>, Mp4Error> {
    let Some(payload) = child(edts, b"elst")? else {
        return Ok(None);
    };
    let mut r = Rd::new(payload, "elst");
    let (ver, _) = r.full()?;
    let raw_count = r.u32()?;
    let entry_min = if ver == 1 { 20 } else { 12 };
    let count = check_count(raw_count, entry_min, r.buf.len().saturating_sub(r.pos), payload.len(), "elst")?;
    for _ in 0..count {
        let (segment_duration, media_time) = if ver == 1 {
            let s = r.u64()?;
            let m = r.u64()? as i64;
            (s, m)
        } else {
            let s = r.u32()? as u64;
            let m = r.u32()? as i32 as i64;
            (s, m)
        };
        r.skip(4)?; // media_rate
        if media_time == -1 {
            continue; // edición vacía (retardo inicial), no es el contenido
        }
        if media_time < 0 {
            return Err(Mp4Error::Unsupported("edit list con media_time negativo".into()));
        }
        return Ok(Some(EditList { media_time, segment_duration }));
    }
    Ok(None)
}

pub fn parse_init(bytes: &[u8]) -> Result<InitInfo, Mp4Error> {
    let top = boxes(bytes)?;
    let moov = find(&top, b"moov").ok_or(Mp4Error::Missing("moov"))?.payload;

    // mvhd: timescale de la película
    let mut mr = Rd::new(need(moov, b"mvhd", "mvhd")?, "mvhd");
    let (mver, _) = mr.full()?;
    mr.skip(if mver == 1 { 16 } else { 8 })?;
    let movie_timescale = mr.u32()?;

    let trak = need(moov, b"trak", "trak")?;
    let mdia = need(trak, b"mdia", "mdia")?;
    let edit = match child(trak, b"edts")? {
        Some(edts) => parse_elst(edts)?,
        None => None,
    };

    // mdhd
    let mut r = Rd::new(need(mdia, b"mdhd", "mdhd")?, "mdhd");
    let (ver, _) = r.full()?;
    r.skip(if ver == 1 { 16 } else { 8 })?;
    let timescale = r.u32()?;

    // stsd
    let minf = need(mdia, b"minf", "minf")?;
    let stbl = need(minf, b"stbl", "stbl")?;
    let mut r = Rd::new(need(stbl, b"stsd", "stsd")?, "stsd");
    r.full()?;
    if r.u32()? == 0 {
        return Err(Mp4Error::Missing("entrada en stsd"));
    }
    let entry = boxes(r.rest())?.into_iter().next().ok_or(Mp4Error::Missing("entrada en stsd"))?;
    let encrypted = match &entry.kind {
        b"enca" => true,
        b"mp4a" => false,
        other => return Err(Mp4Error::Unsupported(format!("audio entry '{}'", kind_str(other)))),
    };
    let mut er = Rd::new(entry.payload, "audio sample entry");
    er.skip(8)?; // reserved + data_reference_index
    let sver = er.u16()?;
    if sver != 0 {
        return Err(Mp4Error::Unsupported(format!("AudioSampleEntry version {sver}")));
    }
    er.skip(6)?;
    let channels = er.u16()?;
    er.skip(6)?; // samplesize, predefined, reserved
    let sample_rate = er.u32()? >> 16;
    let kids = boxes(er.rest())?;

    let asc = parse_esds(find(&kids, b"esds").ok_or(Mp4Error::Missing("esds"))?.payload)?;

    let mut info = InitInfo {
        codec: Codec::Aac,
        audio_specific_config: asc,
        sample_rate,
        channels,
        timescale,
        movie_timescale,
        edit,
        scheme: Scheme::None,
        default_kid: None,
        default_iv_size: 0,
        constant_iv: None,
        pattern: None,
        default_sample_duration: 0,
        default_sample_size: 0,
    };

    if encrypted {
        let sinf = find(&kids, b"sinf").ok_or(Mp4Error::Missing("sinf"))?.payload;
        let mut sr = Rd::new(need(sinf, b"schm", "schm")?, "schm");
        sr.full()?;
        info.scheme = match sr.take(4)? {
            b"cenc" | b"cens" => Scheme::Cenc,
            b"cbcs" | b"cbc1" => Scheme::Cbcs,
            other => {
                return Err(Mp4Error::Unsupported(format!(
                    "esquema de cifrado '{}'",
                    String::from_utf8_lossy(other)
                )))
            }
        };
        let schi = need(sinf, b"schi", "schi")?;
        let mut tr = Rd::new(need(schi, b"tenc", "tenc")?, "tenc");
        let (tver, _) = tr.full()?;
        tr.skip(1)?;
        let pat = tr.u8()?;
        if tver >= 1 && pat != 0 {
            info.pattern = Some((pat >> 4, pat & 0x0F));
        }
        let protected = tr.u8()?;
        info.default_iv_size = tr.u8()?;
        let mut kid = [0u8; 16];
        kid.copy_from_slice(tr.take(16)?);
        info.default_kid = Some(kid);
        if protected == 1 && info.default_iv_size == 0 {
            let n = tr.u8()? as usize;
            info.constant_iv = Some(tr.take(n)?.to_vec());
        }
    }

    // mvex/trex (opcional)
    if let Some(mvex) = child(moov, b"mvex")? {
        if let Some(trex) = child(mvex, b"trex")? {
            let mut t = Rd::new(trex, "trex");
            t.full()?;
            t.skip(8)?; // track_ID, default_sample_description_index
            info.default_sample_duration = t.u32()?;
            info.default_sample_size = t.u32()?;
        }
    }
    Ok(info)
}

struct Run {
    sizes: Vec<u32>,
    durations: Vec<u32>,
    start: usize,
}

/// Muestras de un fragmento y su `baseMediaDecodeTime` (`tfdt`, en unidades de
/// `InitInfo::timescale`; `None` si el fragmento no lo trae).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fragment {
    pub samples: Vec<Sample>,
    pub base_decode_time: Option<u64>,
}

pub fn parse_fragment(bytes: &[u8], init: &InitInfo) -> Result<Vec<Sample>, Mp4Error> {
    parse_fragment_timed(bytes, init).map(|f| f.samples)
}

pub fn parse_fragment_timed(bytes: &[u8], init: &InitInfo) -> Result<Fragment, Mp4Error> {
    let top = boxes(bytes)?;
    let mut out = Vec::new();
    let mut tfdt = None;
    for moof in top.iter().filter(|b| &b.kind == b"moof") {
        for traf in boxes(moof.payload)?.iter().filter(|b| &b.kind == b"traf") {
            parse_traf(bytes, moof.start, traf.payload, init, &mut out, &mut tfdt)?;
        }
    }
    Ok(Fragment { samples: out, base_decode_time: tfdt })
}

fn parse_traf(
    bytes: &[u8],
    moof_start: usize,
    traf: &[u8],
    init: &InitInfo,
    out: &mut Vec<Sample>,
    tfdt: &mut Option<u64>,
) -> Result<(), Mp4Error> {
    let kids = boxes(traf)?;
    if tfdt.is_none() {
        if let Some(b) = find(&kids, b"tfdt") {
            let mut r = Rd::new(b.payload, "tfdt");
            let (version, _) = r.full()?;
            *tfdt = Some(if version == 1 { r.u64()? } else { u64::from(r.u32()?) });
        }
    }

    // tfhd
    let mut r = Rd::new(find(&kids, b"tfhd").ok_or(Mp4Error::Missing("tfhd"))?.payload, "tfhd");
    let (_, flags) = r.full()?;
    r.skip(4)?; // track_ID
    let mut base = moof_start as u64;
    if flags & 0x1 != 0 {
        base = r.u64()?;
    }
    if flags & 0x2 != 0 {
        r.skip(4)?;
    }
    let mut def_dur = init.default_sample_duration;
    let mut def_size = init.default_sample_size;
    if flags & 0x8 != 0 {
        def_dur = r.u32()?;
    }
    if flags & 0x10 != 0 {
        def_size = r.u32()?;
    }

    // trun(s)
    let mut cursor = base;
    let mut runs = Vec::new();
    for b in kids.iter().filter(|b| &b.kind == b"trun") {
        let mut t = Rd::new(b.payload, "trun");
        let (_, f) = t.full()?;
        let raw_count = t.u32()?;
        let mut start = cursor;
        if f & 0x1 != 0 {
            let off = t.u32()? as i32 as i64;
            start = base
                .checked_add_signed(off)
                .ok_or_else(|| trunc("trun data_offset"))?;
        }
        if f & 0x4 != 0 {
            t.skip(4)?;
        }
        let per_sample = [0x100u32, 0x200, 0x400, 0x800].iter().filter(|m| f & **m != 0).count() * 4;
        let count = check_count(raw_count, per_sample, t.buf.len().saturating_sub(t.pos), bytes.len(), "trun")?;
        let mut sizes = Vec::with_capacity(count);
        let mut durations = Vec::with_capacity(count);
        let mut total = 0u64;
        for _ in 0..count {
            let d = if f & 0x100 != 0 { t.u32()? } else { def_dur };
            let s = if f & 0x200 != 0 { t.u32()? } else { def_size };
            if f & 0x400 != 0 {
                t.skip(4)?;
            }
            if f & 0x800 != 0 {
                t.skip(4)?;
            }
            total += s as u64;
            durations.push(d);
            sizes.push(s);
        }
        cursor = start.checked_add(total).ok_or_else(|| trunc("trun"))?;
        runs.push(Run { sizes, durations, start: usize::try_from(start).map_err(|_| trunc("trun"))? });
    }
    let trun_count: usize = runs.iter().map(|r| r.sizes.len()).sum();

    // senc (opcional)
    let senc = match find(&kids, b"senc") {
        Some(b) => Some(parse_senc(b.payload, init, bytes.len())?),
        None => None,
    };
    if let Some(s) = &senc {
        if s.len() != trun_count {
            return Err(Mp4Error::SampleCountMismatch { trun: trun_count, senc: s.len() });
        }
    }
    let mut senc_iter = senc.map(|v| v.into_iter());

    for run in runs {
        let mut pos = run.start;
        for (size, duration) in run.sizes.iter().zip(run.durations.iter()) {
            let end = pos.checked_add(*size as usize).ok_or_else(|| trunc("mdat"))?;
            let data = bytes.get(pos..end).ok_or_else(|| trunc("mdat"))?.to_vec();
            pos = end;
            let (iv, subsamples) = match senc_iter.as_mut().and_then(|i| i.next()) {
                Some(x) => x,
                None => (init.constant_iv.clone().unwrap_or_default(), Vec::new()),
            };
            if !subsamples.is_empty() {
                let sum: u64 = subsamples.iter().map(|&(c, e)| c as u64 + e as u64).sum();
                if sum != data.len() as u64 {
                    return Err(Mp4Error::SubsampleMismatch { sum, len: data.len() });
                }
            }
            out.push(Sample { data, iv, subsamples, duration: *duration });
        }
    }
    Ok(())
}

type SencEntry = (Vec<u8>, Vec<(u16, u32)>);

fn parse_senc(payload: &[u8], init: &InitInfo, fragment_len: usize) -> Result<Vec<SencEntry>, Mp4Error> {
    let mut r = Rd::new(payload, "senc");
    let (_, flags) = r.full()?;
    let raw_count = r.u32()?;
    let iv_size = init.default_iv_size as usize;
    let min_bytes = iv_size + if flags & 0x2 != 0 { 2 } else { 0 };
    let count = check_count(raw_count, min_bytes, payload.len().saturating_sub(r.pos), fragment_len, "senc")?;
    let mut v = Vec::with_capacity(count);
    for _ in 0..count {
        let iv = if iv_size == 0 {
            init.constant_iv.clone().unwrap_or_default()
        } else {
            r.take(iv_size)?.to_vec()
        };
        let mut subs = Vec::new();
        if flags & 0x2 != 0 {
            let n = r.u16()? as usize;
            for _ in 0..n {
                let clear = r.u16()?;
                let enc = r.u32()?;
                subs.push((clear, enc));
            }
        }
        v.push((iv, subs));
    }
    Ok(v)
}
