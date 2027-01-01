//! The conversation itself and every edit that can be made to it.
use crate::text::BREAK;
use crate::voices;
use crate::{Result, user};
use serde::{Deserialize, Serialize};

pub const MAX_SPEAKERS: usize = 3;
const DEFAULT_SPEED: f32 = 0.85;
const DEFAULT_VOICES: [&str; MAX_SPEAKERS] = ["zf_xiaobei", "zm_yunjian", "zf_xiaoxiao"];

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
    pub fn new(id: String, title: &str) -> Self {
        let speakers = (0..2).map(default_speaker).collect();
        Self { id, title: title.into(), speakers, lines: vec![], next_line: 1, writing_as: 0 }
    }

    pub fn sample(id: String) -> Self {
        let mut sample = Self::new(id, "Quán cà phê");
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
            return user("Tên hội thoại không được để trống");
        }
        self.title = title.chars().take(80).collect();
        Ok(())
    }

    pub fn add_speaker(&mut self) -> Result<()> {
        if self.speakers.len() == MAX_SPEAKERS {
            return user("Tối đa 3 người nói");
        }
        self.speakers.push(default_speaker(self.speakers.len()));
        Ok(())
    }

    pub fn remove_speaker(&mut self, index: usize) -> Result<()> {
        if self.speakers.len() <= 1 || index >= self.speakers.len() {
            return user("Cần ít nhất một người nói");
        }
        if self.lines.iter().any(|l| l.speaker == index) {
            return user(format!("{} còn câu thoại. Hãy xóa hoặc chuyển các câu đó trước.", self.speakers[index].name));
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
            return user("Tên người nói không được trống hoặc chứa dấu hai chấm");
        }
        let taken = self.speakers.iter().enumerate().any(|(i, s)| i != index && same_name(&s.name, &speaker.name));
        if taken {
            return user("Tên này đã có người dùng");
        }
        if voices::find(&speaker.voice).is_none() {
            return user("Không có giọng này");
        }
        speaker.speed = (speaker.speed.clamp(0.5, 1.5) * 100.0).round() / 100.0;
        match self.speakers.get_mut(index) {
            Some(slot) => *slot = speaker,
            None => return user("Không có người nói này"),
        }
        Ok(())
    }

    pub fn write_as(&mut self, index: usize) -> Result<()> {
        if index >= self.speakers.len() {
            return user("Không có người nói này");
        }
        self.writing_as = index;
        Ok(())
    }

    /// Add one line, or a pasted script of `Name: text` lines. Then move on to the next speaker.
    pub fn add_text(&mut self, input: &str) -> Result<()> {
        let rows: Vec<&str> = input.lines().map(str::trim).filter(|r| !r.is_empty()).collect();
        if rows.is_empty() {
            return user("Chưa có nội dung");
        }
        let names = self.names_in(&rows)?;
        for name in names {
            // A fresh conversation takes its names from the script.
            let unused = (0..self.speakers.len()).find(|&i| self.is_placeholder(i));
            let index = match unused {
                Some(index) => index,
                None => {
                    self.speakers.push(default_speaker(self.speakers.len()));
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
        let free = MAX_SPEAKERS - self.speakers.len() + (0..self.speakers.len()).filter(|&i| self.is_placeholder(i)).count();
        if names.len() > free {
            return user("Kịch bản có hơn 3 người nói. DingDong hỗ trợ tối đa 3.");
        }
        Ok(names)
    }

    fn is_placeholder(&self, index: usize) -> bool {
        self.speakers[index].name == default_speaker(index).name && !self.lines.iter().any(|l| l.speaker == index)
    }

    fn speaker_named(&self, name: &str) -> Option<usize> {
        self.speakers.iter().position(|s| same_name(&s.name, name))
    }

    pub fn line_mut(&mut self, id: u32) -> Result<&mut Line> {
        match self.lines.iter_mut().find(|l| l.id == id) {
            Some(line) => Ok(line),
            None => user("Câu này không còn nữa"),
        }
    }

    pub fn edit_line(&mut self, id: u32, text: &str) -> Result<()> {
        let text = clean(&text.replace('\n', " "));
        if text.is_empty() {
            return user("Câu thoại không được để trống");
        }
        self.line_mut(id)?.text = text;
        Ok(())
    }

    pub fn set_line_speaker(&mut self, id: u32, speaker: usize) -> Result<()> {
        if speaker >= self.speakers.len() {
            return user("Không có người nói này");
        }
        self.line_mut(id)?.speaker = speaker;
        Ok(())
    }

    pub fn remove_line(&mut self, id: u32) {
        self.lines.retain(|l| l.id != id);
    }

    /// Move a line so that it ends up at `to`.
    pub fn move_line(&mut self, id: u32, to: usize) -> Result<()> {
        let Some(from) = self.lines.iter().position(|l| l.id == id) else { return user("Câu này không còn nữa") };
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
        if chars[at] == BREAK {
            chars.remove(at);
        } else if chars[at - 1] == BREAK {
            chars.remove(at - 1);
        } else {
            chars.insert(at, BREAK);
        }
        line.text = chars.into_iter().collect();
        Ok(())
    }
}

fn default_speaker(index: usize) -> Speaker {
    Speaker { name: format!("Người {}", index + 1), voice: DEFAULT_VOICES[index].into(), speed: DEFAULT_SPEED }
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

fn split_name(row: &str) -> Option<(&str, &str)> {
    let (name, text) = row.split_once([':', '：'])?;
    let name = name.trim();
    let plausible = !name.is_empty() && name.chars().count() <= 20 && !name.contains(|c: char| "，。！？,.!?".contains(c));
    plausible.then_some((name, text.trim()))
}

fn clean(text: &str) -> String {
    text.trim().trim_matches(BREAK).trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank() -> Conversation {
        Conversation::new("t".into(), "T")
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
        c.add_text("Người 1: 好").unwrap();
        assert_eq!((c.lines[1].speaker, c.lines[1].text.as_str()), (0, "好"));
    }

    #[test]
    fn speaker_with_lines_cannot_be_removed() {
        let mut c = blank();
        c.add_speaker().unwrap();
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
    fn lines_move() {
        let mut c = blank();
        c.add_text("一\n二\n三").unwrap();
        c.move_line(1, 2).unwrap();
        assert_eq!(c.lines.iter().map(|l| l.id).collect::<Vec<_>>(), [2, 3, 1]);
    }
}
