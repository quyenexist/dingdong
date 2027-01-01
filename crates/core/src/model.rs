//! Downloads the models: pinned revision, resumable, checked by SHA-256.
use crate::{Error, Result, user};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use ts_rs::TS;

const SPARE_BYTES: u64 = 200_000_000;

struct Asset {
    name: &'static str,
    size: u64,
    sha256: &'static str,
}

const fn asset(name: &'static str, size: u64, sha256: &'static str) -> Asset {
    Asset { name, size, sha256 }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Model {
    /// Reads the script aloud.
    Voice,
    /// Listens to the result and finds words that sound wrong. Optional.
    Listener,
}

impl Model {
    pub fn folder(self) -> &'static str {
        match self {
            Self::Voice => "kokoro-multi-lang-v1_0",
            Self::Listener => "sense-voice-2024-07-17",
        }
    }

    /// Repository pinned to one commit, so the files behind it cannot change.
    fn base(self) -> &'static str {
        match self {
            Self::Voice => {
                "https://huggingface.co/csukuangfj/kokoro-multi-lang-v1_0/resolve/8da34122463e59320677a45b8b86ff182ba07c82"
            }
            Self::Listener => {
                "https://huggingface.co/csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17/resolve/\
                 2365baeacb507f821a0c8120fcee3d484dba7a07"
            }
        }
    }

    fn assets(self) -> &'static [Asset] {
        match self {
            Self::Voice => &VOICE,
            Self::Listener => &LISTENER,
        }
    }

    pub fn megabytes(self) -> u32 {
        (self.assets().iter().map(|a| a.size).sum::<u64>() / 1_000_000) as u32
    }

    /// Complete files only get their final name after their hash matched.
    pub fn is_installed(self, dir: &Path) -> bool {
        self.assets().iter().all(|a| dir.join(a.name).metadata().is_ok_and(|m| m.len() == a.size))
    }

    pub fn download(self, dir: &Path, cancel: &AtomicBool, progress: impl FnMut(u8)) -> Result<()> {
        download_from(self.base(), self.assets(), dir, cancel, progress)
    }
}

const VOICE: [Asset; 5] = [
    asset("tokens.txt", 687, "6ebb6bb288f20f3ae8d004d3c2ca27697da27c037d75e81a60e2a6a663f95425"),
    asset("lexicon-zh.txt", 2_367_843, "5d099518aaa253253f4d65ea4a7d09cda204102fa2a44f929babc2ec3da3725c"),
    asset("lexicon-us-en.txt", 5_956_885, "7daaab53a181be9885b853a8582bf1838186317e5dadacbcef9c426d6fa0da14"),
    asset("voices.bin", 28_200_960, "1c5a5b983d3d50d8586d437a51f3faa2da7919ce76a013c081e65671a3447c29"),
    asset("model.onnx", 325_560_556, "b40f62b166ac8164b0627ef48a0b358eda0985e272fb03ef5252e7206305da11"),
];

const LISTENER: [Asset; 2] = [
    asset("tokens.txt", 315_894, "f449eb28dc567533d7fa59be34e2abca8784f771850c78a47fb731a31429a1dc"),
    asset("model.int8.onnx", 239_233_841, "c71f0ce00bec95b07744e116345e33d8cbbe08cef896382cf907bf4b51a2cd51"),
];

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum ModelStatus {
    Missing,
    Downloading {
        percent: u8,
    },
    /// Opening the model to make sure it works.
    Checking,
    Ready,
    Failed {
        message: String,
    },
}

pub fn remove(dir: &Path) -> Result<()> {
    if dir.exists() {
        fs::remove_dir_all(dir)?;
    }
    Ok(())
}

fn download_from(
    base: &str,
    assets: &[Asset],
    dir: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u8),
) -> Result<()> {
    fs::create_dir_all(dir)?;
    let total: u64 = assets.iter().map(|a| a.size).sum();
    let size = |path: PathBuf| path.metadata().map_or(0, |m| m.len());
    let have: u64 = assets.iter().map(|a| size(dir.join(a.name)).max(size(partial(dir, a)))).sum();
    if fs2::available_space(dir)? < total.saturating_sub(have) + SPARE_BYTES {
        let needed = (total - have + SPARE_BYTES) / 1_000_000;
        return user(
            format!("Not enough disk space. About {needed} MB must be free."),
            format!("Ổ đĩa không đủ chỗ. Cần khoảng {needed} MB trống."),
        );
    }
    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .build(),
    );
    let mut done = 0;
    let mut shown = None;
    for asset in assets {
        let mut report = |bytes: u64| {
            let percent = ((done + bytes) * 100 / total.max(1)).min(100) as u8;
            if shown != Some(percent) {
                shown = Some(percent);
                progress(percent);
            }
        };
        let target = dir.join(asset.name);
        if size(target.clone()) != asset.size {
            fetch(&agent, base, asset, dir, cancel, &mut report)?;
            fs::rename(partial(dir, asset), target)?;
        }
        done += asset.size;
    }
    Ok(())
}

