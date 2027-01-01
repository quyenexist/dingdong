use sherpa_onnx::*;
use std::collections::HashMap;
// Does the library's word limit cause the pause inside a word?
// args: model_dir out_dir sid
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = |f: &str| format!("{}/{f}", a[1]);
    let tts = OfflineTts::create(&OfflineTtsConfig {
        model: OfflineTtsModelConfig {
            kokoro: OfflineTtsKokoroModelConfig {
                model: Some(p("model.onnx")), voices: Some(p("voices.bin")), tokens: Some(p("tokens.txt")),
                lexicon: Some(format!("{},{}", p("lexicon-us-en.txt"), p("lexicon-zh.txt"))),
                length_scale: 1.0, ..Default::default()
            },
            num_threads: 4, ..Default::default()
        },
        ..Default::default()
    }).expect("create");
    let sid: i32 = a[3].parse().unwrap();
    let lines = [
        "我昨天在咖啡馆遇到了一个很久没见的大学同学。",
        "因为昨天晚上睡得太晚所以今天早上起不来了真的很不好意思。",
        "你好，今天我们聊一聊人工智能，你觉得怎么样？",
        "我觉得这个 project 很有意思，你们打算什么时候开始？",
    ];
    for (i, l) in lines.iter().enumerate() {
        for (name, extra) in [("default", None), ("whole", Some(HashMap::from([
            ("max_words_in_sentence".to_string(), serde_json::json!(1000)),
            ("min_words_in_sentence".to_string(), serde_json::json!(1000)),
        ])))] {
            let g = GenerationConfig { sid, speed: 0.85, silence_scale: 1.0, extra, ..Default::default() };
            let au = tts.generate_with_config(l, &g, None::<fn(&[f32], f32) -> bool>).unwrap();
            let sr = au.sample_rate() as usize; let s = au.samples();
            let hop = sr / 100; let quiet: Vec<bool> = s.chunks(hop).map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt() < 0.006).collect();
            let mut gaps = vec![]; let mut n = 0;
            for (k, q) in quiet.iter().enumerate() { if *q { n += 1 } else { if n >= 8 && k > n { gaps.push(format!("{:.2}s@{:.2}", n as f32 / 100.0, (k - n) as f32 / 100.0)); } n = 0 } }
            println!("{i} {name:8} {:.2}s gaps {}", s.len() as f32 / sr as f32, gaps.join(" "));
            au.save(&format!("{}/{i}-{name}-{sid}.wav", a[2]));
        }
    }
}
