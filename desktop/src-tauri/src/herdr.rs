//! Talks to herdr, the terminal workspace for coding agents, through its
//! local socket API: types dictated text into a pane, without ⌘V and leaving
//! the clipboard alone, submits prompts, presses keys and lists agents.
//!
//! The API takes one JSON request per line and answers with one JSON line.
#![allow(
    dead_code,
    reason = "kitchen mode starts using the agent functions in a later change"
)]

use std::{
    fs,
    io::{self, BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use serde::Serialize;
use serde_json::{Value, json};

/// herdr answers locally, so anything slower means it's stuck.
const TIMEOUT: Duration = Duration::from_secs(1);

/// How often the connection is checked for the status shown in the UI.
const STATUS_POLL: Duration = Duration::from_secs(3);

/// Whether herdr answers, for showing the connection in the UI.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub connected: bool,
    /// The agents herdr knows, when connected.
    pub agents: usize,
}

/// Asks herdr, through the socket in `home`, how many agents it has.
pub fn status(home: &Path) -> Status {
    let Some(socket) = find_socket(home) else {
        return Status::default();
    };
    match request(&socket, "agent.list", json!({})) {
        Ok(answer) => Status {
            connected: true,
            agents: answer["agents"].as_array().map_or(0, Vec::len),
        },
        Err(_) => Status::default(),
    }
}

/// Checks herdr's status on a background thread, and calls `on_change` with
/// the first status and every change after it.
pub fn watch_status(home: PathBuf, on_change: impl Fn(Status) + Send + 'static) -> io::Result<()> {
    thread::Builder::new()
        .name("herdr-status".into())
        .spawn(move || {
            let mut last = None;
            loop {
                let now = status(&home);
                if last != Some(now) {
                    on_change(now);
                    last = Some(now);
                }
                thread::sleep(STATUS_POLL);
            }
        })
        .map(drop)
}

/// The herdr socket to use, if one exists: the one the `local.bm-speak` herdr
/// plugin recorded at startup (which covers named sessions), or herdr's default.
pub fn find_socket(home: &Path) -> Option<PathBuf> {
    let recorded = fs::read(home.join(".local/state/bm-speak/herdr.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|value| value.get("socket")?.as_str().map(PathBuf::from));
    let default = home.join(".config/herdr/herdr.sock");
    recorded
        .into_iter()
        .chain([default])
        .find(|path| path.exists())
}

/// An agent herdr knows, with the names it can be asked for by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agent {
    pub pane_id: String,
    /// The agent's own name, its workspace's label and number, and its folder,
    /// lowercased.
    pub names: Vec<String>,
}

/// Types `text` into herdr's focused pane, without pressing Enter. Returns the pane id.
pub fn send(socket: &Path, text: &str) -> Result<String, String> {
    let pane_id = focused_pane(socket)?;
    type_text(socket, &pane_id, text)?;
    Ok(pane_id)
}

pub fn focused_pane(socket: &Path) -> Result<String, String> {
    let current = request(socket, "pane.current", json!({}))?;
    current
        .pointer("/pane/pane_id")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| "herdr didn't say which pane is focused".to_string())
}

fn type_text(socket: &Path, pane_id: &str, text: &str) -> Result<(), String> {
    let text = single_line(text);
    request(
        socket,
        "pane.send_text",
        json!({ "pane_id": pane_id, "text": text }),
    )
    .map(drop)
}

/// Submits `text` as a prompt to the agent in `pane_id`, as if typed and sent
/// with Enter. Panes herdr doesn't see as an agent get the text and Enter.
pub fn submit(socket: &Path, pane_id: &str, text: &str) -> Result<(), String> {
    let prompt = request(
        socket,
        "agent.prompt",
        json!({ "target": pane_id, "text": single_line(text) }),
    );
    if prompt.is_ok() {
        return Ok(());
    }
    type_text(socket, pane_id, text)?;
    press(socket, pane_id, &["enter"])
}

/// Presses `keys` in `pane_id`, using herdr's key names such as "esc" and "enter".
pub fn press(socket: &Path, pane_id: &str, keys: &[&str]) -> Result<(), String> {
    request(
        socket,
        "pane.send_keys",
        json!({ "pane_id": pane_id, "keys": keys }),
    )
    .map(drop)
}

pub fn agents(socket: &Path) -> Result<Vec<Agent>, String> {
    let workspaces = request(socket, "workspace.list", json!({}))?;
    let agents = request(socket, "agent.list", json!({}))?;
    Ok(parse_agents(&agents, &workspaces))
}

fn parse_agents(agents: &Value, workspaces: &Value) -> Vec<Agent> {
    let empty = Vec::new();
    let workspaces = workspaces["workspaces"].as_array().unwrap_or(&empty);
    let workspace = |id: &str| workspaces.iter().find(|w| w["workspace_id"] == id);
    agents["agents"]
        .as_array()
        .unwrap_or(&empty)
        .iter()
        .filter_map(|agent| {
            let pane_id = agent["pane_id"].as_str()?.to_string();
            let mut names = Vec::new();
            if let Some(name) = agent["name"].as_str() {
                names.push(name.to_string());
            }
            if let Some(ws) = agent["workspace_id"].as_str().and_then(workspace) {
                if let Some(label) = ws["label"].as_str() {
                    names.push(label.to_string());
                }
                if let Some(number) = ws["number"].as_u64() {
                    names.push(number.to_string());
                }
            }
            if let Some(folder) = agent["cwd"].as_str().and_then(|cwd| cwd.rsplit('/').next()) {
                names.push(folder.to_string());
            }
            let names = names
                .iter()
                .map(|n| normalize(n))
                .filter(|n| !n.is_empty())
                .collect();
            Some(Agent { pane_id, names })
        })
        .collect()
}

/// The agent `spoken` most likely means: an exact name first, then a name
/// that contains it.
pub fn find_agent<'a>(agents: &'a [Agent], spoken: &str) -> Option<&'a Agent> {
    let spoken = normalize(spoken);
    if spoken.is_empty() {
        return None;
    }
    agents
        .iter()
        .find(|a| a.names.contains(&spoken))
        .or_else(|| {
            agents
                .iter()
                .find(|a| a.names.iter().any(|n| n.contains(&spoken)))
        })
}

