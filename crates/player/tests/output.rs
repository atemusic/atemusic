//! Tests de la salida PipeWire. Necesitan un servidor PipeWire; si no hay, se saltan.
use std::time::{Duration, Instant};

use player::output::{OutputError, PipeWireOutput};
use player::sink::AudioSink;

fn open() -> Option<PipeWireOutput> {
    match PipeWireOutput::open(44100, 2) {
        Ok(o) => Some(o),
        Err(e) => {
            eprintln!("SKIP: sin PipeWire ({e})");
            None
        }
    }
}

#[test]
fn paused_sink_write_stalls_within_2s() {
    let Some(mut out) = open() else { return };
    out.configure(44100, 2).unwrap();
    out.pause();
    let silence = vec![0.0f32; 44100 * 2 * 2]; // 2 s estéreo
    let t = Instant::now();
    let r = out.write(&silence);
    let el = t.elapsed();
    assert!(matches!(&r, Err(e) if matches!(e.error, OutputError::Stalled)), "esperaba Stalled, fue {r:?}");
    assert!(el < Duration::from_millis(2500), "tardó {el:?}");
}

#[test]
fn flush_resets_played_frames() {
    let Some(mut out) = open() else { return };
    out.configure(44100, 2).unwrap();
    out.write(&vec![0.0f32; 44100 * 2 / 5]).unwrap(); // 200 ms
    let t = Instant::now();
    while out.played_frames() == 0 && t.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(out.played_frames() > 0, "played_frames no avanza");
    out.flush();
    assert_eq!(out.played_frames(), 0);
}

#[test]
fn flush_works_while_paused() {
    let Some(mut out) = open() else { return };
    out.configure(44100, 2).unwrap();
    out.pause();
    let _ = out.write(&vec![0.0f32; 4410 * 2]);
    out.flush();
    assert_eq!(out.played_frames(), 0);
    out.resume();
}

#[test]
fn configure_other_rate_recreates_stream() {
    let Some(mut out) = open() else { return };
    out.configure(48000, 2).unwrap();
    out.write(&vec![0.0f32; 4800 * 2]).unwrap();
    out.drain();
}
