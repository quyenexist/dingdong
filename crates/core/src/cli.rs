//! Asks an AI through its command-line program, using the login the user already has there.
//! Each question runs alone: empty folder, no tools, none of the user's own instructions.
use crate::{Error, Result, user};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};
use ts_rs::TS;

const ANSWER_LIMIT: Duration = Duration::from_secs(240);
const STATUS_LIMIT: Duration = Duration::from_secs(20);
/// Failed connections in a row before giving up. The programs themselves keep trying for minutes.
const MAX_OFFLINE: usize = 4;
/// An app opened from Finder does not get the PATH of the shell.
const FOLDERS: [&str; 4] = ["~/.local/bin", "/opt/homebrew/bin", "/usr/local/bin", "~/.npm-global/bin"];
/// Everything else stays out, above all API keys: they would be billed instead of the login.
const KEPT_ENV: [&str; 12] = [
    "HOME",
    "USER",
    "LOGNAME",
    "LANG",
    "TMPDIR",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "NO_PROXY",
    "https_proxy",
    "http_proxy",
    "no_proxy",
    "NODE_EXTRA_CA_CERTS",
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Provider {
    #[default]
    Claude,
    Codex,
    Agy,
}

impl Provider {
    pub const ALL: [Self; 3] = [Self::Claude, Self::Codex, Self::Agy];

    fn program(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Agy => "agy",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "ChatGPT",
            Self::Agy => "Gemini",
        }
    }

    fn install_command(self) -> &'static str {
        match self {
            Self::Claude => "curl -fsSL https://claude.ai/install.sh | bash",
            Self::Codex => "npm install -g @openai/codex",
            Self::Agy => "curl -fsSL https://antigravity.google/cli/install.sh | bash",
        }
    }

    fn login_command(self) -> &'static str {
        match self {
            Self::Claude => "claude auth login",
            Self::Codex => "codex login",
            Self::Agy => "agy login",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum CliStatus {
    Checking,
    /// Not installed. `command` installs it.
    Missing {
        command: String,
    },
    /// Installed without a login. `command` starts one.
    SignedOut {
        command: String,
    },
    Ready,
}

/// A login of the Claude program. People keep separate ones, such as work and personal.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Account {
    /// Name of its folder in the home folder.
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct ProviderView {
    pub provider: Provider,
    pub name: &'static str,
    pub status: CliStatus,
    pub accounts: Vec<Account>,
}

impl ProviderView {
    pub fn checking(provider: Provider) -> Self {
        Self { provider, name: provider.name(), status: CliStatus::Checking, accounts: vec![] }
    }

    /// Look for the program and ask it whether it is signed in.
    pub fn check(provider: Provider) -> Self {
        let mut view = Self::checking(provider);
        let Some(program) = find(provider.program()) else {
            view.status = CliStatus::Missing { command: provider.install_command().into() };
            return view;
        };
        let signed_in = match provider {
            Provider::Claude => {
                view.accounts = claude_accounts(&program);
                !view.accounts.is_empty()
            }
            Provider::Codex => succeeds(command(&program).args(["login", "status"])),
            Provider::Agy => succeeds(command(&program).args(["login", "--status"])),
        };
        view.status = match signed_in {
            true => CliStatus::Ready,
            false => CliStatus::SignedOut { command: provider.login_command().into() },
        };
        view
    }
}

/// One question with the shape its answer must have.
pub struct Question {
    pub role: &'static str,
    pub text: String,
    pub schema: Value,
}

/// Answers a question with JSON. Replaced by a fake in tests.
pub trait Ask: Send {
    /// `heard` gets the whole answer so far each time more of it arrives.
    fn ask(&self, question: &Question, cancel: &AtomicBool, heard: &mut dyn FnMut(&str)) -> Result<String>;
}

pub struct Cli {
    provider: Provider,
    program: PathBuf,
    account: Option<String>,
}

impl Cli {
    pub fn open(provider: Provider, account: Option<String>) -> Result<Self> {
        match find(provider.program()) {
            Some(program) => Ok(Self { provider, program, account }),
            None => user(
                format!("{} is not installed. See Settings.", provider.name()),
                format!("Chưa cài {}. Xem trong Cài đặt.", provider.name()),
            ),
        }
    }

    /// `home` is an empty folder that is gone after the question.
    fn command(&self, question: &Question, home: &Path) -> Result<Command> {
        let mut command = command(&self.program);
        let work = home.join("work");
        std::fs::create_dir(&work)?;
        command.current_dir(&work);
        let schema = question.schema.to_string();
        match self.provider {
            Provider::Claude => {
                if let Some(account) = &self.account {
                    use_account(&mut command, account);
                }
                command.args(["-p", "--safe-mode", "--strict-mcp-config", "--no-session-persistence"]);
                command.args(["--disable-slash-commands", "--tools", "", "--setting-sources", ""]);
                command.args(["--output-format", "stream-json", "--verbose", "--include-partial-messages"]);
                command.args(["--model", "sonnet", "--system-prompt", question.role, "--json-schema", &schema]);
            }
            Provider::Codex => {
                // Codex reads the user's AGENTS.md from its home whatever the flags say, so it gets another home.
                // The login is a link: when Codex renews it, the real file is updated.
                let codex_home = home.join("codex");
                std::fs::create_dir(&codex_home)?;
                std::os::unix::fs::symlink(home_dir().join(".codex/auth.json"), codex_home.join("auth.json"))?;
                let schema_file = home.join("schema.json");
                std::fs::write(&schema_file, schema)?;
                command.env("CODEX_HOME", codex_home);
                command.args(["exec", "--json", "--ephemeral", "--ignore-user-config", "--ignore-rules"]);
                command.args(["--skip-git-repo-check", "--sandbox", "read-only", "--web-search", "disabled"]);
                command.arg("--no-subagents");
                let off = ["shell_tool", "unified_exec", "plugins", "apps", "image_generation", "browser_use"];
                for feature in off.iter().chain(&["computer_use"]) {
                    command.args(["--disable", feature]);
                }
                command.args(["-c", "skills.include_instructions=false", "-c", "approval_policy=\"never\""]);
                command.arg("--output-schema").arg(schema_file).arg("-");
            }
            Provider::Agy => {
                // Has no switch for its tools. In this mode it refuses commands nobody is there to approve.
                command.args(["--mode", "default", "--sandbox", "--output-format", "stream-json"]);
                command.args(["--json-schema", &schema, "-p", &self.prompt(question)]);
            }
        }
        Ok(command)
    }

    fn prompt(&self, question: &Question) -> String {
        match self.provider {
            Provider::Claude => question.text.clone(),
            _ => format!("{}\n\n{}", question.role, question.text),
        }
    }

    fn failure<T>(&self, message: &str) -> Result<T> {
        let (name, lower) = (self.provider.name(), message.to_lowercase());
        if ["not logged in", "/login", "authentication"].iter().any(|s| lower.contains(s)) {
            let login = self.provider.login_command();
            return user(
                format!("{name} is not signed in. Run `{login}` in Terminal, then try again."),
                format!("{name} chưa đăng nhập. Chạy `{login}` trong Terminal rồi thử lại."),
            );
        }
        let message: String = message.trim().chars().take(300).collect();
        user(format!("{name} could not answer: {message}"), format!("{name} không trả lời được: {message}"))
    }

    fn offline<T>(&self) -> Result<T> {
        let name = self.provider.name();
        user(
            format!("Could not reach {name}. Check the network and try again."),
            format!("Không kết nối được tới {name}. Hãy kiểm tra mạng rồi thử lại."),
        )
    }

    fn listen(
        &self,
        lines: &std::sync::mpsc::Receiver<String>,
        cancel: &AtomicBool,
        heard: &mut dyn FnMut(&str),
    ) -> Result<Option<String>> {
        let deadline = Instant::now() + ANSWER_LIMIT;
        let (mut so_far, mut message, mut offline) = (String::new(), None, 0);
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            if Instant::now() > deadline {
                let name = self.provider.name();
                return user(
                    format!("{name} took too long. Try again or ask for a shorter script."),
                    format!("{name} trả lời quá lâu. Hãy thử lại hoặc chọn kịch bản ngắn hơn."),
                );
            }
            let line = match lines.recv_timeout(Duration::from_millis(100)) {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Ok(None),
            };
            let Ok(event) = serde_json::from_str::<Value>(&line) else { continue };
            match read(self.provider, &event) {
                Heard::Start => so_far.clear(),
                Heard::More(text) => {
                    offline = 0;
                    so_far += &text;
                    heard(&so_far);
                }
                Heard::Message(text) => message = Some(text),
                Heard::Done(text) => return Ok(text.or(message)),
                Heard::Failed(reason) => return self.failure(&reason),
                Heard::Offline => {
                    offline += 1;
                    if offline >= MAX_OFFLINE {
                        return self.offline();
                    }
                }
                Heard::Nothing => {}
            }
        }
    }
}

