#[path = "support/boxes.rs"]
mod boxes;

use boxes::{bx, cat, full};
use player::fmp4::{parse_fragment, parse_fragment_timed, parse_init, EditList, InitInfo, Mp4Error, Scheme};

fn mdhd(timescale: u32) -> Vec<u8> {
    let mut p = Vec::new();
    p.extend_from_slice(&[0; 8]); // ctime, mtime
    p.extend_from_slice(&timescale.to_be_bytes());
    p.extend_from_slice(&[0; 4]); // duration
    p.extend_from_slice(&[0; 4]); // lang + predefined
    full(b"mdhd", 0, 0, &p)
}

fn esds(asc: &[u8]) -> Vec<u8> {
    let mut dsi = vec![0x05, asc.len() as u8];
    dsi.extend_from_slice(asc);
    let mut dcd = vec![0x04, (13 + dsi.len()) as u8, 0x40, 0x15, 0, 0, 0];
    dcd.extend_from_slice(&[0; 8]);
    dcd.extend_from_slice(&dsi);
    let mut es = vec![0x03, (3 + dcd.len()) as u8, 0, 1, 0];
    es.extend_from_slice(&dcd);
    full(b"esds", 0, 0, &es)
}

fn audio_entry(kind: &[u8; 4], children: &[Vec<u8>]) -> Vec<u8> {
    let mut p = vec![0; 6];
    p.extend_from_slice(&1u16.to_be_bytes());
    p.extend_from_slice(&[0; 8]);
    p.extend_from_slice(&2u16.to_be_bytes()); // channels
    p.extend_from_slice(&16u16.to_be_bytes());
    p.extend_from_slice(&[0; 4]);
    p.extend_from_slice(&(44100u32 << 16).to_be_bytes());
    p.extend_from_slice(&cat(children));
    bx(kind, &p)
}

fn mvhd(timescale: u32) -> Vec<u8> {
    let mut p = vec![0; 8]; // ctime, mtime
    p.extend_from_slice(&timescale.to_be_bytes());
    p.extend_from_slice(&[0; 80]); // duration and the rest of the fixed fields
    full(b"mvhd", 0, 0, &p)
}

/// elst con las entradas `(segment_duration, media_time)`; versión 1 si `version == 1`.
fn elst(version: u8, entries: &[(u64, i64)]) -> Vec<u8> {
    let mut p = (entries.len() as u32).to_be_bytes().to_vec();
    for &(seg, media) in entries {
        if version == 1 {
            p.extend_from_slice(&seg.to_be_bytes());
            p.extend_from_slice(&media.to_be_bytes());
        } else {
            p.extend_from_slice(&(seg as u32).to_be_bytes());
            p.extend_from_slice(&(media as i32).to_be_bytes());
        }
        p.extend_from_slice(&0x0001_0000u32.to_be_bytes()); // media_rate 1.0
    }
    full(b"elst", version, 0, &p)
}

fn init_with(entry: Vec<u8>) -> Vec<u8> {
    init_with_edts(entry, None)
}

fn init_with_edts(entry: Vec<u8>, edts: Option<Vec<u8>>) -> Vec<u8> {
    let mut stsd = 1u32.to_be_bytes().to_vec();
    stsd.extend_from_slice(&entry);
    let stsd = full(b"stsd", 0, 0, &stsd);
    let stbl = bx(b"stbl", &stsd);
    let minf = bx(b"minf", &stbl);
    let mdia = bx(b"mdia", &cat(&[mdhd(44100), minf]));
    let mut trak_parts = vec![mdia];
    if let Some(e) = edts {
        trak_parts.push(e);
    }
    let trak = bx(b"trak", &cat(&trak_parts));
    let mut trex = Vec::new();
    for v in [1u32, 1, 1024, 0, 0] {
        trex.extend_from_slice(&v.to_be_bytes());
    }
    let mvex = bx(b"mvex", &full(b"trex", 0, 0, &trex));
    cat(&[bx(b"ftyp", b"isom\0\0\0\0"), bx(b"moov", &cat(&[mvhd(44100), trak, mvex]))])
}

#[test]
fn parses_elst_v0_and_v1() {
    let entry = || audio_entry(b"mp4a", &[esds(&[0x12, 0x10])]);
    for version in [0u8, 1] {
        let edts = bx(b"edts", &elst(version, &[(441_000, 2112)]));
        let i = parse_init(&init_with_edts(entry(), Some(edts))).unwrap();
        assert_eq!(i.movie_timescale, 44100);
        assert_eq!(i.edit, Some(EditList { media_time: 2112, segment_duration: 441_000 }));
    }
}

#[test]
fn elst_skips_leading_empty_edit() {
    let edts = bx(b"edts", &elst(0, &[(1000, -1), (441_000, 2112)]));
    let i = parse_init(&init_with_edts(audio_entry(b"mp4a", &[esds(&[0x12, 0x10])]), Some(edts))).unwrap();
    assert_eq!(i.edit, Some(EditList { media_time: 2112, segment_duration: 441_000 }));
}

