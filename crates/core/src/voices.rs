use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, Serialize, TS)]
#[ts(export)]
pub struct Voice {
    pub id: &'static str,
    pub name: &'static str,
    /// `zh`, `en-US` or `en-GB`.
    pub lang: &'static str,
    pub female: bool,
    #[serde(skip)]
    pub speaker: i32,
}

const fn v(speaker: i32, id: &'static str, name: &'static str) -> Voice {
    let b = id.as_bytes();
    let lang = match b[0] {
        b'z' => "zh",
        b'a' => "en-US",
        _ => "en-GB",
    };
    Voice { id, name, lang, female: b[1] == b'f', speaker }
}

/// Speaker numbers come from the metadata of kokoro-multi-lang-v1_0.
pub const VOICES: [Voice; 36] = [
    v(45, "zf_xiaobei", "Xiaobei"),
    v(46, "zf_xiaoni", "Xiaoni"),
    v(47, "zf_xiaoxiao", "Xiaoxiao"),
    v(48, "zf_xiaoyi", "Xiaoyi"),
    v(49, "zm_yunjian", "Yunjian"),
    v(50, "zm_yunxi", "Yunxi"),
    v(51, "zm_yunxia", "Yunxia"),
    v(52, "zm_yunyang", "Yunyang"),
    v(0, "af_alloy", "Alloy"),
    v(1, "af_aoede", "Aoede"),
    v(2, "af_bella", "Bella"),
    v(3, "af_heart", "Heart"),
    v(4, "af_jessica", "Jessica"),
    v(5, "af_kore", "Kore"),
    v(6, "af_nicole", "Nicole"),
    v(7, "af_nova", "Nova"),
    v(8, "af_river", "River"),
    v(9, "af_sarah", "Sarah"),
    v(10, "af_sky", "Sky"),
    v(11, "am_adam", "Adam"),
    v(12, "am_echo", "Echo"),
    v(13, "am_eric", "Eric"),
    v(14, "am_fenrir", "Fenrir"),
    v(15, "am_liam", "Liam"),
    v(16, "am_michael", "Michael"),
    v(17, "am_onyx", "Onyx"),
    v(18, "am_puck", "Puck"),
    v(19, "am_santa", "Santa"),
    v(20, "bf_alice", "Alice"),
    v(21, "bf_emma", "Emma"),
    v(22, "bf_isabella", "Isabella"),
    v(23, "bf_lily", "Lily"),
    v(24, "bm_daniel", "Daniel"),
    v(25, "bm_fable", "Fable"),
    v(26, "bm_george", "George"),
    v(27, "bm_lewis", "Lewis"),
];

pub fn find(id: &str) -> Option<&'static Voice> {
    VOICES.iter().find(|v| v.id == id)
}
