//! The conversation itself and every edit that can be made to it.
use crate::text::{BREAK, is_break};
use crate::voices;
use crate::writer::{Draft, ScriptLanguage};
use crate::{Language, Result, user};
use serde::{Deserialize, Serialize};

pub const MAX_SPEAKERS: usize = 3;
const DEFAULT_SPEED: f32 = 0.85;
const MIN_SPEED: f32 = 0.5;
/// Anything faster is too hard to follow.
const MAX_SPEED: f32 = 1.2;
const DEFAULT_VOICES: [&str; MAX_SPEAKERS] = ["zf_xiaobei", "zm_yunjian", "zf_xiaoxiao"];
const ENGLISH_VOICES: [&str; MAX_SPEAKERS] = ["af_heart", "am_michael", "bf_emma"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Speaker {
    pub name: String,
    pub voice: String,
    pub speed: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub id: u32,
    pub speaker: usize,
    /// May contain `/` where the user wants a light pause.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Conversation {
    pub id: String,
    pub title: String,
    pub speakers: Vec<Speaker>,
    pub lines: Vec<Line>,
    next_line: u32,
    /// Who the input box writes for.
    pub writing_as: usize,
}

impl Conversation {
    pub fn new(id: String, language: Language) -> Self {
        let speakers = (0..2).map(|i| default_speaker(i, language)).collect();
        let title = default_title(language).into();
        Self { id, title, speakers, lines: vec![], next_line: 1, writing_as: 0 }
    }

    pub fn sample(id: String, language: Language) -> Self {
        let mut sample = Self::new(id, language);
        sample.title = language.pick("At the café", "Quán cà phê").into();
        sample
            .add_text(
                "Lan: 你好，你想喝什么？\nTom: 我想要一杯拿铁，谢谢。\nLan: 好的。你要热的还是冰的？\n\
                 Tom: 冰的。对了，这个weekend你有空吗？\nLan: 有啊，我们一起去看电影吧！\nTom: Great! See you on Saturday.",
            )
            .expect("the sample script is valid");
        sample
    }

    pub fn rename(&mut self, title: &str) -> Result<()> {
        let title = title.trim();
        if title.is_empty() {
            return user("The conversation needs a name", "Tên hội thoại không được để trống");
        }
        self.title = title.chars().take(80).collect();
        Ok(())
    }

    pub fn add_speaker(&mut self, language: Language) -> Result<()> {
        if self.speakers.len() == MAX_SPEAKERS {
            return user("Three speakers at most", "Tối đa 3 người nói");
        }
        self.speakers.push(default_speaker(self.speakers.len(), language));
        Ok(())
    }

    pub fn remove_speaker(&mut self, index: usize) -> Result<()> {
        if self.speakers.len() <= 1 || index >= self.speakers.len() {
            return user("At least one speaker is needed", "Cần ít nhất một người nói");
        }
        if self.lines.iter().any(|l| l.speaker == index) {
            let name = &self.speakers[index].name;
            return user(
                format!("{name} still has lines. Delete them or give them to someone else first."),
                format!("{name} còn câu thoại. Hãy xóa hoặc chuyển các câu đó trước."),
            );
        }
        self.speakers.remove(index);
        for line in &mut self.lines {
            line.speaker -= usize::from(line.speaker > index);
        }
        self.writing_as = self.writing_as.min(self.speakers.len() - 1);
        Ok(())
    }

    pub fn update_speaker(&mut self, index: usize, mut speaker: Speaker) -> Result<()> {
        speaker.name = speaker.name.trim().chars().take(20).collect();
        if speaker.name.is_empty() || speaker.name.contains([':', '：']) {
            return user(
                "A speaker name cannot be empty or contain a colon",
                "Tên người nói không được trống hoặc chứa dấu hai chấm",
            );
        }
        let taken = self.speakers.iter().enumerate().any(|(i, s)| i != index && same_name(&s.name, &speaker.name));
        if taken {
            return user("Another speaker already has this name", "Tên này đã có người dùng");
        }
        if voices::find(&speaker.voice).is_none() {
            return user("This voice does not exist", "Không có giọng này");
        }
        speaker.speed = (speaker.speed.clamp(MIN_SPEED, MAX_SPEED) * 100.0).round() / 100.0;
        match self.speakers.get_mut(index) {
            Some(slot) => *slot = speaker,
            None => return user("This speaker does not exist", "Không có người nói này"),
        }
        Ok(())
    }

    pub fn write_as(&mut self, index: usize) -> Result<()> {
        if index >= self.speakers.len() {
            return user("This speaker does not exist", "Không có người nói này");
        }
        self.writing_as = index;
        Ok(())
    }

    /// Add one line, or a pasted script of `Name: text` lines. Then move on to the next speaker.
    pub fn add_text(&mut self, input: &str) -> Result<()> {
        let rows: Vec<&str> = input.lines().map(str::trim).filter(|r| !r.is_empty()).collect();
        if rows.is_empty() {
            return user("There is no text yet", "Chưa có nội dung");
        }
        let names = self.names_in(&rows)?;
        for name in names {
            // A fresh conversation takes its names from the script.
            let unused = (0..self.speakers.len()).find(|&i| self.is_placeholder(i));
            let index = match unused {
                Some(index) => index,
                None => {
                    self.speakers.push(default_speaker(self.speakers.len(), Language::En));
                    self.speakers.len() - 1
                }
            };
            self.speakers[index].name = name;
        }
        let mut speaker = self.writing_as;
        for row in rows {
            let mut text = row;
            if let Some((name, rest)) = split_name(row)
                && let Some(index) = self.speaker_named(name)
            {
                (speaker, text) = (index, rest);
            }
            if !text.is_empty() {
                self.lines.push(Line { id: self.next_line, speaker, text: clean(text) });
                self.next_line += 1;
            }
        }
        self.writing_as = (speaker + 1) % self.speakers.len();
        Ok(())
    }

    /// Speakers for a written script. Everyone keeps their voice unless it reads the language badly.
    pub fn cast(&self, count: usize, language: ScriptLanguage) -> Vec<Speaker> {
        let english = language == ScriptLanguage::English;
        (0..count.min(MAX_SPEAKERS))
            .map(|i| {
                let mut speaker = self.speakers.get(i).cloned().unwrap_or_else(|| default_speaker(i, Language::En));
                let fits = voices::find(&speaker.voice).is_some_and(|v| (v.lang != "zh") == english);
                if !fits {
                    speaker.voice = if english { ENGLISH_VOICES[i] } else { DEFAULT_VOICES[i] }.into();
                }
                speaker
            })
            .collect()
    }

    /// Put a written script in place of all lines. A title the user chose stays.
    pub fn use_draft(&mut self, draft: &Draft, language: ScriptLanguage) -> Result<()> {
        let mut speakers = self.cast(draft.speakers.len(), language);
        for (speaker, name) in speakers.iter_mut().zip(&draft.speakers) {
            speaker.name = name.clone();
        }
        self.speakers = speakers;
        self.lines.clear();
        for line in &draft.lines {
            self.lines.push(Line { id: self.next_line, speaker: line.speaker - 1, text: clean(&line.text) });
            self.next_line += 1;
        }
        self.writing_as = 0;
        let untitled = [Language::En, Language::Vi].iter().any(|l| self.title == default_title(*l));
        if untitled && !draft.title.is_empty() {
            self.rename(&draft.title)?;
        }
        Ok(())
    }

    /// New speaker names in a pasted script. A single line such as "时间：三点" is plain text.
    fn names_in(&self, rows: &[&str]) -> Result<Vec<String>> {
        let all_named = rows.len() > 1 && rows.iter().all(|r| split_name(r).is_some());
        if !all_named {
            return Ok(vec![]);
        }
        let mut names: Vec<String> = vec![];
        for (name, _) in rows.iter().filter_map(|r| split_name(r)) {
            if self.speaker_named(name).is_none() && !names.iter().any(|n| same_name(n, name)) {
                names.push(name.into());
            }
        }
        let free =
            MAX_SPEAKERS - self.speakers.len() + (0..self.speakers.len()).filter(|&i| self.is_placeholder(i)).count();
        if names.len() > free {
            return user(
                "The script has more than three speakers. DingDong supports up to three.",
                "Kịch bản có hơn 3 người nói. DingDong hỗ trợ tối đa 3.",
            );
        }
        Ok(names)
    }

    fn is_placeholder(&self, index: usize) -> bool {
        let name = &self.speakers[index].name;
        let unnamed = [Language::En, Language::Vi].iter().any(|l| *name == default_speaker(index, *l).name);
        unnamed && !self.lines.iter().any(|l| l.speaker == index)
    }

    fn speaker_named(&self, name: &str) -> Option<usize> {
        self.speakers.iter().position(|s| same_name(&s.name, name))
    }

    pub fn line_mut(&mut self, id: u32) -> Result<&mut Line> {
        match self.lines.iter_mut().find(|l| l.id == id) {
            Some(line) => Ok(line),
            None => user("This line no longer exists", "Câu này không còn nữa"),
        }
    }

    pub fn edit_line(&mut self, id: u32, text: &str) -> Result<()> {
        let text = clean(&text.replace('\n', " "));
        if text.is_empty() {
            return user("A line cannot be empty", "Câu thoại không được để trống");
        }
        self.line_mut(id)?.text = text;
        Ok(())
    }

    pub fn set_line_speaker(&mut self, id: u32, speaker: usize) -> Result<()> {
        if speaker >= self.speakers.len() {
            return user("This speaker does not exist", "Không có người nói này");
        }
        self.line_mut(id)?.speaker = speaker;
        Ok(())
    }

    pub fn remove_line(&mut self, id: u32) {
        self.lines.retain(|l| l.id != id);
    }

    /// Move a line so that it ends up at `to`.
    pub fn move_line(&mut self, id: u32, to: usize) -> Result<()> {
        let Some(from) = self.lines.iter().position(|l| l.id == id) else {
            return user("This line no longer exists", "Câu này không còn nữa");
        };
        let line = self.lines.remove(from);
        self.lines.insert(to.min(self.lines.len()), line);
        Ok(())
    }

    /// Add a light pause before the character at `at`, or remove the one that is there.
    pub fn toggle_break(&mut self, id: u32, at: usize) -> Result<()> {
        let line = self.line_mut(id)?;
        let mut chars: Vec<char> = line.text.chars().collect();
        if at == 0 || at >= chars.len() {
            return Ok(());
        }
        if is_break(&chars, at) {
            chars.remove(at);
        } else if is_break(&chars, at - 1) {
            chars.remove(at - 1);
        } else {
            chars.insert(at, BREAK);
        }
        line.text = chars.into_iter().collect();
        Ok(())
    }
}

fn default_title(language: Language) -> &'static str {
    language.pick("New conversation", "Hội thoại mới")
}

