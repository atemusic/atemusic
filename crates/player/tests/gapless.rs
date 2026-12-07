use player::fmp4::{EditList, InitInfo, Scheme};
use player::gapless::{trim_params, Trimmer};

fn init(edit: Option<EditList>) -> InitInfo {
    InitInfo {
        codec: player::decode::Codec::Aac,
        audio_specific_config: vec![0x12, 0x10],
        sample_rate: 44100,
        channels: 2,
        timescale: 44100,
        movie_timescale: 44100,
        edit,
        scheme: Scheme::None,
        default_kid: None,
        default_iv_size: 0,
        constant_iv: None,
        pattern: None,
        default_sample_duration: 1024,
        default_sample_size: 0,
    }
}

#[test]
fn trimmer_drops_priming_and_padding() {
    let mut t = Trimmer::new(2112, Some(44100), 2);
    let mut total = 0usize;
    let mut first: Option<f32> = None;
    let mut frame = 0usize;
    while frame < 50_000 {
        let n = 1024.min(50_000 - frame);
        // Cada frame lleva su índice global en ambos canales.
        let block: Vec<f32> = (frame..frame + n).flat_map(|g| [g as f32, g as f32]).collect();
        let out = t.push(&block);
        if first.is_none() {
            first = out.first().copied();
        }
        total += out.len() / 2;
        frame += n;
    }
    assert_eq!(total, 44_100);
    assert_eq!(first, Some(2112.0));
}

#[test]
fn trimmer_without_edit_is_passthrough() {
    let mut t = Trimmer::new(0, None, 2);
    let block: Vec<f32> = (0..2048).map(|i| i as f32).collect();
    assert_eq!(t.push(&block), block.as_slice());
    assert_eq!(t.push(&block), block.as_slice());
}

#[test]
fn trimmer_handles_priming_split_across_blocks() {
    // 300 frames de priming empujados en bloques de 128: el resultado es el mismo.
    let mut t = Trimmer::new(300, None, 1);
    let mut out = Vec::new();
    let mut frame = 0usize;
    while frame < 1000 {
        let n = 128.min(1000 - frame);
        let block: Vec<f32> = (frame..frame + n).map(|g| g as f32).collect();
        out.extend_from_slice(t.push(&block));
        frame += n;
    }
    assert_eq!(out.len(), 700);
    assert_eq!(out.first(), Some(&300.0));
    assert_eq!(out.last(), Some(&999.0));
}

#[test]
fn trim_params_from_edit_list() {
    let i = init(Some(EditList { media_time: 2112, segment_duration: 441_000 }));
    assert_eq!(trim_params(&i), (2112, Some(441_000)));
}

#[test]
fn trim_params_converts_track_and_movie_timescales() {
    // Pista a 48 kHz con timescale 48000; película a 1000: 500 ms de priming y 2 s válidos.
    let mut i = init(Some(EditList { media_time: 24_000, segment_duration: 2000 }));
    i.sample_rate = 48_000;
    i.timescale = 48_000;
    i.movie_timescale = 1000;
    assert_eq!(trim_params(&i), (24_000, Some(96_000)));
}

#[test]
fn trim_params_without_edit_is_none() {
    assert_eq!(trim_params(&init(None)), (0, None));
}
