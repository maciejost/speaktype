//! Replies from Claude Code, which the `bm-speak.sh` hook in setup drops as
//! files in `~/.local/state/bm-speak/inbox/`:
//! `{"pane_id": "w1:p2", "event": "stop" | "permission", "text": "…"}`.
//!
//! The hook only writes while the kitchen marker file exists, so agents stay
//! quiet outside kitchen mode.

use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use serde::Deserialize;

/// How often the inbox is checked. Replies are read aloud, so this is plenty.
const POLL: Duration = Duration::from_millis(300);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReplyKind {
    /// Claude finished its turn.
    Stop,
    /// Claude is waiting for a permission decision.
    Permission,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Reply {
    /// Empty when Claude doesn't run in herdr.
    #[serde(default)]
    pub pane_id: String,
    #[serde(rename = "event")]
    pub kind: ReplyKind,
    #[serde(default)]
    pub text: String,
}

pub fn state_dir(home: &Path) -> PathBuf {
    home.join(".local/state/bm-speak")
}

fn inbox(home: &Path) -> PathBuf {
    state_dir(home).join("inbox")
}

/// Tells the hook whether to pass replies on.
pub fn set_kitchen(home: &Path, on: bool) -> io::Result<()> {
    let marker = state_dir(home).join("kitchen");
    if on {
        fs::create_dir_all(inbox(home))?;
        fs::write(marker, "")
    } else {
        match fs::remove_file(marker) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// Watches the inbox on a background thread and hands each reply to
/// `on_reply`, oldest first. Replies left from an earlier run are dropped.
pub fn watch(home: &Path, on_reply: impl Fn(Reply) + Send + 'static) -> io::Result<()> {
    let dir = inbox(home);
    let _ = take_replies(&dir);
    thread::Builder::new().name("inbox".into()).spawn(move || {
        loop {
            for reply in take_replies(&dir) {
                on_reply(reply);
            }
            thread::sleep(POLL);
        }
    })?;
    Ok(())
}

/// Reads and deletes every reply in `dir`, in file-name order. The hook names
/// files by time, so that's the order they were written.
fn take_replies(dir: &Path) -> Vec<Reply> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .filter_map(|path| {
            let bytes = fs::read(&path).ok();
            let _ = fs::remove_file(&path);
            serde_json::from_slice(&bytes?)
                .map_err(|e| eprintln!("[inbox] skipping {}: {e}", path.display()))
                .ok()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_replies_in_order_and_skips_the_rest() {
        let dir = std::env::temp_dir().join(format!("bm-speak-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("2.json"),
            r#"{"pane_id":"w1:p1","event":"permission","text":"Claude needs your permission to use Bash"}"#,
        )
        .unwrap();
        fs::write(
            dir.join("1.json"),
            r#"{"pane_id":"w1:p1","event":"stop","text":"Ferdig."}"#,
        )
        .unwrap();
        fs::write(dir.join("3.json"), "not json").unwrap();
        fs::write(dir.join("4.json.tmp"), "{}").unwrap();

        let replies = take_replies(&dir);
        assert_eq!(
            replies,
            [
                Reply {
                    pane_id: "w1:p1".into(),
                    kind: ReplyKind::Stop,
                    text: "Ferdig.".into(),
                },
                Reply {
                    pane_id: "w1:p1".into(),
                    kind: ReplyKind::Permission,
                    text: "Claude needs your permission to use Bash".into(),
                },
            ]
        );
        assert!(take_replies(&dir).is_empty(), "replies are taken once");
        assert!(
            dir.join("4.json.tmp").exists(),
            "files still being written are left"
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
