use player::decode::{asc_for_lc, asc_from_adts, AacDecoder, AudioDecoder, Codec};
use player::test_support::silent_mp3;

/// Devuelve los payloads AAC de un stream ADTS (sin cabecera de 7 bytes).
fn split_adts(data: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos + 7 <= data.len() {
        let len = (((data[pos + 3] & 0x03) as usize) << 11)
            | ((data[pos + 4] as usize) << 3)
            | ((data[pos + 5] as usize) >> 5);
        assert!(len >= 7 && pos + len <= data.len(), "ADTS truncado");
        out.push(&data[pos + 7..pos + len]);
        pos += len;
    }
    out
}

#[test]
fn decodes_one_second_of_sine() {
    let data = include_bytes!("fixtures/sine440.aac");
    let frames = split_adts(data);
    let mut d = AacDecoder::new(&asc_from_adts(&data[..7])).unwrap();
    let pcm: Vec<f32> = frames.iter().flat_map(|f| d.decode(f).unwrap()).collect();
    assert_eq!(d.sample_rate(), 44100);
    assert_eq!(d.channels(), 2);
    let per_ch = pcm.len() / 2;
    assert!((43000..47000).contains(&per_ch), "per_ch = {per_ch}");
    let rms = (pcm.iter().map(|x| x * x).sum::<f32>() / pcm.len() as f32).sqrt();
    assert!(rms > 0.1, "rms = {rms}");
}

#[test]
fn garbage_frame_is_error_not_panic() {
    let mut d = AacDecoder::new(&[0x12, 0x10]).unwrap();
    assert!(d.decode(&[0xff; 3]).is_err());
}

#[test]
fn asc_matches_adts_header() {
    let data = include_bytes!("fixtures/sine440.aac");
    assert_eq!(asc_from_adts(&data[..7]), [0x12, 0x10]);
}

#[test]
fn asc_for_lc_matches_adts_fixture() {
    let data = include_bytes!("fixtures/sine440.aac");
    assert_eq!(asc_for_lc(44100, 2), Some(asc_from_adts(&data[..7])));
    assert_eq!(asc_for_lc(12345, 2), None);
}

#[test]
fn decodes_silent_mp3() {
    let mp3 = silent_mp3(10);
    assert_eq!(mp3.len(), 10 * 417);
    let mut d = AudioDecoder::new(Codec::Mp3, &[], 44100, 2).unwrap();
    let pcm: Vec<f32> = mp3.chunks(417).flat_map(|f| d.decode(f).unwrap()).collect();
    assert_eq!(d.sample_rate(), 44100);
    assert_eq!(d.channels(), 2);
    let per_ch = pcm.len() / 2;
    assert!((9 * 1152..=10 * 1152).contains(&per_ch), "per_ch = {per_ch}");
    assert!(pcm.iter().all(|x| x.abs() < 1e-3));
}

#[test]
fn audio_decoder_aac_equals_aac_decoder() {
    let data = include_bytes!("fixtures/sine440.aac");
    let asc = asc_from_adts(&data[..7]);
    let mut a = AacDecoder::new(&asc).unwrap();
    let mut b = AudioDecoder::new(Codec::Aac, &asc, 44100, 2).unwrap();
    for f in split_adts(data) {
        assert_eq!(a.decode(f).unwrap(), b.decode(f).unwrap());
    }
    assert_eq!((b.sample_rate(), b.channels()), (44100, 2));
}

#[test]
fn mp3_corrupt_frame_is_skipped() {
    let good = silent_mp3(1);
    // Cabecera válida pero frame truncado: symphonia responde `DecodeError("mpa: invalid packet length")`.
    // (Con bitrate inválido `FF FB F0 00` symphonia resincroniza y acaba en un error de E/S, otra vía.)
    let bad = good[..200].to_vec();
    let mut d = AudioDecoder::new(Codec::Mp3, &[], 44100, 2).unwrap();
    for _ in 0..3 {
        assert!(d.decode(&good).is_ok());
    }
    assert!(d.decode(&bad).unwrap().is_empty(), "el frame corrupto debe saltarse");
    assert!(d.decode(&good).is_ok());
    assert_eq!(d.decode(&good).unwrap().len(), 2 * 1152, "sigue decodificando tras el corrupto");
}
