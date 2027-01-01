//! Reads each line of a text file to numbered WAV files.
//! Usage: speak <model_dir> <lines.txt> <out_dir> <voice>...
use dingdong_core::{audio, lexicon::Lexicon, text::chunks, tts::Engine, voices};
use std::{path::Path, sync::atomic::AtomicBool, time::Instant};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let model = Path::new(&args[1]);
    let lexicon = Lexicon::load(model).unwrap();
    let engine = Engine::load(model).unwrap();
    for (i, line) in std::fs::read_to_string(&args[2]).unwrap().lines().enumerate() {
        println!("{:?}", chunks(line).iter().map(|c| (c.text.clone(), lexicon.phonemes(&c.text))).collect::<Vec<_>>());
        for voice in &args[4..] {
            let start = Instant::now();
            let clip =
                engine.speak(line, voices::find(voice).unwrap(), 0.85, &lexicon, &AtomicBool::new(false)).unwrap();
            println!("  {voice} {:.2}s in {:.2}s", audio::seconds(clip.len()), start.elapsed().as_secs_f32());
            audio::write_wav(&Path::new(&args[3]).join(format!("{i:02}-{voice}.wav")), &clip).unwrap();
        }
    }
}
