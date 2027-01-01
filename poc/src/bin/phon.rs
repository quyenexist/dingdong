use sherpa_onnx::*;
use std::collections::HashMap;
// Mixed Chinese/English: compare the library frontend with phonemes we build ourselves.
// args: model_dir out_dir sid...
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = |f: &str| format!("{}/{f}", a[1]);
    let tts = OfflineTts::create(&OfflineTtsConfig {
        model: OfflineTtsModelConfig { kokoro: OfflineTtsKokoroModelConfig {
            model: Some(p("model.onnx")), voices: Some(p("voices.bin")), tokens: Some(p("tokens.txt")),
            lexicon: Some(format!("{},{}", p("lexicon-us-en.txt"), p("lexicon-zh.txt"))), length_scale: 1.0, ..Default::default() },
            num_threads: 4, ..Default::default() }, ..Default::default() }).expect("create");
    let mut lex: HashMap<String, String> = HashMap::new();
    for f in ["lexicon-us-en.txt", "lexicon-zh.txt"] {
        for l in std::fs::read_to_string(p(f)).unwrap().lines() {
            if let Some((w, ph)) = l.split_once(' ') { lex.entry(w.into()).or_insert_with(|| ph.replace(' ', "")); }
        }
    }
    // Words pre-split by hand, this probe only tests spacing.
    let lines = [
        "我|觉得|这个|project|很|有意思|，|你们|打算|什么|时候|开始|？",
        "请|把|email|发|给|我|，|谢谢|。",
        "我|想|点|一|杯|latte|。",
        "这个|weekend|我们|去|看|电影|吧|。",
    ];
    for sid in &a[3..] { for (i, l) in lines.iter().enumerate() {
        let words: Vec<&str> = l.split('|').collect();
        let build = |mode: u8| -> Vec<i32> {
            let mut s = String::new();
            for w in &words {
                let punct = match *w { "，" => Some(","), "。" => Some("."), "？" => Some("?"), _ => None };
                if let Some(x) = punct { s = s.trim_end().into(); s.push_str(x); s.push(' '); continue; }
                let ph = lex.get(*w).cloned().unwrap_or_else(|| w.chars().map(|c| lex[&c.to_string()].clone()).collect());
                if mode == 2 || w.is_ascii() { if !s.is_empty() && !s.ends_with(' ') { s.push(' '); } s.push_str(&ph); s.push(' '); } else { s.push_str(&ph); }
            }
            s.trim_end().chars().map(|c| c as i32).collect()
        };
        for (name, ph) in [("lib", None), ("en-sp", Some(vec![build(1)])), ("all-sp", Some(vec![build(2)]))] {
            let g = GenerationConfig { sid: sid.parse().unwrap(), speed: 0.85, silence_scale: 1.0, phoneme_codepoints: ph,
                extra: Some(HashMap::from([("max_words_in_sentence".to_string(), serde_json::json!(1000)), ("min_words_in_sentence".to_string(), serde_json::json!(1000))])), ..Default::default() };
            let au = tts.generate_with_config(&l.replace('|', ""), &g, None::<fn(&[f32], f32) -> bool>).unwrap();
            au.save(&format!("{}/{i}-{sid}-{name:>6}.wav", a[2]));
        }
    } }
}