impl Ask for Cli {
    fn ask(&self, question: &Question, cancel: &AtomicBool, heard: &mut dyn FnMut(&str)) -> Result<String> {
        let home = tempfile::tempdir()?;
        let mut command = self.command(question, home.path())?;
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut running = Running::start(&mut command)?;
        let (Some(mut input), Some(output), Some(mut errors)) =
            (running.0.stdin.take(), running.0.stdout.take(), running.0.stderr.take())
        else {
            return self.failure("no pipes");
        };
        let prompt = if self.provider == Provider::Agy { String::new() } else { self.prompt(question) };
        // A program that stops early closes its input; what it printed says why.
        std::thread::spawn(move || drop(input.write_all(prompt.as_bytes())));
        let complaints = std::thread::spawn(move || {
            let mut bytes = vec![];
            let _ = errors.read_to_end(&mut bytes);
            String::from_utf8_lossy(&bytes).into_owned()
        });
        let (sender, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(|l| l.ok()) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        let answer = self.listen(&lines, cancel, heard);
        drop(running);
        match answer? {
            Some(answer) => Ok(answer),
            None => {
                let complaints = complaints.join().unwrap_or_default();
                let last = complaints.lines().rev().find(|l| !l.trim().is_empty());
                self.failure(last.unwrap_or("it stopped without an answer"))
            }
        }
    }
}

/// A program in its own process group, so that everything it started ends with it.
struct Running(Child);

impl Running {
    fn start(command: &mut Command) -> Result<Self> {
        Ok(Self(command.process_group(0).spawn()?))
    }

