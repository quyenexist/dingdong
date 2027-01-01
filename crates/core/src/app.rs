//! Application state. The UI sends an [`Action`] and draws the [`Snapshot`] it gets back.
use crate::cli::{Ask, Cli, CliStatus, Provider, ProviderView};
use crate::lexicon::Lexicon;
use crate::listen::{Check, Listener};
use crate::model::{self, Model, ModelStatus};
use crate::pinyin::{Token, tokens};
use crate::player::{Player, Progress};
use crate::script::{Conversation, Speaker};
use crate::store::{Settings, Store, clip_key};
use crate::tts::Engine;
use crate::voices::{self, VOICES, Voice};
use crate::writer::{self, Brief, Draft, DraftLine, ScriptLanguage, Stage, Step};
use crate::{Error, Language, Result, audio, user};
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
    OpenConversation {
        id: String,
    },
    RenameConversation {
        title: String,
    },
    DeleteConversation {
        id: String,
    },
    AddSpeaker,
    RemoveSpeaker {
        index: usize,
    },
    UpdateSpeaker {
        index: usize,
        name: String,
        voice: String,
        speed: f32,
    },
    WriteAs {
        index: usize,
    },
    AddText {
        text: String,
    },
    EditLine {
        id: u32,
        text: String,
    },
    SetLineSpeaker {
        id: u32,
        speaker: usize,
    },
    RemoveLine {
        id: u32,
    },
    MoveLine {
        id: u32,
        to: usize,
    },
    ToggleBreak {
        id: u32,
        at: usize,
    },
    Generate,
    CancelGenerate,
    /// Play the conversation, from one line when given.
    Play {
        line: Option<u32>,
    },
    PreviewVoice {
        voice: String,
        speed: f32,
    },
    Pause,
    Resume,
    Seek {
        to: f32,
    },
    Stop,
    DownloadModel {
        model: Model,
    },
    CancelDownload {
        model: Model,
    },
    DeleteModel {
        model: Model,
    },
    SetLanguage {
        language: Language,
    },
    SetPinyin {
        show: bool,
    },
    SetTurnPause {
        seconds: f32,
    },
    /// Look again which AI programs are installed and signed in.
    CheckProviders,
    SetProvider {
        provider: Provider,
    },
    SetClaudeAccount {
        id: String,
    },
    /// Have the chosen AI write a script for the open conversation.
    WriteScript {
        brief: Brief,
    },
    CancelWriting,
    /// Replace the open conversation with the written script.
    UseDraft,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Snapshot {
    pub conversations: Vec<Summary>,
    pub current: Option<ConversationView>,
    pub voices: Vec<Voice>,
    pub voice_model: ModelView,
    pub listener_model: ModelView,
    pub generating: Option<Generating>,
    /// Voice whose sample is being prepared.
    pub preparing_voice: Option<String>,
    pub settings: Settings,
    pub providers: Vec<ProviderView>,
    /// Script being written for the open conversation, or waiting to be used.
    pub writing: Option<WritingView>,
    /// A script for another conversation is being written.
    pub writing_elsewhere: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct WritingView {
    /// Nothing when the AI has stopped.
    pub stage: Option<Stage>,
    pub title: String,
    pub speakers: Vec<String>,
    pub lines: Vec<DraftLineView>,
    /// The script is whole and can be used.
    pub usable: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DraftLineView {
    pub speaker: usize,
    pub tokens: Vec<Token>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ModelView {
    pub model: Model,
    pub status: ModelStatus,
    pub megabytes: u32,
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
    /// Lines with audio that nobody has listened to yet. Always 0 without the listening model.
    pub unchecked: usize,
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
    /// Result of listening to the finished audio.
    pub check: Option<Check>,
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

/// What listens to the sound afterwards. Replaced by a fake in tests.
pub trait Hear {
    fn check(&self, line: &str, samples: &[f32]) -> Check;
}

impl Hear for Listener {
    fn check(&self, line: &str, samples: &[f32]) -> Check {
        Self::check(self, line, samples)
    }
}

struct Loaders {
    speak: fn(&Path) -> Result<Box<dyn Speak>>,
    hear: fn(&Path) -> Result<Box<dyn Hear>>,
    ask: fn(Provider, Option<String>) -> Result<Box<dyn Ask>>,
}

const MODELS: Loaders = Loaders {
    speak: |dir| Ok(Box::new(Engine::load(dir)?)),
    hear: |dir| Ok(Box::new(Listener::load(dir)?)),
    ask: |provider, account| Ok(Box::new(Cli::open(provider, account)?)),
};

/// A script the AI is writing or has written, kept apart until the user takes it.
struct Writing {
    language: ScriptLanguage,
    stage: Option<Stage>,
    draft: Draft,
    usable: bool,
    error: Option<String>,
}

/// One line to work on: make its audio, listen to it, or both.
struct Job {
    key: String,
    text: String,
    speaker: Speaker,
    make: bool,
}

/// Line ids with the second each one starts at.
type Starts = Vec<(u32, f32)>;
type Emit = Arc<dyn Fn(Event) + Send + Sync>;

struct State {
    settings: Settings,
    conversations: Vec<Conversation>,
    voice_model: ModelStatus,
    listener_model: ModelStatus,
    lexicon: Arc<Lexicon>,
    generating: Option<Generating>,
    preparing_voice: Option<String>,
    errors: HashMap<String, String>,
    clip_seconds: HashMap<String, f32>,
    checks: HashMap<String, Check>,
    providers: Vec<ProviderView>,
    /// By conversation.
    writings: HashMap<String, Writing>,
    /// Conversation the AI is busy with.
    writing_for: Option<String>,
}

/// What is loaded in the player: a voice sample, or lines with their start times.
#[derive(Default)]
struct NowPlaying {
    voice: Option<String>,
    starts: Starts,
}

struct Shared {
    store: Store,
    state: Arc<Mutex<State>>,
    engine: Mutex<Option<Box<dyn Speak>>>,
    load: Loaders,
    now_playing: Arc<Mutex<HashMap<String, NowPlaying>>>,
    player: Player,
    tracks: AtomicU64,
    cancel_generate: AtomicBool,
    cancel_voice_download: AtomicBool,
    cancel_listener_download: AtomicBool,
    cancel_writing: AtomicBool,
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
        Self::open_with(data, cache, emit, MODELS)
    }

    fn open_with(data: &Path, cache: &Path, emit: Emit, load: Loaders) -> Result<Self> {
        let store = Store::open(data, cache)?;
        let mut settings = store.load_settings();
        let mut conversations = store.load_conversations()?;
        if conversations.is_empty() {
            conversations.push(Conversation::sample(new_id(&[]), settings.language));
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

        let status = |model: Model| match model.is_installed(&store.model_dir(model)) {
            true => ModelStatus::Ready,
            false => ModelStatus::Missing,
        };
        let (voice_model, listener_model) = (status(Model::Voice), status(Model::Listener));
        let lexicon = match voice_model {
            ModelStatus::Ready => Lexicon::load(&store.model_dir(Model::Voice))?,
            _ => Lexicon::default(),
        };
        let state = Arc::new(Mutex::new(State {
            settings,
            conversations,
            voice_model,
            listener_model,
            lexicon: Arc::new(lexicon),
            generating: None,
            preparing_voice: None,
            errors: HashMap::new(),
            clip_seconds: HashMap::new(),
            checks: HashMap::new(),
            providers: vec![],
            writings: HashMap::new(),
            writing_for: None,
        }));
        let now_playing = Arc::new(Mutex::new(HashMap::new()));
        let (tracks, report, fail, shown) = (now_playing.clone(), emit.clone(), emit.clone(), state.clone());
        let player = Player::new(
            move |progress| report(Event::Playback(progress.map(|p| locate(&lock(&tracks), p)))),
            move |reason| {
                let problem = lock(&shown)
                    .settings
                    .language
                    .pick("The speaker could not be opened", "Không mở được loa")
                    .to_string();
                fail(Event::Error(format!("{problem}: {reason}")));
            },
        );
        Ok(Self(Arc::new(Shared {
            store,
            state,
            engine: Mutex::new(None),
            load,
            now_playing,
            player,
            tracks: AtomicU64::new(0),
            cancel_generate: AtomicBool::new(false),
            cancel_voice_download: AtomicBool::new(false),
            cancel_listener_download: AtomicBool::new(false),
            cancel_writing: AtomicBool::new(false),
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
                let conversation = Conversation::new(id.clone(), state.settings.language);
                shared.store.save(&conversation)?;
                state.conversations.insert(0, conversation);
                shared.select(&mut state, id)?;
            }
            Action::OpenConversation { id } => shared.select(&mut lock(&shared.state), id)?,
            Action::DeleteConversation { id } => self.delete(&id)?,
            Action::RenameConversation { title } => self.edit(|c| c.rename(&title))?,
            Action::AddSpeaker => {
                let language = self.language();
                self.edit(|c| c.add_speaker(language))?;
            }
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
            Action::DownloadModel { model } => self.download_model(model),
            Action::CancelDownload { model } => shared.cancel_download(model).store(true, Ordering::Relaxed),
            Action::DeleteModel { model } => self.delete_model(model)?,
            Action::SetLanguage { language } => {
                let mut state = lock(&shared.state);
                state.settings.language = language;
                shared.store.save_settings(&state.settings)?;
            }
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
            Action::CheckProviders => self.check_providers(),
            Action::SetProvider { provider } => {
                let mut state = lock(&shared.state);
                state.settings.provider = provider;
                shared.store.save_settings(&state.settings)?;
            }
            Action::SetClaudeAccount { id } => {
                let mut state = lock(&shared.state);
                state.settings.claude_account = Some(id);
                shared.store.save_settings(&state.settings)?;
            }
            Action::WriteScript { brief } => self.write_script(brief)?,
            Action::CancelWriting => shared.cancel_writing.store(true, Ordering::Relaxed),
            Action::UseDraft => self.use_draft()?,
        }
        shared.publish();
        Ok(())
    }

    /// Write the open conversation to a WAV or M4A file.
    pub fn export(&self, path: &Path) -> Result<()> {
        let (samples, _) = self.0.mix()?;
        audio::export(path, &samples)
    }

    pub fn language(&self) -> Language {
        lock(&self.0.state).settings.language
    }

    pub fn current_title(&self) -> Option<String> {
        lock(&self.0.state).current().map(|c| c.title.clone())
    }

    /// Change the open conversation and save it. A failed edit changes nothing.
    fn edit(&self, change: impl FnOnce(&mut Conversation) -> Result<()>) -> Result<()> {
        let mut state = lock(&self.0.state);
        let Some(index) = state.current_index() else {
            return user("No conversation is open", "Chưa mở hội thoại nào");
        };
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
        state.writings.remove(id);
        if state.writing_for.as_deref() == Some(id) {
            self.0.cancel_writing.store(true, Ordering::Relaxed);
        }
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
            if state.voice_model != ModelStatus::Ready {
                return user("Download the voice model first.", "Chưa có model giọng. Hãy tải model trước.");
            }
            if state.generating.is_some() {
                return Ok(());
            }
            let Some(current) = state.current().cloned() else {
                return user("No conversation is open", "Chưa mở hội thoại nào");
            };
            if current.lines.is_empty() {
                return user("There are no lines yet", "Chưa có câu thoại nào");
            }
            let listening = state.listener_model == ModelStatus::Ready;
            let mut jobs: Vec<Job> = vec![];
            for line in &current.lines {
                let speaker = &current.speakers[line.speaker];
                let key = clip_key(&line.text, speaker);
                state.errors.remove(&key);
                let make = state.seconds(&shared.store, &key).is_none();
                let check = listening && state.check(&shared.store, &key).is_none();
                if (make || check) && !jobs.iter().any(|j| j.key == key) {
                    jobs.push(Job { key, text: line.text.clone(), speaker: speaker.clone(), make });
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
            // Opened for this run only: it takes half a second to load and a lot of memory to keep.
            let listening = lock(&shared.state).listener_model == ModelStatus::Ready;
            let hear = listening.then(|| (shared.load.hear)(&shared.store.model_dir(Model::Listener)));
            let hear = hear.and_then(|loaded| loaded.map_err(|e| shared.complain(&e)).ok());
            let (mut done, mut stopped) = (0, false);
            for job in jobs {
                let result = shared.run(&job, hear.as_deref());
                let mut state = lock(&shared.state);
                match result {
                    Ok(()) => done += 1,
                    Err(Error::Cancelled) => {
                        stopped = true;
                        break;
                    }
                    Err(e) => {
                        let message = e.text(state.settings.language);
                        state.errors.insert(job.key, message);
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
            if done > 0 && !stopped {
                (shared.emit)(Event::Generated(conversation));
            }
        });
        Ok(())
    }

    fn check_providers(&self) {
        {
            let mut state = lock(&self.0.state);
            if state.providers.iter().any(|p| p.status == CliStatus::Checking) {
                return;
            }
            state.providers = Provider::ALL.map(ProviderView::checking).to_vec();
        }
        for (i, provider) in Provider::ALL.into_iter().enumerate() {
            let app = self.clone();
            std::thread::spawn(move || {
                let view = ProviderView::check(provider);
                lock(&app.0.state).providers[i] = view;
                app.0.publish();
            });
        }
    }

    fn write_script(&self, brief: Brief) -> Result<()> {
        writer::check(&brief)?;
        let shared = &self.0;
        let (id, women, ai) = {
            let mut state = lock(&shared.state);
            if state.writing_for.is_some() {
                return user("A script is already being written", "Đang viết một kịch bản khác");
            }
            let Some(current) = state.current() else {
                return user("No conversation is open", "Chưa mở hội thoại nào");
            };
            let id = current.id.clone();
            let cast = current.cast(brief.speakers, brief.language);
            let women: Vec<bool> = cast.iter().map(|s| voices::find(&s.voice).is_some_and(|v| v.female)).collect();
            let ai = (shared.load.ask)(state.settings.provider, state.claude_account()?)?;
            let (language, stage) = (brief.language, Some(Stage::Drafting));
            let writing = Writing { language, stage, draft: Draft::default(), usable: false, error: None };
            state.writings.insert(id.clone(), writing);
            state.writing_for = Some(id.clone());
            shared.cancel_writing.store(false, Ordering::Relaxed);
            (id, women, ai)
        };
        let app = self.clone();
        std::thread::spawn(move || {
            let shared = &app.0;
            // Gone when the conversation was deleted meanwhile.
            let update = |change: &mut dyn FnMut(&mut Writing)| {
                if let Some(writing) = lock(&shared.state).writings.get_mut(&id) {
                    change(writing);
                }
                shared.publish();
            };
            let result = writer::write(ai.as_ref(), &brief, &women, &shared.cancel_writing, &mut |step| match step {
                Step::Stage(stage) => update(&mut |w| w.stage = Some(stage)),
                Step::Lines(lines) => update(&mut |w| w.draft.lines = lines.clone()),
                Step::Draft(draft) => update(&mut |w| (w.draft, w.usable) = (draft.clone(), true)),
            });
            let mut state = lock(&shared.state);
            state.writing_for = None;
            let language = state.settings.language;
            let cancelled = matches!(result, Err(Error::Cancelled));
            if let Some(writing) = state.writings.get_mut(&id) {
                writing.stage = None;
                match result {
                    Ok(draft) => writing.draft = draft,
                    Err(Error::Cancelled) => {}
                    Err(e) => writing.error = Some(e.text(language)),
                }
                if cancelled && !writing.usable {
                    state.writings.remove(&id);
                }
            }
            drop(state);
            shared.publish();
        });
        Ok(())
    }

    fn use_draft(&self) -> Result<()> {
        let (id, draft, language) = {
            let state = lock(&self.0.state);
            let current = state.current().and_then(|c| Some((c.id.clone(), state.writings.get(&c.id)?)));
            match current {
                Some((id, w)) if w.usable && w.stage.is_none() => (id, w.draft.clone(), w.language),
                _ => return user("There is no finished script", "Chưa có kịch bản hoàn chỉnh"),
            }
        };
        self.edit(|c| c.use_draft(&draft, language))?;
        lock(&self.0.state).writings.remove(&id);
        Ok(())
    }

    fn play(&self, line: Option<u32>) -> Result<()> {
        let (samples, starts) = self.0.mix()?;
        let from = line.and_then(|id| starts.iter().find(|s| s.0 == id)).map_or(0.0, |s| s.1);
        self.0.start_track(NowPlaying { voice: None, starts }, samples, from);
        Ok(())
    }

    fn preview(&self, id: String, speed: f32) -> Result<()> {
        let Some(voice) = voices::find(&id) else {
            return user("This voice does not exist", "Không có giọng này");
        };
        {
            let mut state = lock(&self.0.state);
            if state.voice_model != ModelStatus::Ready {
                return user("Download the voice model first.", "Chưa có model giọng. Hãy tải model trước.");
            }
            state.preparing_voice = Some(id.clone());
        }
        let text =
            if voice.lang == "zh" { "你好，很高兴认识你。" } else { "Hi there, it's nice to meet you." };
        let speaker = Speaker { name: String::new(), voice: id.clone(), speed: speed.clamp(0.5, 1.5) };
        let app = self.clone();
        std::thread::spawn(move || {
            let shared = &app.0;
            let key = clip_key(text, &speaker);
            let path = shared.store.clip(&key);
            let made =
                if path.exists() { Ok(()) } else { shared.make_clip(&key, text, &speaker, &AtomicBool::new(false)) };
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
                Err(e) => shared.complain(&e),
            }
            shared.publish();
        });
        Ok(())
    }

    fn download_model(&self, model: Model) {
        {
            let mut state = lock(&self.0.state);
            let status = state.status(model);
            if matches!(status, ModelStatus::Ready | ModelStatus::Downloading { .. } | ModelStatus::Checking) {
                return;
            }
            *status = ModelStatus::Downloading { percent: 0 };
        }
        self.0.cancel_download(model).store(false, Ordering::Relaxed);
        let app = self.clone();
        std::thread::spawn(move || {
            let shared = &app.0;
            let status = match shared.install(model) {
                Ok(()) => ModelStatus::Ready,
                Err(Error::Cancelled) => ModelStatus::Missing,
                Err(e) => ModelStatus::Failed { message: e.text(app.language()) },
            };
            shared.set_model(model, status);
        });
    }

    fn delete_model(&self, model: Model) -> Result<()> {
        let mut state = lock(&self.0.state);
        let loading = matches!(state.status(model), ModelStatus::Downloading { .. } | ModelStatus::Checking);
        if loading || state.generating.is_some() {
            return user(
                "The model is in use. Wait until it is done, then delete it.",
                "Model đang được dùng. Hãy đợi xong rồi xóa.",
            );
        }
        if model == Model::Voice {
            *lock(&self.0.engine) = None;
            state.lexicon = Arc::default();
        }
        model::remove(&self.0.store.model_dir(model))?;
        *state.status(model) = ModelStatus::Missing;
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
            return user("This conversation no longer exists", "Hội thoại này không còn nữa");
        }
        if state.settings.current.as_ref() != Some(&id) {
            self.player.stop();
            state.settings.current = Some(id);
            self.store.save_settings(&state.settings)?;
        }
        Ok(())
    }

    fn complain(&self, error: &Error) {
        let message = error.text(lock(&self.state).settings.language);
        (self.emit)(Event::Error(message));
    }

    fn cancel_download(&self, model: Model) -> &AtomicBool {
        match model {
            Model::Voice => &self.cancel_voice_download,
            Model::Listener => &self.cancel_listener_download,
        }
    }

    fn set_model(&self, model: Model, status: ModelStatus) {
        *lock(&self.state).status(model) = status;
        self.publish();
    }

    fn install(&self, model: Model) -> Result<()> {
        let dir = self.store.model_dir(model);
        model.download(&dir, self.cancel_download(model), |percent| {
            self.set_model(model, ModelStatus::Downloading { percent });
        })?;
        self.set_model(model, ModelStatus::Checking);
        if model == Model::Listener {
            (self.load.hear)(&dir)?;
            return Ok(());
        }
        let lexicon = Arc::new(Lexicon::load(&dir)?);
        let engine = (self.load.speak)(&dir)?;
        engine.speak("你好。Hello.", &VOICES[0], 1.0, &lexicon, &AtomicBool::new(false))?;
        *lock(&self.engine) = Some(engine);
        lock(&self.state).lexicon = lexicon;
        Ok(())
    }

    fn run(&self, job: &Job, hear: Option<&dyn Hear>) -> Result<()> {
        if self.cancel_generate.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        if job.make {
            self.make_clip(&job.key, &job.text, &job.speaker, &self.cancel_generate)?;
        }
        if let Some(hear) = hear {
            let check = hear.check(&job.text, &audio::read_wav(&self.store.clip(&job.key))?);
            self.store.save_check(&job.key, &check)?;
        }
        Ok(())
    }

    /// Synthesize one line and keep it on disk.
    fn make_clip(&self, key: &str, text: &str, speaker: &Speaker, cancel: &AtomicBool) -> Result<()> {
        let Some(voice) = voices::find(&speaker.voice) else {
            return user("This speaker's voice no longer exists", "Giọng của người nói này không còn");
        };
        let lexicon = lock(&self.state).lexicon.clone();
        let samples = {
            let mut engine = lock(&self.engine);
            if engine.is_none() {
                *engine = Some((self.load.speak)(&self.store.model_dir(Model::Voice))?);
            }
            let Some(engine) = engine.as_ref() else {
                return user("The voice model is not ready", "Model giọng chưa sẵn sàng");
            };
            engine.speak(text, voice, speaker.speed, &lexicon, cancel)?
        };
        audio::write_wav(&self.store.clip(key), &samples)
    }

    /// Join every finished line of the open conversation. Returns where each line starts.
    fn mix(&self) -> Result<(Vec<f32>, Starts)> {
        let (keys, pause) = {
            let mut state = lock(&self.state);
            let Some(current) = state.current().cloned() else {
                return user("No conversation is open", "Chưa mở hội thoại nào");
            };
            let keys = current.lines.iter().map(|l| (l.id, clip_key(&l.text, &current.speakers[l.speaker])));
            let ready: Vec<_> = keys.filter(|(_, key)| state.seconds(&self.store, key).is_some()).collect();
            (ready, state.settings.turn_pause)
        };
        if keys.is_empty() {
            return user("There is no audio yet. Create it first.", "Chưa có âm thanh. Hãy tạo âm thanh trước.");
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

impl Writing {
    fn view(&self) -> WritingView {
        let line = |l: &DraftLine| DraftLineView { speaker: l.speaker.saturating_sub(1), tokens: tokens(&l.text) };
        WritingView {
            stage: self.stage,
            title: self.draft.title.clone(),
            speakers: self.draft.speakers.clone(),
            lines: self.draft.lines.iter().map(line).collect(),
            usable: self.usable,
            error: self.error.clone(),
        }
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

    /// The Claude login to write with. Never guessed: the wrong one may belong to an employer.
    fn claude_account(&self) -> Result<Option<String>> {
        if self.settings.provider != Provider::Claude {
            return Ok(None);
        }
        let accounts = self.providers.iter().find(|p| p.provider == Provider::Claude).map_or(&[][..], |p| &p.accounts);
        let chosen = self.settings.claude_account.as_ref().filter(|id| accounts.iter().any(|a| a.id == **id));
        match (chosen, accounts) {
            (Some(id), _) => Ok(Some(id.clone())),
            (None, [only]) => Ok(Some(only.id.clone())),
            _ => user("Choose a Claude account first", "Hãy chọn tài khoản Claude trước"),
        }
    }

    fn status(&mut self, model: Model) -> &mut ModelStatus {
        match model {
            Model::Voice => &mut self.voice_model,
            Model::Listener => &mut self.listener_model,
        }
    }

    fn check(&mut self, store: &Store, key: &str) -> Option<Check> {
        if !self.checks.contains_key(key) {
            self.checks.insert(key.into(), store.load_check(key)?);
        }
        self.checks.get(key).cloned()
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
            conversations: self
                .conversations
                .iter()
                .map(|c| Summary { id: c.id.clone(), title: c.title.clone() })
                .collect(),
            current,
            voices: VOICES.to_vec(),
            voice_model: self.model_view(Model::Voice),
            listener_model: self.model_view(Model::Listener),
            generating: self.generating.clone(),
            preparing_voice: self.preparing_voice.clone(),
            settings: self.settings.clone(),
            providers: self.providers.clone(),
            writing: self.settings.current.as_ref().and_then(|id| self.writings.get(id)).map(Writing::view),
            writing_elsewhere: self.writing_for.is_some() && self.writing_for != self.settings.current,
        }
    }

    fn model_view(&mut self, model: Model) -> ModelView {
        ModelView { model, status: self.status(model).clone(), megabytes: model.megabytes() }
    }

    fn view(&mut self, store: &Store, c: &Conversation) -> ConversationView {
        let has_lexicon = self.voice_model == ModelStatus::Ready;
        let listening = self.listener_model == ModelStatus::Ready;
        let (mut duration, mut ready, mut unchecked) = (0.0, 0, 0);
        let mut lines = Vec::with_capacity(c.lines.len());
        for line in &c.lines {
            let key = clip_key(&line.text, &c.speakers[line.speaker]);
            let seconds = self.seconds(store, &key);
            ready += usize::from(seconds.is_some());
            duration += seconds.unwrap_or(0.0);
            let check = if seconds.is_some() { self.check(store, &key) } else { None };
            unchecked += usize::from(listening && seconds.is_some() && check.is_none());
            lines.push(LineView {
                id: line.id,
                speaker: line.speaker,
                text: line.text.clone(),
                tokens: tokens(&line.text),
                ready: seconds.is_some(),
                error: self.errors.get(&key).cloned(),
                unknown: if has_lexicon { self.lexicon.unknown_words(&line.text) } else { vec![] },
                check,
            });
        }
        let removable = |i: usize| c.speakers.len() > 1 && !c.lines.iter().any(|l| l.speaker == i);
        ConversationView {
            id: c.id.clone(),
            title: c.title.clone(),
            speakers: (c.speakers.iter().enumerate())
                .map(|(i, s)| SpeakerView {
                    name: s.name.clone(),
                    voice: s.voice.clone(),
                    speed: s.speed,
                    removable: removable(i),
                })
                .collect(),
            pending: lines.len() - ready,
            unchecked,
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
        line: now
            .and_then(|n| n.starts.iter().rev().find(|(_, start)| *start <= progress.position + 0.01))
            .map(|s| s.0),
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
    use crate::cli::{Account, Question};
    use crate::writer::{Length, Level};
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
            if line.contains('坏') { user("broken", "hỏng") } else { Ok(vec![0.1; 24_000]) }
        }
    }

    /// Mishears any line containing 错.
    struct FakeEar;
    impl Hear for FakeEar {
        fn check(&self, line: &str, samples: &[f32]) -> Check {
            assert!(!samples.is_empty());
            Check { heard: line.into(), misheard: line.matches('错').map(String::from).collect() }
        }
    }

    /// Writes one line naming its account. On the topic "slow" it then listens until cancelled.
    struct FakeWriter(Option<String>);
    impl Ask for FakeWriter {
        fn ask(&self, question: &Question, cancel: &AtomicBool, _: &mut dyn FnMut(&str)) -> Result<String> {
            if question.schema["properties"]["remarks"].is_null() {
                let slow = if question.text.contains("slow") { "slow" } else { "quick" };
                let text = format!("{slow} {}", self.0.as_deref().unwrap_or_default());
                return Ok(format!(
                    r#"{{"title":"T","speakers":["A","B"],"lines":[{{"speaker":2,"text":"{text}"}}]}}"#
                ));
            }
            while question.text.contains("slow") {
                if cancel.load(Ordering::Relaxed) {
                    return Err(Error::Cancelled);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(r#"{"remarks":[]}"#.into())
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
        let app = App::open_with(
            dir.path(),
            dir.path(),
            emit,
            Loaders {
                speak: |_| Ok(Box::new(Fake)),
                hear: |_| Ok(Box::new(FakeEar)),
                ask: |_, account| Ok(Box::new(FakeWriter(account))),
            },
        )
        .unwrap();
        lock(&app.0.state).voice_model = ModelStatus::Ready;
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

        fn sign_in(&self, accounts: &[&str]) {
            let accounts = accounts.iter().map(|id| Account { id: (*id).into(), label: (*id).into() }).collect();
            let view = ProviderView { accounts, status: CliStatus::Ready, ..ProviderView::checking(Provider::Claude) };
            lock(&self.app.0.state).providers = vec![view];
        }

        fn write(&self, topic: &str) -> Result<()> {
            let (language, level, length) = (ScriptLanguage::Chinese, Level::Beginner, Length::Short);
            self.app.dispatch(Action::WriteScript {
                brief: Brief { topic: topic.into(), language, level, speakers: 2, length },
            })
        }

        fn writing(&self) -> Option<WritingView> {
            lock(&self.app.0.state).snapshot(&self.app.0.store).writing
        }

        fn wait_writing(&self, done: fn(&WritingView) -> bool) {
            let start = std::time::Instant::now();
            while !self.writing().is_some_and(|w| done(&w)) {
                assert!(start.elapsed() < Duration::from_secs(5));
                std::thread::sleep(Duration::from_millis(5));
            }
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
        assert_eq!(view.lines[1].error.as_deref(), Some("broken"));
        let (samples, starts) = h.app.0.mix().unwrap();
        assert_eq!(samples.len(), 24_000 * 5 / 2);
        assert_eq!(starts, [(1, 0.0), (3, 1.5)]);
    }

    #[test]
    fn finished_lines_are_checked_once_the_listener_is_there() {
        let h = start("一\n错");
        assert!(h.run());
        assert!(h.view().lines.iter().all(|l| l.check.is_none()));
        assert_eq!(h.view().unchecked, 0);
        lock(&h.app.0.state).listener_model = ModelStatus::Ready;
        assert_eq!(h.view().unchecked, 2);
        assert!(h.run());
        let view = h.view();
        assert_eq!((view.unchecked, view.pending), (0, 0));
        assert!(view.lines[0].check.as_ref().unwrap().misheard.is_empty());
        assert_eq!(view.lines[1].check.as_ref().unwrap().misheard, ["错"]);
    }

    #[test]
    fn messages_follow_the_language() {
        let h = start("一");
        let refuse =
            || h.app.dispatch(Action::RenameConversation { title: " ".into() }).unwrap_err().text(h.app.language());
        assert_eq!(refuse(), "The conversation needs a name");
        h.app.dispatch(Action::SetLanguage { language: Language::Vi }).unwrap();
        assert_eq!(refuse(), "Tên hội thoại không được để trống");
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
        let at =
            |position| locate(&tracks, Progress { track: "t".into(), position, duration: 3.0, playing: true }).line;
        assert_eq!((at(0.2), at(1.4), at(1.5)), (Some(7), Some(7), Some(9)));
    }

    #[test]
    fn a_written_script_waits_until_it_is_taken() {
        let h = start("一");
        h.sign_in(&[".claude"]);
        assert!(h.write(" ").is_err());
        h.write("tea").unwrap();
        h.wait_writing(|w| w.stage.is_none());
        assert_eq!(h.view().lines[0].text, "一");
        h.app.dispatch(Action::UseDraft).unwrap();
        assert_eq!(h.view().lines[0].text, "quick .claude");
        assert!(h.writing().is_none());
        assert!(h.app.dispatch(Action::UseDraft).is_err());
    }

    #[test]
    fn several_claude_accounts_need_a_choice() {
        let h = start("一");
        h.sign_in(&[".claude", ".claude-me"]);
        assert!(h.write("tea").is_err());
        h.app.dispatch(Action::SetClaudeAccount { id: ".claude-me".into() }).unwrap();
        h.write("tea").unwrap();
        h.wait_writing(|w| w.stage.is_none());
        h.app.dispatch(Action::UseDraft).unwrap();
        assert_eq!(h.view().lines[0].text, "quick .claude-me");
    }

    #[test]
    fn cancel_keeps_a_finished_draft_and_deleting_ends_the_writing() {
        let h = start("一");
        h.sign_in(&[".claude"]);
        h.write("slow").unwrap();
        h.wait_writing(|w| w.stage == Some(Stage::Listening));
        assert!(h.write("tea").is_err() && h.app.dispatch(Action::UseDraft).is_err());
        h.app.dispatch(Action::CancelWriting).unwrap();
        h.wait_writing(|w| w.stage.is_none());
        assert!(h.writing().is_some_and(|w| w.usable && w.error.is_none()));

        h.write("slow").unwrap();
        h.wait_writing(|w| w.stage == Some(Stage::Listening));
        let id = h.view().id;
        h.app.dispatch(Action::DeleteConversation { id }).unwrap();
        let start = std::time::Instant::now();
        while lock(&h.app.0.state).writing_for.is_some() {
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(lock(&h.app.0.state).writings.is_empty());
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
