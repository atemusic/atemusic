//! Decodificación AAC-LC (frames crudos, sin ADTS) a PCM f32 entrelazado.

use symphonia::core::audio::{AudioBufferRef, SampleBuffer};
use symphonia::core::errors::Error as SymError;
use symphonia::core::codecs::{CodecParameters, Decoder, DecoderOptions, CODEC_TYPE_AAC, CODEC_TYPE_MP3};
use symphonia::core::formats::Packet;

/// Códec de audio de una pista.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    Aac,
    Mp3,
}

const SAMPLE_RATES: [u32; 13] = [
    96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350,
];

#[derive(Debug, thiserror::Error)]
pub enum DecodeError {
    #[error("invalid AudioSpecificConfig: {0}")]
    BadConfig(String),
    #[error("audio decode error: {0}")]
    Decode(String),
}

pub struct AacDecoder {
    inner: Box<dyn Decoder>,
    sample_rate: u32,
    channels: u16,
    buf: Option<SampleBuffer<f32>>,
}

impl AacDecoder {
    pub fn new(audio_specific_config: &[u8]) -> Result<AacDecoder, DecodeError> {
        let asc = audio_specific_config;
        if asc.len() < 2 {
            return Err(DecodeError::BadConfig("menos de 2 bytes".into()));
        }
        let sfi = (((asc[0] & 0x07) << 1) | (asc[1] >> 7)) as usize;
        let chan_cfg = (asc[1] >> 3) & 0x0f;
        let sample_rate = *SAMPLE_RATES
            .get(sfi)
            .ok_or_else(|| DecodeError::BadConfig(format!("frequency index {sfi}")))?;
        let channels: u16 = match chan_cfg {
            1..=6 => chan_cfg as u16,
            7 => 8,
            c => return Err(DecodeError::BadConfig(format!("channel configuration {c}"))),
        };
        let mut params = CodecParameters::new();
        params
            .for_codec(CODEC_TYPE_AAC)
            .with_sample_rate(sample_rate)
            .with_extra_data(asc.to_vec().into_boxed_slice());
        let inner = symphonia::default::get_codecs()
            .make(&params, &DecoderOptions::default())
            .map_err(|e| DecodeError::BadConfig(e.to_string()))?;
        Ok(AacDecoder { inner, sample_rate, channels, buf: None })
    }

    /// Decodifica un frame AAC crudo; devuelve PCM f32 entrelazado.
    pub fn decode(&mut self, raw_frame: &[u8]) -> Result<Vec<f32>, DecodeError> {
        // Un frame vacío o que empieza con ID_END (0b111) no contiene audio; symphonia
        // lo aceptaría como silencio, pero aquí es un frame corrupto.
        if raw_frame.is_empty() || raw_frame[0] >> 5 == 0b111 {
            return Err(DecodeError::Decode("frame sin elementos de audio".into()));
        }
        let packet = Packet::new_from_slice(0, 0, 0, raw_frame);
        let decoded = self
            .inner
            .decode(&packet)
            .map_err(|e| DecodeError::Decode(e.to_string()))?;
        let (rate, channels, pcm) = interleave(&mut self.buf, decoded);
        self.sample_rate = rate;
        self.channels = channels;
        Ok(pcm)
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }
}

/// Vuelca el audio decodificado a PCM f32 entrelazado reutilizando `buf`;
/// devuelve (frecuencia, canales, PCM).
fn interleave(buf: &mut Option<SampleBuffer<f32>>, decoded: AudioBufferRef<'_>) -> (u32, u16, Vec<f32>) {
    let spec = *decoded.spec();
    let channels = spec.channels.count();
    let needed = decoded.capacity() as u64;
    if buf.as_ref().map_or(true, |b| (b.capacity() as u64) < needed * channels as u64) {
        *buf = Some(SampleBuffer::<f32>::new(needed, spec));
    }
    let buf = buf.as_mut().unwrap();
    buf.copy_interleaved_ref(decoded);
    (spec.rate, channels as u16, buf.samples().to_vec())
}

/// Decodificador de audio para cualquiera de los códecs soportados.
pub enum AudioDecoder {
    Aac(AacDecoder),
    Mp3(Mp3Decoder),
}

