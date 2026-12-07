//! Reproduce 1 s del fixture ADTS (seno de 440 Hz) por PipeWire.
use player::decode::{asc_from_adts, AacDecoder};
use player::output::PipeWireOutput;
use player::sink::AudioSink;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let data = include_bytes!("../tests/fixtures/sine440.aac");
    let mut dec = AacDecoder::new(&asc_from_adts(&data[..7]))?;
    let mut out = PipeWireOutput::open(dec.sample_rate(), dec.channels())?;
    out.set_volume(0.5);
    let mut pos = 0;
    while pos + 7 <= data.len() {
        let len = (((data[pos + 3] & 0x03) as usize) << 11)
            | ((data[pos + 4] as usize) << 3)
            | ((data[pos + 5] as usize) >> 5);
        out.write(&dec.decode(&data[pos + 7..pos + len])?)?;
        pos += len;
    }
    out.drain();
    Ok(())
}