fn partial(dir: &Path, asset: &Asset) -> PathBuf {
    dir.join(format!("{}.partial", asset.name))
}

fn fetch(
    agent: &ureq::Agent,
    base: &str,
    asset: &Asset,
    dir: &Path,
    cancel: &AtomicBool,
    report: &mut impl FnMut(u64),
) -> Result<()> {
    let path = partial(dir, asset);
    let mut hash = Sha256::new();
    let mut got = hash_existing(&path, &mut hash)?;
    if got > asset.size {
        fs::remove_file(&path)?;
        (hash, got) = (Sha256::new(), 0);
    }
    if got < asset.size {
        let mut request = agent.get(format!("{base}/{}", asset.name));
        if got > 0 {
            request = request.header("Range", format!("bytes={got}-"));
        }
        let mut response = request.call().map_err(|e| Error::Network(e.to_string()))?;
        // A server that ignores Range sends the whole file again.
        let resumed = response.status().as_u16() == 206;
        if got > 0 && !resumed {
            (hash, got) = (Sha256::new(), 0);
        }
        let mut file = OpenOptions::new().create(true).write(true).append(resumed).truncate(!resumed).open(&path)?;
        let mut body = response.body_mut().as_reader();
        let mut buffer = vec![0; 256 * 1024];
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            let n = body.read(&mut buffer).map_err(|e| Error::Network(e.to_string()))?;
            if n == 0 {
                break;
            }
            file.write_all(&buffer[..n])?;
            hash.update(&buffer[..n]);
            got += n as u64;
            report(got);
        }
        file.sync_all()?;
    }
    if got < asset.size {
        return user(
            "The connection dropped. Download again to continue where it stopped.",
            "Kết nối bị ngắt giữa chừng. Bấm tải lại để tiếp tục.",
        );
    }
    let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if digest != asset.sha256 {
        fs::remove_file(&path)?;
        return user(
            format!("{} was damaged during download. Download it again.", asset.name),
            format!("File {} tải về bị hỏng. Hãy tải lại.", asset.name),
        );
    }
    Ok(())
}

fn hash_existing(path: &Path, hash: &mut Sha256) -> Result<u64> {
    let Ok(mut file) = File::open(path) else { return Ok(0) };
    let mut buffer = vec![0; 256 * 1024];
    let mut total = 0;
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            return Ok(total);
        }
        hash.update(&buffer[..n]);
        total += n as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    /// Serves `body`, honours Range, and returns the Range headers it saw.
    fn serve(body: &'static [u8], requests: usize) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let mut ranges = vec![];
            for stream in listener.incoming().take(requests) {
                let mut stream = stream.unwrap();
                let lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let head: Vec<String> = lines.map_while(|l| l.ok().filter(|l| !l.is_empty())).collect();
                let range = head.iter().find_map(|l| l.to_lowercase().strip_prefix("range: bytes=").map(String::from));
                let from: usize = range.as_ref().map_or(0, |r| r.trim_end_matches('-').parse().unwrap());
                let status = if range.is_some() { "206 Partial Content" } else { "200 OK" };
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len() - from
                )
                .unwrap();
                stream.write_all(&body[from..]).unwrap();
                ranges.push(range.unwrap_or_default());
            }
            ranges
        });
        (base, handle)
    }

    // sha256 of "hello world"
    const HELLO: [Asset; 1] =
        [asset("hello.txt", 11, "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9")];

    #[test]
    fn resumes_from_a_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("hello.txt.partial"), "hello").unwrap();
        let (base, server) = serve(b"hello world", 1);
        let mut last = 0;
        download_from(&base, &HELLO, dir.path(), &AtomicBool::new(false), |p| last = p).unwrap();
        assert_eq!(server.join().unwrap(), ["5-"]);
        assert_eq!(fs::read_to_string(dir.path().join("hello.txt")).unwrap(), "hello world");
        assert_eq!(last, 100);
    }

    #[test]
    fn rejects_a_corrupt_file() {
        let dir = tempfile::tempdir().unwrap();
        let (base, _server) = serve(b"hellO world", 1);
        assert!(download_from(&base, &HELLO, dir.path(), &AtomicBool::new(false), |_| {}).is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn cancel_keeps_what_was_downloaded() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("hello.txt.partial"), "hello").unwrap();
        let (base, _server) = serve(b"hello world", 1);
        let result = download_from(&base, &HELLO, dir.path(), &AtomicBool::new(true), |_| {});
        assert!(matches!(result, Err(Error::Cancelled)));
        assert_eq!(fs::read_to_string(dir.path().join("hello.txt.partial")).unwrap(), "hello");
    }
}