#[test]
fn missing_edts_is_none() {
    let i = parse_init(&init_with(audio_entry(b"mp4a", &[esds(&[0x12, 0x10])]))).unwrap();
    assert_eq!(i.edit, None);
    assert_eq!(i.movie_timescale, 44100);
}

#[test]
fn parses_enca_init() {
    let frma = bx(b"frma", b"mp4a");
    let mut schm = b"cbcs".to_vec();
    schm.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    let schm = full(b"schm", 0, 0, &schm);
    let mut tenc = vec![0, 0x19, 1, 0]; // reserved, crypt1/skip9, protected, iv size 0
    tenc.extend_from_slice(&[7; 16]);
    tenc.push(16);
    tenc.extend_from_slice(&[9; 16]);
    let tenc = full(b"tenc", 1, 0, &tenc);
    let sinf = bx(b"sinf", &cat(&[frma, schm, bx(b"schi", &tenc)]));
    let init = init_with(audio_entry(b"enca", &[esds(&[0x12, 0x10]), sinf]));
    let i = parse_init(&init).unwrap();
    assert_eq!(i.scheme, Scheme::Cbcs);
    assert_eq!(i.default_kid, Some([7; 16]));
    assert_eq!(i.pattern, Some((1, 9)));
    assert_eq!(i.default_iv_size, 0);
    assert_eq!(i.constant_iv, Some(vec![9; 16]));
    assert_eq!(i.audio_specific_config, vec![0x12, 0x10]);
    assert_eq!(i.sample_rate, 44100);
    assert_eq!(i.channels, 2);
    assert_eq!(i.timescale, 44100);
    assert_eq!(i.default_sample_duration, 1024);
}

#[test]
fn parses_clear_mp4a_init() {
    let init = init_with(audio_entry(b"mp4a", &[esds(&[0x12, 0x10])]));
    let i = parse_init(&init).unwrap();
    assert_eq!(i.scheme, Scheme::None);
    assert_eq!(i.default_kid, None);
    assert_eq!(i.audio_specific_config, vec![0x12, 0x10]);
}

fn init_info(iv_size: u8) -> InitInfo {
    InitInfo {
        codec: player::decode::Codec::Aac,
        audio_specific_config: vec![0x12, 0x10],
        sample_rate: 44100,
        channels: 2,
        timescale: 44100,
        movie_timescale: 44100,
        edit: None,
        scheme: Scheme::Cenc,
        default_kid: Some([7; 16]),
        default_iv_size: iv_size,
        constant_iv: None,
        pattern: None,
        default_sample_duration: 1024,
        default_sample_size: 0,
    }
}

fn fragment(senc_samples: &[(&[u8; 8], u16, u32)]) -> Vec<u8> {
    // trun with 2 samples (sizes 3 and 2); data_offset patched below.
    let mut trun = 2u32.to_be_bytes().to_vec();
    trun.extend_from_slice(&0i32.to_be_bytes());
    for s in [3u32, 2] {
        trun.extend_from_slice(&s.to_be_bytes());
    }
    let mut senc = (senc_samples.len() as u32).to_be_bytes().to_vec();
    for (iv, clear, enc) in senc_samples {
        senc.extend_from_slice(*iv);
        senc.extend_from_slice(&1u16.to_be_bytes());
        senc.extend_from_slice(&clear.to_be_bytes());
        senc.extend_from_slice(&enc.to_be_bytes());
    }
    let mut tfhd = 1u32.to_be_bytes().to_vec();
    tfhd.extend_from_slice(&[]);
    let build = |off: i32| {
        let mut t = trun.clone();
        t[4..8].copy_from_slice(&off.to_be_bytes());
        let traf = bx(
            b"traf",
            &cat(&[
                full(b"tfhd", 0, 0x20000, &tfhd),
                full(b"trun", 0, 0x201, &t),
                full(b"senc", 0, 0x2, &senc),
            ]),
        );
        bx(b"moof", &cat(&[full(b"mfhd", 0, 0, &[0; 4]), traf]))
    };
    let moof_len = build(0).len() as i32;
    cat(&[build(moof_len + 8), bx(b"mdat", &[1, 2, 3, 4, 5])])
}

#[test]
fn parses_fragment_samples() {
    let frag = fragment(&[(&[1; 8], 1, 2), (&[2; 8], 0, 2)]);
    let s = parse_fragment(&frag, &init_info(8)).unwrap();
    assert_eq!(s.len(), 2);
    assert_eq!(s[0].data, vec![1, 2, 3]);
    assert_eq!(s[1].data, vec![4, 5]);
    assert_eq!(s[0].subsamples, vec![(1, 2)]);
    assert_eq!(s[1].subsamples, vec![(0, 2)]);
    assert_eq!(s[0].iv.len(), 8);
    assert_eq!(s[0].duration, 1024);
}

