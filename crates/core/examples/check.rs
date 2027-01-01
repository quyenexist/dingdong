//! Checks clips made by the `speak` example against their lines.
//! Usage: check <listening_model_dir> <lines.txt> <clips_dir>
use dingdong_core::{audio, listen::Listener};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let listener = Listener::load(args[1].as_ref()).unwrap();
    let lines: Vec<String> = std::fs::read_to_string(&args[2]).unwrap().lines().map(String::from).collect();
    let mut clips: Vec<_> = std::fs::read_dir(&args[3]).unwrap().map(|e| e.unwrap().path()).collect();
    clips.sort();
    let (mut flagged, total) = (0, clips.len());
    for path in clips {
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let index: usize = name.split('-').next().unwrap().parse().unwrap();
        let check = listener.check(&lines[index], &audio::read_wav(&path).unwrap());
        if !check.misheard.is_empty() {
            flagged += 1;
            println!("{name} {:?}\n   {}\n   {}", check.misheard, lines[index], check.heard);
        }
    }
    println!("{flagged} of {total} flagged");
}
