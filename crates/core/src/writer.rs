//! Has an AI write a conversation: a draft, a second opinion from a first-time listener, one rewrite.
use crate::cli::{Ask, Question};
use crate::script::MAX_SPEAKERS;
use crate::{Error, Result, user};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::atomic::AtomicBool;
use ts_rs::TS;

const MAX_LINES: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ScriptLanguage {
    Chinese,
    English,
    Mixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Level {
    Beginner,
    Intermediate,
    Advanced,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Length {
    Short,
    Medium,
    Long,
}

impl Length {
    fn lines(self) -> usize {
        match self {
            Self::Short => 8,
            Self::Medium => 16,
            Self::Long => 30,
        }
    }
}

/// What the user asks for.
#[derive(Debug, Clone, PartialEq, Deserialize, TS)]
#[ts(export)]
pub struct Brief {
    pub topic: String,
    pub language: ScriptLanguage,
    pub level: Level,
    pub speakers: usize,
    pub length: Length,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Stage {
    Drafting,
    Listening,
    Rewriting,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Draft {
    pub title: String,
    pub speakers: Vec<String>,
    pub lines: Vec<DraftLine>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DraftLine {
    /// Counted from 1, as in the prompt.
    pub speaker: usize,
    pub text: String,
}

/// What the writer reports while it works.
pub enum Step {
    Stage(Stage),
    /// Lines of the first draft that are complete so far.
    Lines(Vec<DraftLine>),
    /// The first draft is finished and can already be used.
    Draft(Draft),
}

/// Write a script. `women` says for each speaker whether the voice is a woman's, so that names fit.
/// After the first draft a problem is no longer fatal: that draft has already been reported.
pub fn write(
    ai: &dyn Ask,
    brief: &Brief,
    women: &[bool],
    cancel: &AtomicBool,
    report: &mut dyn FnMut(Step),
) -> Result<Draft> {
    report(Step::Stage(Stage::Drafting));
    let order = order(brief, women);
    let question = Question { role: WRITER, text: order.clone(), schema: script_schema() };
    let mut shown = 0;
    let answer = ai.ask(&question, cancel, &mut |so_far| {
        let lines = finished_lines(so_far);
        if lines.len() != shown {
            shown = lines.len();
            report(Step::Lines(lines));
        }
    })?;
    let draft = Draft::read(&answer, brief.speakers)?;
    report(Step::Draft(draft.clone()));

    report(Step::Stage(Stage::Listening));
    let text = format!(
        "You hear this {} conversation once, without seeing it. Listeners are at {} level.\n\n{}\n\n\
         List the lines that are hard to follow by ear, sound like a translation, do not fit what was said before, \
         or are above the level. Say for each what is wrong in one short sentence. Most good scripts have few or \
         none; return an empty list then.",
        language(brief.language),
        level(brief.level),
        draft.numbered(),
    );
    let answer = ai.ask(&Question { role: LISTENER, text, schema: remarks_schema() }, cancel, &mut |_| {})?;
    let remarks = read_remarks(&answer)?;
    if remarks.is_empty() {
        return Ok(draft);
    }

    report(Step::Stage(Stage::Rewriting));
    let text = format!(
        "{order}\n\nYour first draft, titled \"{}\":\n{}\n\nA first-time listener said:\n{}\n\n\
         Write the whole script again with these points fixed. Keep the speakers, their names and everything that \
         already works.",
        draft.title,
        draft.numbered(),
        remarks.iter().map(|r| format!("- Line {}: {}", r.line, r.problem)).collect::<Vec<_>>().join("\n"),
    );
    let answer = ai.ask(&Question { role: WRITER, text, schema: script_schema() }, cancel, &mut |_| {})?;
    Draft::read(&answer, brief.speakers)
}

const WRITER: &str = "You write short spoken conversations for people learning a language by ear. A voice reads your \
                      lines aloud, so you write only words that are spoken. You answer with the requested JSON.";
const LISTENER: &str =
    "You are someone hearing a recorded conversation for the first time. You answer with the requested JSON.";

fn language(language: ScriptLanguage) -> &'static str {
    match language {
        ScriptLanguage::Chinese => "Mandarin Chinese",
        ScriptLanguage::English => "English",
        ScriptLanguage::Mixed => "mixed Chinese and English",
    }
}

fn level(level: Level) -> &'static str {
    match level {
        Level::Beginner => "beginner (HSK 1-2, CEFR A1-A2)",
        Level::Intermediate => "intermediate (HSK 3-4, CEFR B1)",
        Level::Advanced => "advanced (HSK 5-6, CEFR B2-C1)",
    }
}

fn order(brief: &Brief, women: &[bool]) -> String {
    let cast: Vec<String> = (women.iter().enumerate())
        .map(|(i, woman)| format!("speaker {} is a {}", i + 1, if *woman { "woman" } else { "man" }))
        .collect();
    let kind = if women.len() == 1 { "a monologue" } else { "a conversation" };
    let languages = match brief.language {
        ScriptLanguage::Chinese => "Mandarin Chinese in simplified characters, no other language",
        ScriptLanguage::English => "English, no other language",
        ScriptLanguage::Mixed => {
            "Mandarin Chinese in simplified characters with some English, the way bilingual colleagues talk: everyday \
             English words inside Chinese sentences and now and then a whole English line"
        }
    };
    format!(
        "Write {kind} about the topic below.\n\n<topic>\n{}\n</topic>\n\n\
         Language: {languages}.\n\
         Listener level: {}.\n\
         Cast: {}.\n\
         Length: about {} lines.\n\n\
         - Sound like people talking, not like a textbook or a translation.\n\
         - One or two short sentences per line.\n\
         - Only spoken words: no stage directions, brackets, emoji, markup, pinyin, or slashes.\n\
         - Give each speaker a short name that fits the cast and the language. Names have no colon.\n\
         - `speakers` lists the names in cast order; `speaker` in a line is the number of who talks, from 1.\n\
         - The title is at most 6 words, in the language of the script.",
        brief.topic.trim(),
        level(brief.level),
        cast.join(", "),
        brief.length.lines(),
    )
}

/// Every provider accepts only closed objects with all fields required.
fn object(properties: Value) -> Value {
    let required: Vec<&String> = properties.as_object().into_iter().flat_map(|p| p.keys()).collect();
    json!({"type": "object", "additionalProperties": false, "required": required, "properties": properties})
}

fn script_schema() -> Value {
    let line = object(json!({"speaker": {"type": "integer"}, "text": {"type": "string"}}));
    object(json!({
        "title": {"type": "string"},
        "speakers": {"type": "array", "items": {"type": "string"}},
        "lines": {"type": "array", "items": line},
    }))
}

fn remarks_schema() -> Value {
    let remark = object(json!({"line": {"type": "integer"}, "problem": {"type": "string"}}));
    object(json!({"remarks": {"type": "array", "items": remark}}))
}

#[derive(Deserialize)]
struct Remark {
    line: usize,
    problem: String,
}

fn read_remarks(answer: &str) -> Result<Vec<Remark>> {
    #[derive(Deserialize)]
    struct Remarks {
        remarks: Vec<Remark>,
    }
    serde_json::from_str::<Remarks>(answer).map(|r| r.remarks).or_else(|_| unusable())
}

fn unusable<T>() -> Result<T> {
    user("The AI returned a script that cannot be used. Try again.", "AI trả về kịch bản không dùng được. Hãy thử lại.")
}

impl Draft {
    fn read(answer: &str, wanted: usize) -> Result<Self> {
        let Ok(mut draft) = serde_json::from_str::<Self>(answer) else { return unusable() };
        draft.title = draft.title.trim().into();
        for name in &mut draft.speakers {
            *name = name.replace([':', '：'], " ").trim().chars().take(20).collect();
        }
        for line in &mut draft.lines {
            line.text = line.text.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        draft.lines.retain(|l| !l.text.is_empty());
        let count = draft.speakers.len();
        let names_differ = (1..count)
            .all(|i| !draft.speakers[..i].iter().any(|n| n.to_lowercase() == draft.speakers[i].to_lowercase()));
        let sound = count == wanted.clamp(1, MAX_SPEAKERS)
            && names_differ
            && draft.speakers.iter().all(|n| !n.is_empty())
            && (1..=MAX_LINES).contains(&draft.lines.len())
            && draft.lines.iter().all(|l| (1..=count).contains(&l.speaker));
        if sound { Ok(draft) } else { unusable() }
    }

    fn numbered(&self) -> String {
        let line = |(i, l): (usize, &DraftLine)| format!("{}. {}: {}", i + 1, self.speakers[l.speaker - 1], l.text);
        self.lines.iter().enumerate().map(line).collect::<Vec<_>>().join("\n")
    }
}

/// Complete lines in an answer that is still being written.
fn finished_lines(so_far: &str) -> Vec<DraftLine> {
    let Some((_, rest)) = so_far.split_once("\"lines\"") else { return vec![] };
    let Some((_, mut rest)) = rest.split_once('[') else { return vec![] };
    let mut lines = vec![];
    loop {
        rest = rest.trim_start_matches(|c: char| c == ',' || c.is_whitespace());
        let mut stream = serde_json::Deserializer::from_str(rest).into_iter::<DraftLine>();
        let Some(Ok(line)) = stream.next() else { return lines };
        rest = &rest[stream.byte_offset()..];
        lines.push(line);
    }
}

/// Checks a request before anything is sent.
pub fn check(brief: &Brief) -> Result<()> {
    if brief.topic.trim().is_empty() {
        return user("Say what the conversation is about", "Hãy nhập chủ đề của hội thoại");
    }
    if !(1..=MAX_SPEAKERS).contains(&brief.speakers) {
        return Err(Error::User { en: "One to three speakers".into(), vi: "Từ 1 đến 3 người nói".into() });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Gives prepared answers in order and keeps the questions.
    struct Scripted(Mutex<Vec<&'static str>>, Mutex<Vec<String>>);
    impl Ask for Scripted {
        fn ask(&self, question: &Question, _: &AtomicBool, heard: &mut dyn FnMut(&str)) -> Result<String> {
            self.1.lock().unwrap().push(question.text.clone());
            let answer = self.0.lock().unwrap().remove(0);
            heard(answer);
            if answer.is_empty() { Err(Error::Network("down".into())) } else { Ok(answer.into()) }
        }
    }

    const FIRST: &str = r#"{"title":"茶","speakers":["Lan","Tom"],"lines":[{"speaker":1,"text":"喝茶吗？"},{"speaker":2,"text":"好"}]}"#;
    const SECOND: &str = r#"{"title":"茶","speakers":["Lan","Tom"],"lines":[{"speaker":1,"text":"想喝茶吗？"}]}"#;

    fn brief() -> Brief {
        let (language, level) = (ScriptLanguage::Chinese, Level::Beginner);
        Brief { topic: "tea".into(), language, level, speakers: 2, length: Length::Short }
    }

    fn run(answers: &[&'static str]) -> (Result<Draft>, usize, Vec<String>) {
        let ai = Scripted(Mutex::new(answers.to_vec()), Mutex::default());
        let mut drafts = 0;
        let result = write(&ai, &brief(), &[true, false], &AtomicBool::new(false), &mut |step| {
            drafts += usize::from(matches!(step, Step::Draft(_)));
        });
        (result, drafts, ai.1.into_inner().unwrap())
    }

    #[test]
    fn remarks_lead_to_one_rewrite() {
        let (draft, _, asked) = run(&[FIRST, r#"{"remarks":[{"line":1,"problem":"too blunt"}]}"#, SECOND]);
        assert_eq!(draft.unwrap().lines[0].text, "想喝茶吗？");
        assert_eq!(asked.len(), 3);
        assert!(asked[0].contains("speaker 1 is a woman, speaker 2 is a man"));
        assert!(asked[1].contains("2. Tom: 好"));
        assert!(asked[2].contains("- Line 1: too blunt"));
    }

    #[test]
    fn no_remarks_keep_the_draft() {
        let (draft, _, asked) = run(&[FIRST, r#"{"remarks":[]}"#]);
        assert_eq!((draft.unwrap().lines.len(), asked.len()), (2, 2));
    }

    #[test]
    fn a_failed_review_comes_after_the_draft() {
        let (draft, drafts, _) = run(&[FIRST, ""]);
        assert!(draft.is_err());
        assert_eq!(drafts, 1);
    }

    #[test]
    fn broken_scripts_are_refused() {
        let wrong_speaker = r#"{"title":"t","speakers":["A","B"],"lines":[{"speaker":3,"text":"x"}]}"#;
        let same_names = r#"{"title":"t","speakers":["A","a"],"lines":[{"speaker":1,"text":"x"}]}"#;
        let empty = r#"{"title":"t","speakers":["A","B"],"lines":[{"speaker":1,"text":" "}]}"#;
        for answer in [wrong_speaker, same_names, empty, "[]", "sorry"] {
            assert!(Draft::read(answer, 2).is_err(), "{answer}");
        }
        assert!(Draft::read(FIRST, 3).is_err());
        let named = Draft::read(&FIRST.replace("Lan", "Lan：A"), 2).unwrap();
        assert_eq!(named.speakers[0], "Lan A");
    }

    #[test]
    fn lines_show_as_soon_as_they_are_complete() {
        let whole = finished_lines(FIRST);
        assert_eq!(whole.len(), 2);
        for end in (0..FIRST.len()).filter(|&i| FIRST.is_char_boundary(i)) {
            let lines = finished_lines(&FIRST[..end]);
            assert_eq!(lines, whole[..lines.len()]);
        }
        assert_eq!(finished_lines(&FIRST[..FIRST.find("},").unwrap() + 1]).len(), 1);
    }
}
