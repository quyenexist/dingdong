//! Writes a script with an installed AI program, to try prompts from a terminal.
//! Usage: write <claude|codex|agy> <chinese|english|mixed> <speakers> <topic> [claude account folder]
use dingdong_core::cli::{Cli, Provider, ProviderView};
use dingdong_core::writer::{Brief, Length, Level, ScriptLanguage, Step, write};
use std::{sync::atomic::AtomicBool, time::Instant};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let provider = match args[1].as_str() {
        "claude" => Provider::Claude,
        "codex" => Provider::Codex,
        _ => Provider::Agy,
    };
    println!("{:?}", ProviderView::check(provider).status);
    let language = match args[2].as_str() {
        "chinese" => ScriptLanguage::Chinese,
        "english" => ScriptLanguage::English,
        _ => ScriptLanguage::Mixed,
    };
    let speakers = args[3].parse().unwrap();
    let brief = Brief { topic: args[4].clone(), language, level: Level::Beginner, speakers, length: Length::Short };
    let start = Instant::now();
    let cli = Cli::open(provider, args.get(5).cloned()).unwrap();
    let women: Vec<bool> = (0..speakers).map(|i| i != 1).collect();
    let result = write(&cli, &brief, &women, &AtomicBool::new(false), &mut |step| {
        let at = start.elapsed().as_secs_f32();
        match step {
            Step::Stage(stage) => println!("{at:.1}s {stage:?}"),
            Step::Lines(lines) => println!("{at:.1}s {} lines", lines.len()),
            Step::Draft(draft) => println!("{at:.1}s {draft:#?}"),
        }
    });
    println!("{:.1}s {result:#?}", start.elapsed().as_secs_f32());
}