fn default_speaker(index: usize, language: Language) -> Speaker {
    let name = format!("{} {}", language.pick("Speaker", "Người"), index + 1);
    Speaker { name, voice: DEFAULT_VOICES[index].into(), speed: DEFAULT_SPEED }
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

fn split_name(row: &str) -> Option<(&str, &str)> {
    let (name, text) = row.split_once([':', '：'])?;
    let name = name.trim();
    let plausible =
        !name.is_empty() && name.chars().count() <= 20 && !name.contains(|c: char| "，。！？,.!?".contains(c));
    plausible.then_some((name, text.trim()))
}

fn clean(text: &str) -> String {
    text.trim().trim_matches(BREAK).trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank() -> Conversation {
        Conversation::new("t".into(), Language::En)
    }

    #[test]
    fn speed_stays_within_limits() {
        let mut c = blank();
        for (asked, kept) in [(1.5, 1.2), (1.2, 1.2), (1.0, 1.0), (0.1, 0.5)] {
            let speaker = Speaker { speed: asked, ..c.speakers[0].clone() };
            c.update_speaker(0, speaker).unwrap();
            assert_eq!(c.speakers[0].speed, kept);
        }
    }

    #[test]
    fn pasted_script_names_the_speakers() {
        let mut c = blank();
        c.add_text("Lan：你好\n\nTom: Hi\nlan: 再见").unwrap();
        assert_eq!(c.speakers.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Lan", "Tom"]);
        assert_eq!(c.lines.iter().map(|l| l.speaker).collect::<Vec<_>>(), [0, 1, 0]);
        assert_eq!(c.lines[2].text, "再见");
        assert_eq!(c.writing_as, 1);
    }

    #[test]
    fn third_speaker_is_added_and_a_fourth_refused_without_changes() {
        let mut c = blank();
        c.add_text("A: 1\nB: 2\nC: 3").unwrap();
        assert_eq!(c.speakers.len(), 3);
        let before = c.clone();
        assert!(c.add_text("A: 1\nD: 2").is_err());
        assert_eq!(c, before);
    }

    #[test]
    fn single_line_with_a_colon_is_plain_text() {
        let mut c = blank();
        c.add_text("时间：三点").unwrap();
        assert_eq!(c.lines[0].text, "时间：三点");
        c.add_text("Speaker 1: 好").unwrap();
        assert_eq!((c.lines[1].speaker, c.lines[1].text.as_str()), (0, "好"));
    }

    #[test]
    fn speaker_with_lines_cannot_be_removed() {
        let mut c = blank();
        c.add_speaker(Language::En).unwrap();
        c.write_as(2).unwrap();
        c.add_text("好").unwrap();
        assert!(c.remove_speaker(2).is_err());
        c.remove_speaker(0).unwrap();
        assert_eq!(c.lines[0].speaker, 1);
    }

    #[test]
    fn breaks_toggle_at_a_position() {
        let mut c = blank();
        c.add_text("我昨天在家").unwrap();
        c.toggle_break(1, 3).unwrap();
        assert_eq!(c.lines[0].text, "我昨天/在家");
        c.toggle_break(1, 4).unwrap();
        assert_eq!(c.lines[0].text, "我昨天在家");
        c.toggle_break(1, 0).unwrap();
        assert_eq!(c.lines[0].text, "我昨天在家");
    }

    #[test]
    fn a_written_script_replaces_the_lines() {
        use crate::writer::DraftLine;
        let mut c = blank();
        c.add_text("Lan: 一\nTom: 二\nMai: 三").unwrap();
        let mine = Speaker { name: "Tom".into(), voice: "zm_yunxi".into(), speed: 1.0 };
        c.update_speaker(1, mine).unwrap();
        let lines = vec![DraftLine { speaker: 2, text: "你好".into() }, DraftLine { speaker: 1, text: "好".into() }];
        let draft = Draft { title: "茶".into(), speakers: vec!["小兰".into(), "大伟".into()], lines };
        let mut chinese = c.clone();
        chinese.use_draft(&draft, ScriptLanguage::Chinese).unwrap();
        assert_eq!(chinese.title, "茶");
        assert_eq!(chinese.lines.iter().map(|l| (l.id, l.speaker)).collect::<Vec<_>>(), [(4, 1), (5, 0)]);
        assert_eq!(chinese.speakers.len(), 2);
        let second = &chinese.speakers[1];
        assert_eq!((second.name.as_str(), second.voice.as_str(), second.speed), ("大伟", "zm_yunxi", 1.0));
        c.rename("Mine").unwrap();
        c.use_draft(&draft, ScriptLanguage::English).unwrap();
        assert_eq!((c.title.as_str(), c.speakers[1].voice.as_str()), ("Mine", "am_michael"));
    }

    #[test]
    fn lines_move() {
        let mut c = blank();
        c.add_text("一\n二\n三").unwrap();
        c.move_line(1, 2).unwrap();
        assert_eq!(c.lines.iter().map(|l| l.id).collect::<Vec<_>>(), [2, 3, 1]);
    }
}
