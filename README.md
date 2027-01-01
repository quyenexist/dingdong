# DingDong

Turns a written conversation in Chinese, English or both into audio, offline, on macOS.

- Up to three speakers, each with one of 36 voices and a speed.
- Pinyin taken from the same lexicon the voice reads.
- Numbers are spelled out, and words without a known pronunciation are flagged.
- Optional listening check: a speech recognizer plays the first listener and points out words that sound wrong.
- Optional scripts written by AI: a draft, a check by a first-time listener, one rewrite. Uses the login of an
  installed `claude`, `codex` or `agy` program, no API key. `agy` is untested.
- Interface in English (default) or Vietnamese.
- Chat-style playback that follows the line being read. Exports M4A and WAV.

## Layout

| Path | Role |
| --- | --- |
| `crates/core` | All logic and state: script, text, phonemes, voice, playback, storage, AI writing |
| `src-tauri` | Thin desktop shell with two commands, `dispatch` and `export` |
| `ui` | React view. Sends an `Action`, draws the `Snapshot` |
| `ui/src/bindings` | TypeScript types generated from Rust by `cargo test` |
| `poc` | Early experiments, not part of the app |

## Develop

Needs Rust, Node and pnpm.

```sh
pnpm install
pnpm tauri dev      # run
cargo test          # test, and regenerate the TypeScript types
pnpm tauri build    # target/release/bundle/macos/DingDong.app
```

The app downloads its voice model (362 MB) on first use. To try the voice from a terminal:

```sh
cargo run --release --example speak -- <model_dir> lines.txt <out_dir> zf_xiaobei
```

## Credits

Voice: [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M) (Apache-2.0), run with
[sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) (Apache-2.0). Listening check: SenseVoice, which has its own
model license. `crates/core/data/pinyin.txt` is derived
from the lexicon shipped with that model.