#[test]
fn truncated_box_is_error() {
    let mut b = 1000u32.to_be_bytes().to_vec();
    b.extend_from_slice(b"moov");
    b.extend_from_slice(&[0; 12]);
    assert!(matches!(parse_init(&b), Err(Mp4Error::Truncated { .. })));
    assert!(matches!(
        parse_fragment(&b, &init_info(8)),
        Err(Mp4Error::Truncated { .. })
    ));
}

#[test]
fn trun_senc_mismatch_is_error() {
    let frag = fragment(&[(&[1; 8], 1, 2)]);
    let e = parse_fragment(&frag, &init_info(8)).unwrap_err();
    assert!(matches!(e, Mp4Error::SampleCountMismatch { trun: 2, senc: 1 }));
}

/// Fragmento con un trun/senc arbitrario sobre un mdat de 5 bytes.
fn raw_fragment(trun_flags: u32, trun: &[u8], senc: Option<&[u8]>) -> Vec<u8> {
    let tfhd = 1u32.to_be_bytes().to_vec();
    let mut kids = vec![full(b"tfhd", 0, 0x20000, &tfhd), full(b"trun", 0, trun_flags, trun)];
    if let Some(s) = senc {
        kids.push(full(b"senc", 0, 0x2, s));
    }
    let moof = bx(b"moof", &cat(&[full(b"mfhd", 0, 0, &[0; 4]), bx(b"traf", &cat(&kids))]));
    cat(&[moof, bx(b"mdat", &[1, 2, 3, 4, 5])])
}

#[test]
fn subsample_sum_mismatch_is_error() {
    // Muestras de 3 y 2 bytes; la primera declara subsamples que suman 4.
    let frag = fragment(&[(&[1; 8], 1, 3), (&[2; 8], 0, 2)]);
    let e = parse_fragment(&frag, &init_info(8)).unwrap_err();
    assert!(matches!(e, Mp4Error::SubsampleMismatch { sum: 4, len: 3 }));
}

#[test]
fn huge_trun_count_is_rejected_without_iterating() {
    let mut trun = u32::MAX.to_be_bytes().to_vec();
    trun.extend_from_slice(&0i32.to_be_bytes());
    let e = parse_fragment(&raw_fragment(0x201, &trun, None), &init_info(8)).unwrap_err();
    assert!(matches!(e, Mp4Error::Truncated { .. }));
    // Sin campos por muestra: tampoco puede superar el tamaño del fragmento.
    let trun = u32::MAX.to_be_bytes().to_vec();
    let e = parse_fragment(&raw_fragment(0, &trun, None), &init_info(8)).unwrap_err();
    assert!(matches!(e, Mp4Error::Truncated { .. }));
}

#[test]
fn huge_senc_count_is_rejected() {
    let mut trun = 1u32.to_be_bytes().to_vec();
    trun.extend_from_slice(&3u32.to_be_bytes());
    let senc = u32::MAX.to_be_bytes().to_vec();
    let e = parse_fragment(&raw_fragment(0x200, &trun, Some(&senc)), &init_info(8)).unwrap_err();
    assert!(matches!(e, Mp4Error::Truncated { .. }));
}

/// Fragmento mínimo con un `tfdt` (versión 0 o 1) y un trun de una muestra.
fn timed_fragment(version: u8, t: u64) -> Vec<u8> {
    let tfdt = if version == 1 { t.to_be_bytes().to_vec() } else { (t as u32).to_be_bytes().to_vec() };
    let mut trun = 1u32.to_be_bytes().to_vec();
    trun.extend_from_slice(&0i32.to_be_bytes());
    trun.extend_from_slice(&2u32.to_be_bytes());
    let build = |off: i32| {
        let mut tr = trun.clone();
        tr[4..8].copy_from_slice(&off.to_be_bytes());
        let traf = bx(
            b"traf",
            &cat(&[
                full(b"tfhd", 0, 0x20000, &1u32.to_be_bytes()),
                full(b"tfdt", version, 0, &tfdt),
                full(b"trun", 0, 0x201, &tr),
            ]),
        );
        bx(b"moof", &cat(&[full(b"mfhd", 0, 0, &[0; 4]), traf]))
    };
    let moof_len = build(0).len() as i32;
    cat(&[build(moof_len + 8), bx(b"mdat", &[1, 2])])
}

#[test]
fn exposes_tfdt_v0_and_v1() {
    let mut init = init_info(8);
    init.scheme = Scheme::None;
    let f = parse_fragment_timed(&timed_fragment(0, 123_456), &init).unwrap();
    assert_eq!(f.base_decode_time, Some(123_456));
    assert_eq!(f.samples.len(), 1);
    let f = parse_fragment_timed(&timed_fragment(1, 5_000_000_000), &init).unwrap();
    assert_eq!(f.base_decode_time, Some(5_000_000_000));
    // Sin tfdt: None.
    let f = parse_fragment_timed(&fragment(&[(&[1; 8], 1, 2), (&[2; 8], 0, 2)]), &init_info(8)).unwrap();
    assert_eq!(f.base_decode_time, None);
}
