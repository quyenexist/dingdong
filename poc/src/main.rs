use sherpa_onnx::*;
use std::time::Instant;
// args: model_dir out_dir sid_a sid_b sid_c [speed, default 1.0] [silence_scale, default 0.2]
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let d = &a[1];
    let silence_scale: f32 = a.get(7).map_or(0.2, |s| s.parse().unwrap());
    let speed: f32 = a.get(6).map_or(1.0, |s| s.parse().unwrap());
    let p = |f: &str| format!("{d}/{f}");
    let t = Instant::now();
    let config = OfflineTtsConfig {
        model: OfflineTtsModelConfig {
            kokoro: OfflineTtsKokoroModelConfig {
                model: Some(p("model.int8.onnx")),
                voices: Some(p("voices.bin")),
                tokens: Some(p("tokens.txt")),
                lexicon: Some(format!("{},{}", p("lexicon-us-en.txt"), p("lexicon-zh.txt"))),
                length_scale: 1.0,
                ..Default::default()
            },
            num_threads: 4,
            ..Default::default()
        },
        ..Default::default()
    };
    let tts = OfflineTts::create(&config).expect("create");
    println!("load {:.2}s rate {} speakers {}", t.elapsed().as_secs_f32(), tts.sample_rate(), tts.num_speakers());
    let lines = [
        "你好，欢迎来到我们的节目。今天我们聊一聊人工智能。",
        "Thanks for having me! I've been looking forward to this conversation all week.",
        "我觉得这个 project 很有意思，你们打算什么时候开始？",
    ];
    for (i, l) in lines.iter().enumerate() {
        let sid: i32 = a[3 + i].parse().unwrap();
        let t = Instant::now();
        let g = GenerationConfig { sid, speed, silence_scale, ..Default::default() };
        let au = tts.generate_with_config(l, &g, None::<fn(&[f32], f32) -> bool>).expect("gen");
        let e = t.elapsed().as_secs_f32();
        let dur = au.samples().len() as f32 / au.sample_rate() as f32;
        let peak = au.samples().iter().fold(0f32, |m, x| m.max(x.abs()));
        println!("sid {sid} audio {dur:.2}s compute {e:.2}s RTF {:.3} peak {peak:.2}", e / dur);
        au.save(&format!("{}/{i}.wav", a[2]));
    }
}
