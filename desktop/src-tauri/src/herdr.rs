//! Sends dictated text to the focused pane in herdr, the terminal workspace
//! for coding agents, through its local socket API. Unlike pasting, this needs
//! no Accessibility permission and leaves the clipboard alone.
//!
//! The API takes one JSON request per line and answers with one JSON line.

use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    time::Duration,
};

use serde_json::{Value, json};

/// herdr answers locally, so anything slower means it's stuck.
const TIMEOUT: Duration = Duration::from_secs(1);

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

/// Types `text` into herdr's focused pane, without pressing Enter. Returns the pane id.
pub fn send(socket: &Path, text: &str) -> Result<String, String> {
    let current = request(socket, "pane.current", json!({}))?;
    let pane_id = current
        .pointer("/pane/pane_id")
        .and_then(Value::as_str)
        .ok_or("herdr didn't say which pane is focused")?
        .to_string();
    let text = single_line(text);
    request(
        socket,
        "pane.send_text",
        json!({ "pane_id": pane_id, "text": text }),
    )?;
    Ok(pane_id)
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
}
