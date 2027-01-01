use sherpa_onnx::*;
use std::time::Instant;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut c = OfflineRecognizerConfig::default();
    c.model_config.sense_voice = OfflineSenseVoiceModelConfig { model: Some(format!("{}/model.int8.onnx", a[1])), language: Some("auto".into()), use_itn: true };
    c.model_config.tokens = Some(format!("{}/tokens.txt", a[1]));
    c.model_config.num_threads = 4;
    let t = Instant::now();
    let r = OfflineRecognizer::create(&c).expect("create");
    println!("load {:.2}s", t.elapsed().as_secs_f32());
    for f in &a[2..] {
        let w = Wave::read(f).expect("wav");
        let t = Instant::now();
        let s = r.create_stream();
        s.accept_waveform(w.sample_rate(), w.samples());
        r.decode(&s);
        let d: String = f.chars().rev().take(18).collect::<String>().chars().rev().collect();
        println!("{d} {:.2}s {}", t.elapsed().as_secs_f32(), s.get_result().map(|x| x.text).unwrap_or_default());
    }
}
