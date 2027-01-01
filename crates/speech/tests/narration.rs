//! Reads real speech with a real pack, on whatever this runs on. Ignored, as
//! it downloads 33 MB: `cargo test --release -p speech -- --ignored --nocapture`.
//! The Speech workflow runs it on every system the app is built for.

use std::path::Path;
use std::process::Command;
use std::time::Instant;

/// A public domain recording of eleven seconds, 16 kHz mono.
const CLIP: &str = "https://raw.githubusercontent.com/ggml-org/whisper.cpp/v1.8.2/samples/jfk.wav";

fn fetch(url: &str, to: &Path) {
    let status = Command::new("curl")
        .args(["-sSfL", "--retry", "3", "-o"])
        .arg(to)
        .arg(url)
        .status()
        .expect("curl runs");
    assert!(status.success(), "{url}");
}

#[test]
#[ignore = "downloads a language pack"]
fn reads_a_speech() {
    let folder = std::env::temp_dir().join("unabridged-speech-narration");
    std::fs::create_dir_all(&folder).unwrap();
    let pack = speech::packs_for("en-US").next().unwrap();
    let (packed, unpacked) = (folder.join("pack.gz"), folder.join("pack.tzf"));
    fetch(&pack.url(), &packed);
    assert_eq!(packed.metadata().unwrap().len(), pack.bytes);
    speech::unpack(pack, &packed, &unpacked).unwrap();
    let clip = folder.join("clip.wav");
    fetch(CLIP, &clip);
    let bytes = std::fs::read(&clip).unwrap();
    let samples: Vec<f32> = bytes[44..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| f32::from(i16::from_le_bytes(*pair)) / 32768.)
        .collect();

    for threads in [1, 2, 4] {
        let reader = speech::Reader::open(&unpacked, threads).unwrap();
        let start = Instant::now();
        let mut reading = reader.read(pack.code("en-US").unwrap()).unwrap();
        for second in samples.chunks(speech::RATE as usize) {
            reading.push(second);
        }
        reading.finish();
        let words: Vec<speech::Word> = std::iter::from_fn(|| reading.words()).flatten().collect();
        let speed = samples.len() as f64 / f64::from(speech::RATE) / start.elapsed().as_secs_f64();
        let text: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
        let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
        println!(
            "{os} {arch}, {threads} threads: {speed:.0}x. {}",
            text.join(" ")
        );
        let text = text.join(" ").to_lowercase();
        assert!(text.contains("ask not what your country can do for you"));
        assert!(words.windows(2).all(|pair| pair[0].start <= pair[1].start));
        assert!(words.iter().all(|word| word.end > word.start));
    }
    std::fs::remove_dir_all(folder).unwrap();
}