    fn signal(&self, signal: i32) {
        // SAFETY: plain system call. The group belongs to the child, which was started as its leader.
        unsafe { libc::kill(-(self.0.id() as i32), signal) };
    }

    fn ends_within(&mut self, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        loop {
            if !matches!(self.0.try_wait(), Ok(None)) {
                return true;
            }
            if Instant::now() > deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Running {
    /// Ask first: the program may be saving a renewed login.
    fn drop(&mut self) {
        self.signal(libc::SIGTERM);
        self.ends_within(Duration::from_secs(2));
        self.signal(libc::SIGKILL);
        let _ = self.0.wait();
    }
}

enum Heard {
    /// A new answer begins; an unfinished one no longer counts.
    Start,
    More(String),
    /// A complete answer, valid once the program says it is done.
    Message(String),
    Done(Option<String>),
    Failed(String),
    Offline,
    Nothing,
}

fn read(provider: Provider, event: &Value) -> Heard {
    let text = |v: &Value| v.as_str().map(String::from);
    let structured = |v: &Value| v.get("structured_output").filter(|o| !o.is_null()).map(Value::to_string);
    match (provider, event["type"].as_str().or(event["event"].as_str()).unwrap_or_default()) {
        (Provider::Claude, "stream_event") => match event["event"]["type"].as_str() {
            Some("content_block_start") => Heard::Start,
            _ => text(&event["event"]["delta"]["partial_json"]).map_or(Heard::Nothing, Heard::More),
        },
        // Without a status the request never got through; with one the service answered and a retry may work.
        (Provider::Claude, "system") if event["subtype"] == "api_retry" && event["error_status"].is_null() => {
            Heard::Offline
        }
        (Provider::Claude, "result") => match structured(event) {
            Some(answer) if event["is_error"] != true => Heard::Done(Some(answer)),
            _ => Heard::Failed(text(&event["result"]).unwrap_or_else(|| "no usable answer".into())),
        },
        (Provider::Codex, "item.completed") if event["item"]["type"] == "agent_message" => {
            text(&event["item"]["text"]).map_or(Heard::Nothing, Heard::Message)
        }
        (Provider::Codex, "turn.completed") => Heard::Done(None),
        (Provider::Codex, "turn.failed") => {
            Heard::Failed(text(&event["error"]["message"]).unwrap_or_else(|| "the request failed".into()))
        }
        (Provider::Codex, "error") if event["message"].as_str().is_some_and(|m| m.starts_with("Reconnecting")) => {
            Heard::Offline
        }
        (Provider::Agy, "step_update") if event["step_update"]["step_type"] == "agent_response" => {
            text(&event["step_update"]["text_delta"]).map_or(Heard::Nothing, Heard::More)
        }
        (Provider::Agy, "result") => {
            let result = &event["result"];
            match result["status"].as_str() {
                Some("SUCCESS") => Heard::Done(structured(result).or_else(|| text(&result["response"]))),
                status => Heard::Failed(text(&result["error"]).unwrap_or_else(|| status.unwrap_or("failed").into())),
            }
        }
        _ => Heard::Nothing,
    }
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

fn folders() -> Vec<PathBuf> {
    let known = FOLDERS.iter().map(|f| match f.strip_prefix("~/") {
        Some(rest) => home_dir().join(rest),
        None => PathBuf::from(f),
    });
    let path = std::env::var_os("PATH").unwrap_or_default();
    known.chain(std::env::split_paths(&path)).collect()
}

fn find(program: &str) -> Option<PathBuf> {
    let runs = |p: &PathBuf| p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    folders().into_iter().map(|f| f.join(program)).find(runs)
}

fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    command.env_clear();
    for name in KEPT_ENV {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    // Programs installed with npm need to find node.
    command.env("PATH", std::env::join_paths(folders()).unwrap_or_else(|_| OsString::from("/usr/bin:/bin")));
    command
}

const MAIN_ACCOUNT: &str = ".claude";

/// Naming the usual folder would make Claude look for a separate login, so that one is left unnamed.
fn use_account(command: &mut Command, account: &str) {
    if account != MAIN_ACCOUNT {
        command.env("CLAUDE_CONFIG_DIR", home_dir().join(account));
    }
}

/// Signed-in accounts among `~/.claude` and folders such as `~/.claude-work`.
fn claude_accounts(program: &Path) -> Vec<Account> {
    let others = std::fs::read_dir(home_dir()).into_iter().flatten().flatten().filter_map(|entry| {
        let name = entry.file_name().into_string().ok()?;
        (name.starts_with(".claude-") && entry.path().join(".claude.json").exists()).then_some(name)
    });
    let mut ids: Vec<String> = std::iter::once(MAIN_ACCOUNT.to_string()).chain(others).collect();
    ids.sort();
    std::thread::scope(|scope| {
        let checks: Vec<_> = ids
            .into_iter()
            .map(|id| {
                scope.spawn(move || {
                    let mut command = command(program);
                    use_account(&mut command, &id);
                    let status: Value = serde_json::from_str(&output(command.args(["auth", "status"]))?).ok()?;
                    (status["loggedIn"] == true).then(|| Account { label: account_label(&status, &id), id })
                })
            })
            .collect();
        checks.into_iter().filter_map(|check| check.join().ok().flatten()).collect()
    })
}

fn account_label(status: &Value, id: &str) -> String {
    let known = ["email", "subscriptionType"].iter().filter_map(|k| status[k].as_str());
    known.chain([id]).collect::<Vec<_>>().join(" · ")
}

fn succeeds(command: &mut Command) -> bool {
    output(command).is_some()
}

/// What a short command printed, or nothing when it failed or hung.
fn output(command: &mut Command) -> Option<String> {
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut running = Running::start(command).ok()?;
    if !running.ends_within(STATUS_LIMIT) || !running.0.try_wait().ok()??.success() {
        return None;
    }
    let mut text = String::new();
    running.0.stdout.take()?.read_to_string(&mut text).ok()?;
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A stand-in program: a shell script that plays the part of a provider.
    fn script(provider: Provider, body: &str) -> (Cli, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("fake");
        std::fs::write(&program, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        (Cli { provider, program, account: None }, dir)
    }

    fn ask(cli: &Cli, cancel: &AtomicBool) -> (Result<String>, Vec<String>) {
        let mut parts = vec![];
        let question = Question { role: "role", text: "question".into(), schema: json!({"type": "object"}) };
        let answer = cli.ask(&question, cancel, &mut |t| parts.push(t.into()));
        (answer, parts)
    }

    fn go(provider: Provider, body: &str) -> (Result<String>, Vec<String>) {
        let (cli, _dir) = script(provider, body);
        ask(&cli, &AtomicBool::new(false))
    }

    #[test]
    fn claude_answers_piece_by_piece() {
        let (answer, parts) = go(
            Provider::Claude,
            r#"[ "$(cat)" = question ] || exit 1
echo '{"type":"stream_event","event":{"type":"content_block_start"}}'
echo '{"type":"stream_event","event":{"type":"content_block_delta","delta":{"partial_json":"{\"a\""}}}'
echo '{"type":"stream_event","event":{"type":"content_block_delta","delta":{"partial_json":":1}"}}}'
echo '{"type":"result","is_error":false,"result":"x","structured_output":{"a":1}}'"#,
        );
        assert_eq!(answer.unwrap(), r#"{"a":1}"#);
        assert_eq!(parts, [r#"{"a""#, r#"{"a":1}"#]);
    }

    #[test]
    fn codex_and_gemini_answer() {
        let (answer, _) = go(
            Provider::Codex,
            r#"[ -L "$CODEX_HOME/auth.json" ] || exit 1
echo '{"type":"item.completed","item":{"type":"agent_message","text":"{}"}}'
echo '{"type":"turn.completed"}'"#,
        );
        assert_eq!(answer.unwrap(), "{}");
        let (answer, parts) = go(
            Provider::Agy,
            r#"echo '{"event":"step_update","step_update":{"step_type":"agent_response","text_delta":"{"}}'
echo '{"event":"result","result":{"status":"SUCCESS","response":"{}"}}'"#,
        );
        assert_eq!((answer.unwrap().as_str(), parts), ("{}", vec!["{".to_string()]));
    }

    #[test]
    fn problems_are_told_apart() {
        let signed_out = r#"echo '{"type":"result","is_error":true,"result":"Not logged in · Please run /login"}'"#;
        let text = |body: &str, provider| go(provider, body).0.unwrap_err().to_string();
        assert!(text(signed_out, Provider::Claude).contains("claude auth login"));
        let codex = "echo 'Error: Not logged in. Run `codex login`.' >&2; exit 1";
        assert!(text(codex, Provider::Codex).contains("Run `codex login` in Terminal"));
        let retry = r#"while true; do echo '{"type":"system","subtype":"api_retry","error_status":null}'; done"#;
        assert!(text(retry, Provider::Claude).contains("network"));
        let limit = r#"echo '{"type":"turn.failed","error":{"message":"usage limit reached"}}'"#;
        assert_eq!(text(limit, Provider::Codex), "ChatGPT could not answer: usage limit reached");
    }

    #[test]
    fn cancel_ends_the_program_and_its_children() {
        let (cli, dir) = script(Provider::Claude, r#"sleep 60 & echo $! > "$(dirname "$0")/child"; wait"#);
        let cancel = AtomicBool::new(false);
        let start = Instant::now();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                while !dir.path().join("child").exists() && start.elapsed() < Duration::from_secs(10) {
                    std::thread::sleep(Duration::from_millis(10));
                }
                std::thread::sleep(Duration::from_millis(50));
                cancel.store(true, Ordering::Relaxed);
            });
            assert!(matches!(ask(&cli, &cancel).0, Err(Error::Cancelled)));
        });
        let child: i32 = std::fs::read_to_string(dir.path().join("child")).unwrap().trim().parse().unwrap();
        std::thread::sleep(Duration::from_millis(50));
        // SAFETY: signal 0 only asks whether the process exists.
        assert_ne!(unsafe { libc::kill(child, 0) }, 0);
        assert!(start.elapsed() < Duration::from_secs(20));
    }
}
