//! Reads raw audio with a language pack, to try one or to measure it:
//! `cargo run --release -p speech --example read -- PACK LANGUAGE THREADS AUDIO…`
//! PACK is an unpacked `.tzf` file; AUDIO is 16 kHz mono 32-bit float. Prints a
//! line for each file: seconds of audio, seconds taken, and the words.
use std::path::Path;
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [pack, language, threads, files @ ..] = args.as_slice() else {
        return Err("Usage: read PACK LANGUAGE THREADS AUDIO…".into());
    };
    let reader = speech::Reader::open(Path::new(pack), threads.parse()?)?;
    let show_times = std::env::var_os("TIMES").is_some();
    for file in files {
        let samples: Vec<f32> = std::fs::read(file)?
            .as_chunks::<4>()
            .0
            .iter()
            .map(|bytes| f32::from_le_bytes(*bytes))
            .collect();
        let start = Instant::now();
        let mut reading = reader.read(language)?;
        let mut words = Vec::new();
        for second in samples.chunks(speech::RATE as usize) {
            reading.push(second);
            words.extend(std::iter::from_fn(|| reading.words()).flatten());
        }
        reading.finish();
        words.extend(std::iter::from_fn(|| reading.words()).flatten());
        let took = start.elapsed().as_secs_f64();
        let text: Vec<String> = words
            .iter()
            .map(|word| match show_times {
                true => format!("{}[{:.2}-{:.2}]", word.text, word.start, word.end),
                false => word.text.clone(),
            })
            .collect();
        let length = samples.len() as f64 / f64::from(speech::RATE);
        println!("{length:.2}\t{took:.3}\t{}", text.join(" "));
    }
    Ok(())
}
