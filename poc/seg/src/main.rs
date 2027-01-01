use jieba_rs::Jieba;
use std::io::{self, BufRead};
// Cost of a light break between two tagged words: lower is a better place.
fn cost(a: (&str, &str), b: (&str, &str)) -> f32 {
    let (aw, at) = a; let (bw, bt) = b;
    if ["的", "了", "过", "着", "吗", "呢", "吧", "啊", "得", "地"].contains(&bw) { return 99.0; }
    if at.starts_with('m') || at.starts_with('p') || at.starts_with('d') || at == "c" { return 30.0; }
    if ["把", "在", "要", "能", "不", "就", "很", "这", "那", "一个", "这个", "那个"].contains(&aw) { return 30.0; }
    if ["在", "把", "就", "和", "但是", "所以", "因为", "我们", "他们"].contains(&bw) || bt.starts_with('p') || bt == "c" { return 0.0; }
    if aw == "了" || aw == "的" { return 3.0; }
    if bt.starts_with('m') || bt.starts_with('r') { return 3.0; }
    if at.starts_with('n') && bt.starts_with('v') { return 5.0; }
    if bt.starts_with('f') { return 99.0; }
    12.0
}
fn main() {
    let j = Jieba::new();
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        let mut out = String::new();
        let mut run = String::new();
        let punct = |c: char| "，。！？、；：,.!?;:".contains(c);
        let mut flush = |run: &mut String, out: &mut String| {
            let t = j.tag(run, true); let n = t.len();
            let len: Vec<f32> = t.iter().map(|x| if x.word.is_ascii() { if x.word.trim().is_empty() { 0.0 } else { 2.0 } } else { x.word.chars().count() as f32 }).collect();
            let total: f32 = len.iter().sum();
            if total <= 9.0 { out.push_str(run); run.clear(); return; }
            let mut best = vec![f32::MAX; n + 1]; let mut from = vec![0; n + 1]; best[0] = 0.0;
            for e in 1..=n { for s in 0..e {
                if best[s] == f32::MAX { continue; }
                let l: f32 = len[s..e].iter().sum();
                let mut c = best[s] + (l - 7.0).powi(2) * if l > 7.0 { 1.0 } else { 0.8 };
                if s > 0 { c += 4.0 + cost((t[s - 1].word, t[s - 1].tag), (t[s].word, t[s].tag)); }
                if c < best[e] { best[e] = c; from[e] = s; }
            } }
            let mut cuts = vec![]; let mut e = n; while e > 0 { cuts.push(from[e]); e = from[e]; }
            for (i, x) in t.iter().enumerate() { if i > 0 && cuts.contains(&i) { out.push('/'); } out.push_str(x.word); }
            run.clear();
        };
        for c in line.chars() { if punct(c) { flush(&mut run, &mut out); out.push(c); } else { run.push(c); } }
        flush(&mut run, &mut out);
        println!("{out}");
    }
}
