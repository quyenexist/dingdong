//! Application state. The UI sends an [`Action`] and draws the [`Snapshot`] it gets back.
use crate::lexicon::Lexicon;
use crate::model::{self, ModelStatus};
use crate::pinyin::{Token, tokens};
use crate::player::{Player, Progress};
use crate::script::{Conversation, Speaker};
use crate::store::{Settings, Store, clip_key};
use crate::tts::Engine;
use crate::voices::{self, VOICES, Voice};
use crate::{Error, Result, audio, user};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};
use ts_rs::TS;

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
#[ts(export)]
pub enum Action {
    Refresh,
    NewConversation,
    OpenConversation { id: String },
    RenameConversation { title: String },
    DeleteConversation { id: String },
    AddSpeaker,
    RemoveSpeaker { index: usize },
    UpdateSpeaker { index: usize, name: String, voice: String, speed: f32 },
    WriteAs { index: usize },
    AddText { text: String },
    EditLine { id: u32, text: String },
    SetLineSpeaker { id: u32, speaker: usize },
    RemoveLine { id: u32 },
    MoveLine { id: u32, to: usize },
    ToggleBreak { id: u32, at: usize },
    Generate,
    CancelGenerate,
    /// Play the conversation, from one line when given.
    Play { line: Option<u32> },
    PreviewVoice { voice: String, speed: f32 },
    Pause,
    Resume,
    Seek { to: f32 },
    Stop,
    DownloadModel,
    CancelDownload,
    DeleteModel,
    SetPinyin { show: bool },
    SetTurnPause { seconds: f32 },
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Snapshot {
    pub conversations: Vec<Summary>,
    pub current: Option<ConversationView>,
    pub voices: Vec<Voice>,
    pub model: ModelStatus,
    pub model_megabytes: u32,
    pub generating: Option<Generating>,
    /// Voice whose sample is being prepared.
    pub preparing_voice: Option<String>,
    pub settings: Settings,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Summary {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConversationView {
    pub id: String,
    pub title: String,
    pub speakers: Vec<SpeakerView>,
    pub lines: Vec<LineView>,
    pub writing_as: usize,
    /// Lines that still need audio.
    pub pending: usize,
    /// Length of everything that can be played now, in seconds.
    pub duration: f32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SpeakerView {
    pub name: String,
    pub voice: String,
    pub speed: f32,
    pub removable: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct LineView {
    pub id: u32,
    pub speaker: usize,
    pub text: String,
    pub tokens: Vec<Token>,
    pub ready: bool,
    pub error: Option<String>,
    /// Words that will be read letter by letter.
    pub unknown: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Generating {
    pub conversation: String,
    pub done: usize,
    pub total: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Playback {
    /// Set while a voice sample plays instead of the conversation.
    pub voice: Option<String>,
    pub line: Option<u32>,
    pub position: f32,
    pub duration: f32,
    pub playing: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
#[ts(export)]
pub enum Event {
    State(Box<Snapshot>),
    Playback(Option<Playback>),
    /// Audio for this conversation is complete.
    Generated(String),
    Error(String),
}

/// What turns a line into sound. Replaced by a fake in tests.
pub trait Speak: Send {
    fn speak(&self, line: &str, voice: &Voice, speed: f32, lexicon: &Lexicon, cancel: &AtomicBool) -> Result<Vec<f32>>;
}

impl Speak for Engine {
    fn speak(&self, line: &str, voice: &Voice, speed: f32, lexicon: &Lexicon, cancel: &AtomicBool) -> Result<Vec<f32>> {
        Self::speak(self, line, voice, speed, lexicon, cancel)
    }
}

type Load = Box<dyn Fn(&Path) -> Result<Box<dyn Speak>> + Send + Sync>;
/// Line ids with the second each one starts at.
type Starts = Vec<(u32, f32)>;
type Emit = Arc<dyn Fn(Event) + Send + Sync>;

struct State {
    settings: Settings,
    conversations: Vec<Conversation>,
    model: ModelStatus,
    lexicon: Arc<Lexicon>,
    generating: Option<Generating>,
    preparing_voice: Option<String>,
    errors: HashMap<String, String>,
    clip_seconds: HashMap<String, f32>,
}

/// What is loaded in the player: a voice sample, or lines with their start times.
#[derive(Default)]
struct NowPlaying {
    voice: Option<String>,
    starts: Starts,
}

struct Shared {
    store: Store,
    state: Mutex<State>,
    engine: Mutex<Option<Box<dyn Speak>>>,
    load: Load,
    now_playing: Arc<Mutex<HashMap<String, NowPlaying>>>,
    player: Player,
    tracks: AtomicU64,
    cancel_generate: AtomicBool,
    cancel_download: AtomicBool,
    emit: Emit,
}

#[derive(Clone)]
pub struct App(Arc<Shared>);

/// A panic in one thread must not lock the user out of their conversations.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl App {
    pub fn open(data: &Path, cache: &Path, emit: Emit) -> Result<Self> {
        Self::open_with(data, cache, emit, Box::new(|dir| Ok(Box::new(Engine::load(dir)?) as Box<dyn Speak>)))
    }

    fn open_with(data: &Path, cache: &Path, emit: Emit, load: Load) -> Result<Self> {
        let store = Store::open(data, cache)?;
        let mut settings = store.load_settings();
        let mut conversations = store.load_conversations()?;
        if conversations.is_empty() {
            conversations.push(Conversation::sample(new_id(&[])));
            store.save(&conversations[0])?;
        }
        if !conversations.iter().any(|c| Some(&c.id) == settings.current.as_ref()) {
            settings.current = Some(conversations[0].id.clone());
        }
        let used: HashSet<String> = conversations
            .iter()
            .flat_map(|c| c.lines.iter().map(|l| clip_key(&l.text, &c.speakers[l.speaker])))
            .collect();
        store.sweep(&used)?;

        let model_dir = store.model_dir();
        let installed = model::is_installed(&model_dir);
        let state = State {
            settings,
            conversations,
            model: if installed { ModelStatus::Ready } else { ModelStatus::Missing },
            lexicon: Arc::new(if installed { Lexicon::load(&model_dir)? } else { Lexicon::default() }),
            generating: None,
            preparing_voice: None,
            errors: HashMap::new(),
            clip_seconds: HashMap::new(),
        };
        let now_playing = Arc::new(Mutex::new(HashMap::new()));
        let (tracks, report, fail) = (now_playing.clone(), emit.clone(), emit.clone());
        let player = Player::new(
            move |progress| report(Event::Playback(progress.map(|p| locate(&lock(&tracks), p)))),
            move |message| fail(Event::Error(message)),
        );
        Ok(Self(Arc::new(Shared {
            store,
            state: Mutex::new(state),
            engine: Mutex::new(None),
            load,
            now_playing,
            player,
            tracks: AtomicU64::new(0),
            cancel_generate: AtomicBool::new(false),
            cancel_download: AtomicBool::new(false),
            emit,
        })))
    }

    pub fn dispatch(&self, action: Action) -> Result<()> {
        let shared = &self.0;
        match action {
            Action::Refresh => {}
            Action::NewConversation => {
                let mut state = lock(&shared.state);
                let id = new_id(&state.conversations);
                let conversation = Conversation::new(id.clone(), "Hội thoại mới");
                shared.store.save(&conversation)?;
                state.conversations.insert(0, conversation);
                shared.select(&mut state, id)?;
            }
            Action::OpenConversation { id } => shared.select(&mut lock(&shared.state), id)?,
            Action::DeleteConversation { id } => self.delete(&id)?,
            Action::RenameConversation { title } => self.edit(|c| c.rename(&title))?,
            Action::AddSpeaker => self.edit(Conversation::add_speaker)?,
            Action::RemoveSpeaker { index } => self.edit(|c| c.remove_speaker(index))?,
            Action::UpdateSpeaker { index, name, voice, speed } => {
                self.edit(|c| c.update_speaker(index, Speaker { name, voice, speed }))?;
            }
            Action::WriteAs { index } => self.edit(|c| c.write_as(index))?,
            Action::AddText { text } => self.edit(|c| c.add_text(&text))?,
            Action::EditLine { id, text } => self.edit(|c| c.edit_line(id, &text))?,
            Action::SetLineSpeaker { id, speaker } => self.edit(|c| c.set_line_speaker(id, speaker))?,
            Action::RemoveLine { id } => self.edit(|c| {
                c.remove_line(id);
                Ok(())
            })?,
            Action::MoveLine { id, to } => self.edit(|c| c.move_line(id, to))?,
            Action::ToggleBreak { id, at } => self.edit(|c| c.toggle_break(id, at))?,
            Action::Generate => self.generate()?,
            Action::CancelGenerate => shared.cancel_generate.store(true, Ordering::Relaxed),
            Action::Play { line } => self.play(line)?,
            Action::PreviewVoice { voice, speed } => self.preview(voice, speed)?,
            Action::Pause => shared.player.pause(),
            Action::Resume => shared.player.resume(),
            Action::Seek { to } => shared.player.seek(to),
            Action::Stop => shared.player.stop(),
            Action::DownloadModel => self.download_model()?,
            Action::CancelDownload => shared.cancel_download.store(true, Ordering::Relaxed),
            Action::DeleteModel => self.delete_model()?,
            Action::SetPinyin { show } => {
                let mut state = lock(&shared.state);
                state.settings.show_pinyin = show;
                shared.store.save_settings(&state.settings)?;
            }
            Action::SetTurnPause { seconds } => {
                let mut state = lock(&shared.state);
                state.settings.turn_pause = seconds.clamp(0.0, 2.0);
                shared.store.save_settings(&state.settings)?;
            }
        }
        shared.publish();
        Ok(())
    }

    /// Write the open conversation to a WAV or M4A file.
    pub fn export(&self, path: &Path) -> Result<()> {
        let (samples, _) = self.0.mix()?;
        audio::export(path, &samples)
    }

    pub fn current_title(&self) -> Option<String> {
        lock(&self.0.state).current().map(|c| c.title.clone())
    }

    /// Change the open conversation and save it. A failed edit changes nothing.
    fn edit(&self, change: impl FnOnce(&mut Conversation) -> Result<()>) -> Result<()> {
        let mut state = lock(&self.0.state);
        let Some(index) = state.current_index() else { return user("Chưa mở hội thoại nào") };
        let mut edited = state.conversations[index].clone();
        change(&mut edited)?;
        self.0.store.save(&edited)?;
        state.conversations[index] = edited;
        Ok(())
    }

    fn delete(&self, id: &str) -> Result<()> {
        let mut state = lock(&self.0.state);
        self.0.store.delete(id)?;
        state.conversations.retain(|c| c.id != id);
        if state.settings.current.as_deref() == Some(id) {
            self.0.player.stop();
            state.settings.current = state.conversations.first().map(|c| c.id.clone());
            self.0.store.save_settings(&state.settings)?;
        }
        Ok(())
    }

    fn generate(&self) -> Result<()> {
        let shared = &self.0;
        let (conversation, jobs) = {
            let mut state = lock(&shared.state);
            if state.model != ModelStatus::Ready {
                return user("Chưa có model giọng. Hãy tải model trước.");
            }
            if state.generating.is_some() {
                return Ok(());
            }
            let Some(current) = state.current().cloned() else { return user("Chưa mở hội thoại nào") };
            if current.lines.is_empty() {
                return user("Chưa có câu thoại nào");
            }
            let mut jobs: Vec<(String, String, Speaker)> = vec![];
            for line in &current.lines {
                let speaker = &current.speakers[line.speaker];
                let key = clip_key(&line.text, speaker);
                state.errors.remove(&key);
                if state.seconds(&shared.store, &key).is_none() && !jobs.iter().any(|j| j.0 == key) {
                    jobs.push((key, line.text.clone(), speaker.clone()));
                }
            }
            if !jobs.is_empty() {
                let (conversation, total) = (current.id.clone(), jobs.len());
                state.generating = Some(Generating { conversation, done: 0, total });
            }
            (current.id, jobs)
        };
        if jobs.is_empty() {
            (shared.emit)(Event::Generated(conversation));
            return Ok(());
        }
        shared.cancel_generate.store(false, Ordering::Relaxed);
        let app = self.clone();
        std::thread::spawn(move || {
            let shared = &app.0;
            let (mut made, mut stopped) = (0, false);
            for (key, text, speaker) in jobs {
                let result = shared.make_clip(&key, &text, &speaker, &shared.cancel_generate);
                let mut state = lock(&shared.state);
                match result {
                    Ok(_) => made += 1,
                    Err(Error::Cancelled) => {
                        stopped = true;
                        break;
                    }
                    Err(e) => {
                        state.errors.insert(key, e.to_string());
                    }
                }
                if let Some(generating) = &mut state.generating {
                    generating.done += 1;
                }
                drop(state);
                shared.publish();
            }
            lock(&shared.state).generating = None;
            shared.publish();
            if made > 0 && !stopped {
                (shared.emit)(Event::Generated(conversation));
            }
        });
        Ok(())
    }

    fn play(&self, line: Option<u32>) -> Result<()> {
        let (samples, starts) = self.0.mix()?;
        let from = line.and_then(|id| starts.iter().find(|s| s.0 == id)).map_or(0.0, |s| s.1);
        self.0.start_track(NowPlaying { voice: None, starts }, samples, from);
        Ok(())
    }

    fn preview(&self, id: String, speed: f32) -> Result<()> {
        let Some(voice) = voices::find(&id) else { return user("Không có giọng này") };
        {
            let mut state = lock(&self.0.state);
            if state.model != ModelStatus::Ready {
                return user("Chưa có model giọng. Hãy tải model trước.");
            }
            state.preparing_voice = Some(id.clone());
        }
        let text = if voice.lang == "zh" { "你好，很高兴认识你。" } else { "Hi there, it's nice to meet you." };
        let speaker = Speaker { name: String::new(), voice: id.clone(), speed: speed.clamp(0.5, 1.5) };
        let app = self.clone();
        std::thread::spawn(move || {
            let shared = &app.0;
            let key = clip_key(text, &speaker);
            let path = shared.store.clip(&key);
            let made = if path.exists() { Ok(()) } else { shared.make_clip(&key, text, &speaker, &AtomicBool::new(false)) };
            let samples = made.and_then(|()| audio::read_wav(&path));
            {
                // The user may have asked for another voice meanwhile; only the last one plays.
                let mut state = lock(&shared.state);
                if state.preparing_voice.as_deref() != Some(id.as_str()) {
                    return;
                }
                state.preparing_voice = None;
            }
            match samples {
                Ok(samples) => shared.start_track(NowPlaying { voice: Some(id), starts: vec![] }, samples, 0.0),
                Err(e) => (shared.emit)(Event::Error(e.to_string())),
            }
            shared.publish();
        });
        Ok(())
    }

    fn download_model(&self) -> Result<()> {
        {
            let mut state = lock(&self.0.state);
            if matches!(state.model, ModelStatus::Ready | ModelStatus::Downloading { .. } | ModelStatus::Checking) {
                return Ok(());
            }
            state.model = ModelStatus::Downloading { percent: 0 };
        }
        self.0.cancel_download.store(false, Ordering::Relaxed);
        let app = self.clone();
        std::thread::spawn(move || {
            let shared = &app.0;
            let status = match shared.install() {
                Ok(()) => ModelStatus::Ready,
                Err(Error::Cancelled) => ModelStatus::Missing,
                Err(e) => ModelStatus::Failed { message: e.to_string() },
            };
            shared.set_model(status);
        });
        Ok(())
    }

    fn delete_model(&self) -> Result<()> {
        let mut state = lock(&self.0.state);
        if state.generating.is_some() || matches!(state.model, ModelStatus::Downloading { .. } | ModelStatus::Checking) {
            return user("Model đang được dùng. Hãy đợi xong rồi xóa.");
        }
        *lock(&self.0.engine) = None;
        model::remove(&self.0.store.model_dir())?;
        state.model = ModelStatus::Missing;
        state.lexicon = Arc::default();
        Ok(())
    }
}

impl Shared {
    /// Sent while the state is locked, so snapshots always arrive in order.
    fn publish(&self) {
        let mut state = lock(&self.state);
        let snapshot = state.snapshot(&self.store);
        (self.emit)(Event::State(Box::new(snapshot)));
    }

    fn select(&self, state: &mut State, id: String) -> Result<()> {
        if !state.conversations.iter().any(|c| c.id == id) {
            return user("Hội thoại này không còn nữa");
        }
        if state.settings.current.as_ref() != Some(&id) {
            self.player.stop();
            state.settings.current = Some(id);
            self.store.save_settings(&state.settings)?;
        }
        Ok(())
    }

    fn set_model(&self, status: ModelStatus) {
        lock(&self.state).model = status;
        self.publish();
    }

    fn install(&self) -> Result<()> {
        let dir = self.store.model_dir();
        model::download(&dir, &self.cancel_download, |percent| self.set_model(ModelStatus::Downloading { percent }))?;
        self.set_model(ModelStatus::Checking);
        let lexicon = Arc::new(Lexicon::load(&dir)?);
        let engine = (self.load)(&dir)?;
        engine.speak("你好。Hello.", &VOICES[0], 1.0, &lexicon, &AtomicBool::new(false))?;
        *lock(&self.engine) = Some(engine);
        lock(&self.state).lexicon = lexicon;
        Ok(())
    }

    /// Synthesize one line and keep it on disk.
    fn make_clip(&self, key: &str, text: &str, speaker: &Speaker, cancel: &AtomicBool) -> Result<()> {
        let Some(voice) = voices::find(&speaker.voice) else { return user("Giọng của người nói này không còn") };
        let lexicon = lock(&self.state).lexicon.clone();
        let samples = {
            let mut engine = lock(&self.engine);
            if engine.is_none() {
                *engine = Some((self.load)(&self.store.model_dir())?);
            }
            let Some(engine) = engine.as_ref() else { return user("Model giọng chưa sẵn sàng") };
            engine.speak(text, voice, speaker.speed, &lexicon, cancel)?
        };
        audio::write_wav(&self.store.clip(key), &samples)
    }

    /// Join every finished line of the open conversation. Returns where each line starts.
    fn mix(&self) -> Result<(Vec<f32>, Starts)> {
        let (keys, pause) = {
            let mut state = lock(&self.state);
            let Some(current) = state.current().cloned() else { return user("Chưa mở hội thoại nào") };
            let keys = current.lines.iter().map(|l| (l.id, clip_key(&l.text, &current.speakers[l.speaker])));
            let ready: Vec<_> = keys.filter(|(_, key)| state.seconds(&self.store, key).is_some()).collect();
            (ready, state.settings.turn_pause)
        };
        if keys.is_empty() {
            return user("Chưa có âm thanh. Hãy tạo âm thanh trước.");
        }
        let (mut samples, mut starts) = (vec![], vec![]);
        for (id, key) in keys {
            if !samples.is_empty() {
                samples.extend(audio::silence(pause));
            }
            starts.push((id, audio::seconds(samples.len())));
            samples.extend(audio::read_wav(&self.store.clip(&key))?);
        }
        Ok((samples, starts))
    }

    fn start_track(&self, now: NowPlaying, samples: Vec<f32>, from: f32) {
        let track = self.tracks.fetch_add(1, Ordering::Relaxed).to_string();
        {
            // The player may still report the previous track once, so keep that one too.
            let mut tracks = lock(&self.now_playing);
            if tracks.len() > 1 {
                tracks.retain(|id, _| id.parse::<u64>().is_ok_and(|id| id + 1 == track.parse().unwrap_or(0)));
            }
            tracks.insert(track.clone(), now);
        }
        self.player.play(track, Arc::new(samples), from);
    }
}

impl State {
    fn current_index(&self) -> Option<usize> {
        let id = self.settings.current.as_ref()?;
        self.conversations.iter().position(|c| &c.id == id)
    }

    fn current(&self) -> Option<&Conversation> {
        self.current_index().map(|i| &self.conversations[i])
    }

    /// Length of a finished clip, or nothing when it still has to be made.
    fn seconds(&mut self, store: &Store, key: &str) -> Option<f32> {
        if let Some(seconds) = self.clip_seconds.get(key) {
            return Some(*seconds);
        }
        let seconds = store.clip_seconds(key)?;
        self.clip_seconds.insert(key.into(), seconds);
        Some(seconds)
    }

    fn snapshot(&mut self, store: &Store) -> Snapshot {
        let current = self.current().cloned().map(|c| self.view(store, &c));
        Snapshot {
            conversations: self.conversations.iter().map(|c| Summary { id: c.id.clone(), title: c.title.clone() }).collect(),
            current,
            voices: VOICES.to_vec(),
            model: self.model.clone(),
            model_megabytes: (model::total_bytes() / 1_000_000) as u32,
            generating: self.generating.clone(),
            preparing_voice: self.preparing_voice.clone(),
            settings: self.settings.clone(),
        }
    }

    fn view(&mut self, store: &Store, c: &Conversation) -> ConversationView {
        let has_lexicon = self.model == ModelStatus::Ready;
        let (mut duration, mut ready) = (0.0, 0);
        let mut lines = Vec::with_capacity(c.lines.len());
        for line in &c.lines {
            let key = clip_key(&line.text, &c.speakers[line.speaker]);
            let seconds = self.seconds(store, &key);
            ready += usize::from(seconds.is_some());
            duration += seconds.unwrap_or(0.0);
            lines.push(LineView {
                id: line.id,
                speaker: line.speaker,
                text: line.text.clone(),
                tokens: tokens(&line.text),
                ready: seconds.is_some(),
                error: self.errors.get(&key).cloned(),
                unknown: if has_lexicon { self.lexicon.unknown_words(&line.text) } else { vec![] },
            });
        }
        let removable = |i: usize| c.speakers.len() > 1 && !c.lines.iter().any(|l| l.speaker == i);
        ConversationView {
            id: c.id.clone(),
            title: c.title.clone(),
            speakers: (c.speakers.iter().enumerate())
                .map(|(i, s)| SpeakerView { name: s.name.clone(), voice: s.voice.clone(), speed: s.speed, removable: removable(i) })
                .collect(),
            pending: lines.len() - ready,
            lines,
            writing_as: c.writing_as,
            duration: duration + self.settings.turn_pause * ready.saturating_sub(1) as f32,
        }
    }
}

fn locate(tracks: &HashMap<String, NowPlaying>, progress: Progress) -> Playback {
    let now = tracks.get(&progress.track);
    Playback {
        voice: now.and_then(|n| n.voice.clone()),
        line: now.and_then(|n| n.starts.iter().rev().find(|(_, start)| *start <= progress.position + 0.01)).map(|s| s.0),
        position: progress.position,
        duration: progress.duration,
        playing: progress.playing,
    }
}

/// Milliseconds since 1970, so sorting by id sorts by age.
fn new_id(existing: &[Conversation]) -> String {
    let mut id = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    while existing.iter().any(|c| c.id == id.to_string()) {
        id += 1;
    }
    id.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{Receiver, channel};
    use std::time::Duration;

    /// Speaks a tone, fails on lines containing 坏, and takes a moment for each line.
    struct Fake;
    impl Speak for Fake {
        fn speak(&self, line: &str, _: &Voice, _: f32, _: &Lexicon, cancel: &AtomicBool) -> Result<Vec<f32>> {
            std::thread::sleep(Duration::from_millis(20));
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            if line.contains('坏') { user("hỏng") } else { Ok(vec![0.1; 24_000]) }
        }
    }

    struct Harness {
        app: App,
        events: Receiver<Event>,
        _dir: tempfile::TempDir,
    }

    fn start(lines: &str) -> Harness {
        let dir = tempfile::tempdir().unwrap();
        let (sender, events) = channel();
        let sender = Mutex::new(sender);
        let emit: Emit = Arc::new(move |e| drop(lock(&sender).send(e)));
        let app = App::open_with(dir.path(), dir.path(), emit, Box::new(|_| Ok(Box::new(Fake)))).unwrap();
        lock(&app.0.state).model = ModelStatus::Ready;
        app.dispatch(Action::NewConversation).unwrap();
        app.dispatch(Action::AddText { text: lines.into() }).unwrap();
        Harness { app, events, _dir: dir }
    }

    impl Harness {
        fn view(&self) -> ConversationView {
            lock(&self.app.0.state).snapshot(&self.app.0.store).current.unwrap()
        }

        fn run(&self) -> bool {
            self.app.dispatch(Action::Generate).unwrap();
            self.wait_idle();
            self.events.try_iter().any(|e| matches!(e, Event::Generated(_)))
        }

        fn wait_idle(&self) {
            while lock(&self.app.0.state).generating.is_some() {
                std::thread::sleep(Duration::from_millis(5));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn only_changed_lines_are_made_again() {
        let h = start("一\n二\n三");
        assert_eq!(h.view().pending, 3);
        assert!(h.run());
        assert_eq!(h.view().pending, 0);
        assert!((h.view().duration - 4.0).abs() < 0.01);
        h.app.dispatch(Action::EditLine { id: 2, text: "四".into() }).unwrap();
        assert_eq!(h.view().pending, 1);
        h.app.dispatch(Action::EditLine { id: 2, text: "二".into() }).unwrap();
        assert_eq!(h.view().pending, 0);
    }

    #[test]
    fn a_failed_line_leaves_the_others_usable() {
        let h = start("一\n坏\n三");
        assert!(h.run());
        let view = h.view();
        assert_eq!(view.lines.iter().map(|l| l.ready).collect::<Vec<_>>(), [true, false, true]);
        assert_eq!(view.lines[1].error.as_deref(), Some("hỏng"));
        let (samples, starts) = h.app.0.mix().unwrap();
        assert_eq!(samples.len(), 24_000 * 5 / 2);
        assert_eq!(starts, [(1, 0.0), (3, 1.5)]);
    }

    #[test]
    fn cancel_keeps_finished_lines() {
        let h = start("一\n二\n三\n四\n五\n六\n七\n八");
        h.app.dispatch(Action::Generate).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        h.app.dispatch(Action::CancelGenerate).unwrap();
        h.wait_idle();
        assert!((1..8).contains(&h.view().pending), "{}", h.view().pending);
        assert!(!h.events.try_iter().any(|e| matches!(e, Event::Generated(_))));
    }

    #[test]
    fn a_refused_edit_changes_nothing() {
        let h = start("一");
        assert!(h.app.dispatch(Action::AddText { text: "A: 1\nB: 2\nC: 3\nD: 4".into() }).is_err());
        assert_eq!(h.view().lines.len(), 1);
    }

    #[test]
    fn playback_points_at_the_line_being_read() {
        let now = NowPlaying { voice: None, starts: vec![(7, 0.0), (9, 1.5)] };
        let tracks = HashMap::from([("t".to_string(), now)]);
        let at = |position| locate(&tracks, Progress { track: "t".into(), position, duration: 3.0, playing: true }).line;
        assert_eq!((at(0.2), at(1.4), at(1.5)), (Some(7), Some(7), Some(9)));
    }

    #[test]
    fn deleting_the_last_conversation_leaves_none_open() {
        let h = start("一");
        for c in h.app.0.store.load_conversations().unwrap() {
            h.app.dispatch(Action::DeleteConversation { id: c.id }).unwrap();
        }
        assert!(lock(&h.app.0.state).snapshot(&h.app.0.store).current.is_none());
    }
}