impl AudioDecoder {
    /// `asc` solo se usa en AAC; `sample_rate` y `channels` en MP3 hasta el primer frame.
    pub fn new(codec: Codec, asc: &[u8], sample_rate: u32, channels: u16) -> Result<AudioDecoder, DecodeError> {
        match codec {
            Codec::Aac => AacDecoder::new(asc).map(AudioDecoder::Aac),
            Codec::Mp3 => Mp3Decoder::new(sample_rate, channels).map(AudioDecoder::Mp3),
        }
    }

    /// Decodifica un frame crudo; devuelve PCM f32 entrelazado.
    pub fn decode(&mut self, frame: &[u8]) -> Result<Vec<f32>, DecodeError> {
        match self {
            AudioDecoder::Aac(d) => d.decode(frame),
            AudioDecoder::Mp3(d) => d.decode(frame),
        }
    }

    pub fn sample_rate(&self) -> u32 {
        match self {
            AudioDecoder::Aac(d) => d.sample_rate(),
            AudioDecoder::Mp3(d) => d.sample_rate,
        }
    }

    pub fn channels(&self) -> u16 {
        match self {
            AudioDecoder::Aac(d) => d.channels(),
            AudioDecoder::Mp3(d) => d.channels,
        }
    }
}

/// Decodificador MP3 (frames completos con cabecera) a PCM f32 entrelazado.
pub struct Mp3Decoder {
    inner: Box<dyn Decoder>,
    sample_rate: u32,
    channels: u16,
    buf: Option<SampleBuffer<f32>>,
}

impl Mp3Decoder {
    fn new(sample_rate: u32, channels: u16) -> Result<Mp3Decoder, DecodeError> {
        let mut params = CodecParameters::new();
        params.for_codec(CODEC_TYPE_MP3).with_sample_rate(sample_rate);
        let inner = symphonia::default::get_codecs()
            .make(&params, &DecoderOptions::default())
            .map_err(|e| DecodeError::BadConfig(e.to_string()))?;
        Ok(Mp3Decoder { inner, sample_rate, channels, buf: None })
    }

    fn decode(&mut self, frame: &[u8]) -> Result<Vec<f32>, DecodeError> {
        if frame.is_empty() {
            return Err(DecodeError::Decode("empty frame".into()));
        }
        let packet = Packet::new_from_slice(0, 0, 0, frame);
        let decoded = match self.inner.decode(&packet) {
            Ok(d) => d,
            // Frame corrupto: se salta (lo recomendado por symphonia) en vez de fallar el episodio.
            Err(SymError::DecodeError(_)) => return Ok(Vec::new()),
            Err(e) => return Err(DecodeError::Decode(e.to_string())),
        };
        let (rate, channels, pcm) = interleave(&mut self.buf, decoded);
        self.sample_rate = rate;
        self.channels = channels;
        Ok(pcm)
    }
}

/// AudioSpecificConfig de AAC-LC (object type 2) para fuentes ADTS sin extradata.
/// `None` si la frecuencia no es una de las estándar o los canales no son 1..=6 u 8.
pub fn asc_for_lc(sample_rate: u32, channels: u16) -> Option<[u8; 2]> {
    let sfi = SAMPLE_RATES.iter().position(|&r| r == sample_rate)? as u8;
    let chan = match channels {
        1..=6 => channels as u8,
        8 => 7,
        _ => return None,
    };
    Some([(2 << 3) | (sfi >> 1), ((sfi & 1) << 7) | (chan << 3)])
}

/// Construye el AudioSpecificConfig (2 bytes) a partir de una cabecera ADTS.
/// Solo para tests y el ejemplo.
pub fn asc_from_adts(header: &[u8]) -> [u8; 2] {
    let object_type = (header[2] >> 6) + 1; // profile ADTS + 1
    let sfi = (header[2] >> 2) & 0x0f;
    let chan = ((header[2] & 0x01) << 2) | (header[3] >> 6);
    [(object_type << 3) | (sfi >> 1), ((sfi & 1) << 7) | (chan << 3)]
}