/// Lowercase words without punctuation, as Whisper's spelling of a name varies.
fn normalize(text: &str) -> String {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Sends one request on a fresh connection and returns its `result`.
fn request(socket: &Path, method: &str, params: Value) -> Result<Value, String> {
    let stream = UnixStream::connect(socket).map_err(|e| format!("Couldn't reach herdr: {e}"))?;
    stream
        .set_read_timeout(Some(TIMEOUT))
        .and_then(|()| stream.set_write_timeout(Some(TIMEOUT)))
        .map_err(|e| format!("Couldn't set a timeout: {e}"))?;

    let mut line =
        json!({ "id": format!("bm-speak:{method}"), "method": method, "params": params })
            .to_string();
    line.push('\n');
    (&stream)
        .write_all(line.as_bytes())
        .map_err(|e| format!("Couldn't send {method} to herdr: {e}"))?;

    let mut answer = String::new();
    BufReader::new(&stream)
        .read_line(&mut answer)
        .map_err(|e| format!("No answer from herdr to {method}: {e}"))?;
    parse_response(&answer).map_err(|e| format!("{method}: {e}"))
}

fn parse_response(line: &str) -> Result<Value, String> {
    let mut value: Value =
        serde_json::from_str(line).map_err(|e| format!("unreadable answer from herdr: {e}"))?;
    if let Some(error) = value.get("error") {
        let message = error.get("message").and_then(Value::as_str);
        return Err(message.unwrap_or("herdr returned an error").to_string());
    }
    value
        .get_mut("result")
        .map(Value::take)
        .ok_or_else(|| "herdr's answer has no result".to_string())
}

/// Joins lines with spaces, since a newline would submit the prompt.
fn single_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use std::{os::unix::net::UnixListener, thread};

    use super::*;

    /// A herdr stand-in that answers each request with the next of `answers`
    /// and returns the requests it got.
    fn fake_herdr(answers: &[&str]) -> (PathBuf, thread::JoinHandle<Vec<Value>>) {
        // Socket paths are limited to about 100 bytes, too few for macOS's temp dir.
        let id = uuid::Uuid::new_v4().simple().to_string();
        let socket = PathBuf::from(format!("/tmp/bm-speak-{}.sock", &id[..8]));
        let listener = UnixListener::bind(&socket).unwrap();
        let answers: Vec<String> = answers.iter().map(|a| format!("{a}\n")).collect();
        let server = thread::spawn(move || {
            let mut requests = Vec::new();
            for answer in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                requests.push(serde_json::from_str(&line).unwrap());
                stream.write_all(answer.as_bytes()).unwrap();
            }
            requests
        });
        (socket, server)
    }

    #[test]
    fn sends_text_to_the_focused_pane() {
        let (socket, server) = fake_herdr(&[
            r#"{"id":"a","result":{"type":"pane_current","pane":{"pane_id":"w1:p2"}}}"#,
            r#"{"id":"b","result":{"type":"ok"}}"#,
        ]);
        let sent = send(&socket, "fix the test\nand push");
        let requests = server.join().unwrap();
        let _ = fs::remove_file(&socket);

        assert_eq!(sent, Ok("w1:p2".to_string()));
        assert_eq!(requests[0]["method"], "pane.current");
        assert_eq!(requests[1]["method"], "pane.send_text");
        assert_eq!(
            requests[1]["params"],
            json!({ "pane_id": "w1:p2", "text": "fix the test and push" })
        );
    }

    #[test]
    fn reports_herdr_errors() {
        let (socket, server) =
            fake_herdr(&[r#"{"id":"a","error":{"code":"no_focus","message":"no focused pane"}}"#]);
        let sent = send(&socket, "hello");
        server.join().unwrap();
        let _ = fs::remove_file(&socket);

        assert_eq!(sent, Err("pane.current: no focused pane".to_string()));
    }

    #[test]
    fn reports_whether_herdr_answers_and_its_agents() {
        let home = std::env::temp_dir().join(format!("bm-speak-test-{}", uuid::Uuid::new_v4()));
        assert_eq!(status(&home), Status::default(), "no socket");

        let (socket, server) = fake_herdr(&[
            r#"{"id":"a","result":{"agents":[{"pane_id":"w1:p1"},{"pane_id":"w2:p1"}]}}"#,
        ]);
        let record = home.join(".local/state/bm-speak/herdr.json");
        fs::create_dir_all(record.parent().unwrap()).unwrap();
        fs::write(&record, json!({ "socket": socket }).to_string()).unwrap();
        assert_eq!(
            status(&home),
            Status {
                connected: true,
                agents: 2
            }
        );
        assert_eq!(server.join().unwrap()[0]["method"], "agent.list");

        let _ = fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket).unwrap();
        drop(listener);
        assert_eq!(status(&home), Status::default(), "herdr has stopped");

        let _ = fs::remove_file(&socket);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn fails_without_a_running_herdr() {
        let sent = send(Path::new("/tmp/bm-speak-missing.sock"), "hello");
        assert!(sent.unwrap_err().starts_with("Couldn't reach herdr"));
    }

    #[test]
    fn prefers_the_recorded_socket_and_falls_back_to_the_default() {
        let home = std::env::temp_dir().join(format!("bm-speak-test-{}", uuid::Uuid::new_v4()));
        let default = home.join(".config/herdr/herdr.sock");
        let named = home.join(".config/herdr/sessions/work/herdr.sock");
        let record = home.join(".local/state/bm-speak/herdr.json");
        fs::create_dir_all(named.parent().unwrap()).unwrap();
        fs::create_dir_all(record.parent().unwrap()).unwrap();

        assert_eq!(find_socket(&home), None);

        fs::write(&default, "").unwrap();
        assert_eq!(find_socket(&home), Some(default.clone()));

        fs::write(&record, json!({ "socket": named }).to_string()).unwrap();
        assert_eq!(
            find_socket(&home),
            Some(default.clone()),
            "recorded socket is gone"
        );

        fs::write(&named, "").unwrap();
        assert_eq!(find_socket(&home), Some(named));

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn joins_lines_so_nothing_is_submitted() {
        assert_eq!(single_line("one\r\n\n  two  \nthree"), "one two three");
        assert_eq!(single_line("just this"), "just this");
    }

    #[test]
    fn submits_as_a_prompt_or_types_and_presses_enter() {
        let (socket, server) = fake_herdr(&[r#"{"id":"a","result":{"type":"ok"}}"#]);
        assert_eq!(submit(&socket, "w1:p1", "kjør testene"), Ok(()));
        let requests = server.join().unwrap();
        let _ = fs::remove_file(&socket);
        assert_eq!(requests[0]["method"], "agent.prompt");
        assert_eq!(
            requests[0]["params"],
            json!({ "target": "w1:p1", "text": "kjør testene" })
        );

        let (socket, server) = fake_herdr(&[
            r#"{"id":"a","error":{"code":"not_an_agent","message":"no agent in pane"}}"#,
            r#"{"id":"b","result":{"type":"ok"}}"#,
            r#"{"id":"c","result":{"type":"ok"}}"#,
        ]);
        assert_eq!(submit(&socket, "w1:p1", "kjør testene"), Ok(()));
        let requests = server.join().unwrap();
        let _ = fs::remove_file(&socket);
        assert_eq!(requests[1]["method"], "pane.send_text");
        assert_eq!(requests[2]["method"], "pane.send_keys");
        assert_eq!(requests[2]["params"]["keys"], json!(["enter"]));
    }

    #[test]
    fn finds_agents_by_name_workspace_or_folder() {
        let agents = parse_agents(
            &json!({ "agents": [
                { "pane_id": "w1:p1", "workspace_id": "w1", "cwd": "/Users/me/code/speaktype" },
                { "pane_id": "w2:p1", "workspace_id": "w2", "name": "Reviewer" },
            ]}),
            &json!({ "workspaces": [
                { "workspace_id": "w1", "label": "BM Speak", "number": 1 },
                { "workspace_id": "w2", "label": "review #123 Ny meny", "number": 2 },
            ]}),
        );
        let pane = |spoken| find_agent(&agents, spoken).map(|a| a.pane_id.as_str());
        assert_eq!(pane("speaktype"), Some("w1:p1"));
        assert_eq!(pane("BM Speak."), Some("w1:p1"));
        assert_eq!(pane("reviewer"), Some("w2:p1"));
        assert_eq!(pane("ny meny"), Some("w2:p1"));
        assert_eq!(pane("2"), Some("w2:p1"));
        assert_eq!(pane("kjøkken"), None);
    }
}
