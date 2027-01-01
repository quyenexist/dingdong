//! Joins synthesized chunks into clips and clips into a conversation.
use crate::{Result, user};
use std::path::Path;
use std::process::Command;

pub const SAMPLE_RATE: u32 = 24_000;
const FRAME: usize = SAMPLE_RATE as usize / 100;
/// Frames quieter than this at either end of a chunk count as silence.
const SILENCE: f32 = 0.006;
/// Silent frames kept at each end, so soft consonants are not clipped.
const KEEP_FRAMES: usize = 3;
const TARGET_RMS: f32 = 0.1;
const PEAK: f32 = 0.89;

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|x| x * x).sum::<f32>() / samples.len().max(1) as f32).sqrt()
}

pub fn silence(seconds: f32) -> Vec<f32> {
    vec![0.0; (seconds.max(0.0) * SAMPLE_RATE as f32) as usize]
}

/// Cut silence at both ends and fade the edges to avoid clicks.
pub fn trim(samples: &[f32]) -> Vec<f32> {
    let loud = |frame: &[f32]| rms(frame) > SILENCE;
    let Some(first) = samples.chunks(FRAME).position(loud) else { return vec![] };
    let last = samples.chunks(FRAME).rposition(loud).unwrap_or(first);
    let start = first.saturating_sub(KEEP_FRAMES) * FRAME;
    let end = ((last + 1 + KEEP_FRAMES) * FRAME).min(samples.len());
    let mut out = samples[start..end].to_vec();
    let fade = FRAME.min(out.len() / 2);
    let len = out.len();
    for i in 0..fade {
        let gain = i as f32 / fade as f32;
        out[i] *= gain;
        out[len - 1 - i] *= gain;
    }
    out
}

/// Bring a clip to a common loudness, measured on speech only, without clipping.
pub fn level(samples: &mut [f32]) {
    let (sum, count) = samples
        .chunks(FRAME)
        .filter(|f| rms(f) > SILENCE)
        .fold((0.0, 0), |(s, n), f| (s + f.iter().map(|x| x * x).sum::<f32>(), n + f.len()));
    let peak = samples.iter().fold(0f32, |m, x| m.max(x.abs()));
    if count == 0 || peak == 0.0 {
        return;
    }
    let gain = (TARGET_RMS / (sum / count as f32).sqrt()).min(PEAK / peak);
    samples.iter_mut().for_each(|x| *x *= gain);
}

pub fn seconds(samples: usize) -> f32 {
    samples as f32 / SAMPLE_RATE as f32
}

pub fn write_wav(path: &Path, samples: &[f32]) -> Result<()> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    // Written aside then renamed, so a crash never leaves half a file.
    let partial = path.with_extension("partial");
    let mut writer = hound::WavWriter::create(&partial, spec)?;
    for s in samples {
        writer.write_sample((s.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16)?;
    }
    writer.finalize()?;
    Ok(std::fs::rename(partial, path)?)
}

pub fn read_wav(path: &Path) -> Result<Vec<f32>> {
    let samples = hound::WavReader::open(path)?.into_samples::<i16>();
    Ok(samples.map(|s| s.map(|s| f32::from(s) / f32::from(i16::MAX))).collect::<std::result::Result<_, _>>()?)
}

pub fn wav_seconds(path: &Path) -> Option<f32> {
    hound::WavReader::open(path).ok().map(|r| seconds(r.duration() as usize))
}

/// Write WAV or M4A, chosen by the file extension.
pub fn export(path: &Path, samples: &[f32]) -> Result<()> {
    match path.extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref() {
        Some("wav") => write_wav(path, samples),
        Some("m4a") => {
            let wav = std::env::temp_dir().join(format!("dingdong-export-{}.wav", std::process::id()));
            write_wav(&wav, samples)?;
            let result = Command::new("/usr/bin/afconvert")
                .args(["-f", "m4af", "-d", "aac", "-b", "64000"])
                .arg(&wav)
                .arg(path)
                .output();
            let _ = std::fs::remove_file(&wav);
            let output = result?;
            if output.status.success() {
                return Ok(());
            }
            let reason = String::from_utf8_lossy(&output.stderr).trim().to_string();
            user(format!("The M4A file could not be made: {reason}"), format!("Không tạo được file M4A: {reason}"))
        }
        _ => user("Only .wav and .m4a files can be exported", "Chỉ xuất được file .wav hoặc .m4a"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(seconds: f32, gain: f32) -> Vec<f32> {
        (0..(seconds * SAMPLE_RATE as f32) as usize).map(|i| (i as f32 * 0.1).sin() * gain).collect()
    }

    #[test]
    fn trim_removes_outer_silence_only() {
        let sound = [silence(0.5), tone(0.3, 0.5), silence(0.2), tone(0.3, 0.5), silence(0.7)].concat();
        let length = seconds(trim(&sound).len());
        assert!((length - 0.86).abs() < 0.03, "{length}");
        assert!(trim(&silence(1.0)).is_empty());
    }

    #[test]
    fn level_matches_quiet_and_loud_clips() {
        let (mut quiet, mut loud) = (tone(1.0, 0.05), tone(1.0, 0.8));
        level(&mut quiet);
        level(&mut loud);
        assert!((rms(&quiet) - rms(&loud)).abs() < 0.001);
    }

    #[test]
    fn exports_wav_and_m4a() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.wav", "a.m4a"] {
            let path = dir.path().join(name);
            export(&path, &tone(0.5, 0.3)).unwrap();
            assert!(path.metadata().unwrap().len() > 1000);
        }
        assert!((wav_seconds(&dir.path().join("a.wav")).unwrap() - 0.5).abs() < 0.01);
        assert!(export(&dir.path().join("a.mp3"), &[]).is_err());
    }
}
