//! Reads text aloud with macOS's `say`, which works offline and needs no
//! permission. One reading at a time: a new one stops the last.

use std::{
    io::Write,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use regex::Regex;

use crate::LockExt;

const SAY: &str = "/usr/bin/say";
/// How often the waiting thread checks whether `say` is done.
const POLL: Duration = Duration::from_millis(50);
const REST_IN_PANE: &str = "Resten står i panen.";

/// The running `say`, with an id so a finished reading can tell whether it was
/// still the current one.
#[derive(Default)]
struct Current {
    child: Option<Child>,
    id: u64,
}

#[derive(Clone, Default)]
pub struct Speaker {
    current: Arc<Mutex<Current>>,
}

impl Speaker {
    /// Starts reading `text` with `voice` (empty for the best Norwegian voice),
    /// stopping any reading in progress. `on_done` runs on a background thread
    /// when this reading ends, whether it finished or was stopped.
    pub fn speak(&self, text: &str, voice: &str, on_done: impl FnOnce() + Send + 'static) {
        self.stop();
        let voice = if voice.is_empty() {
            best_voice(&installed_voices())
        } else {
            Some(voice.to_string())
        };
        let mut command = Command::new(SAY);
        if let Some(voice) = &voice {
            command.args(["-v", voice]);
        }
        // Read from stdin, so long text doesn't hit argument limits.
        let child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let mut child = match child {
            Ok(child) => child,
            Err(e) => {
                eprintln!("[speech] couldn't start say: {e}");
                return on_done();
            }
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }

        let id = {
            let mut current = self.current.lock_unpoisoned();
            current.id += 1;
            current.child = Some(child);
            current.id
        };
        let shared = Arc::clone(&self.current);
        let waiter = thread::Builder::new().name("speech".into()).spawn(move || {
            loop {
                {
                    let mut current = shared.lock_unpoisoned();
                    if current.id != id {
                        break;
                    }
                    match current.child.as_mut().map(Child::try_wait) {
                        Some(Ok(None)) => {}
                        _ => {
                            current.child = None;
                            break;
                        }
                    }
                }
                thread::sleep(POLL);
            }
            on_done();
        });
        if let Err(e) = waiter {
            eprintln!("[speech] {e}");
        }
    }

    /// Stops the reading in progress, if any.
    pub fn stop(&self) {
        let mut current = self.current.lock_unpoisoned();
        current.id += 1;
        if let Some(mut child) = current.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub fn is_speaking(&self) -> bool {
        self.current.lock_unpoisoned().child.is_some()
    }
}

/// The output of `say -v ?`: one voice per line.
fn installed_voices() -> String {
    Command::new(SAY)
        .args(["-v", "?"])
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default()
}

/// The Norwegian voices that are installed, by `say -v` name.
pub fn norwegian_voices() -> Vec<String> {
    norwegian(&installed_voices())
}

fn norwegian(listing: &str) -> Vec<String> {
    let line = Regex::new(r"^(.+?)\s+([a-z]{2,3}_[A-Z]{2})\s+#").expect("valid regex");
    listing
        .lines()
        .filter_map(|l| line.captures(l))
        .filter(|c| &c[2] == "nb_NO" || &c[2] == "no_NO")
        .map(|c| c[1].trim().to_string())
        .collect()
}

/// The best Norwegian voice in `say -v ?` output: premium, then enhanced, then any.
fn best_voice(listing: &str) -> Option<String> {
    let rank = |name: &str| {
        let name = name.to_lowercase();
        if name.contains("premium") {
            0
        } else if name.contains("enhanced") || name.contains("forbedret") {
            1
        } else {
            2
        }
    };
    norwegian(listing).into_iter().min_by_key(|name| rank(name))
}

/// Turns a Markdown answer into something worth hearing: code blocks, tables,
/// links and formatting go, and long answers are cut at a sentence, pointing
/// to the pane for the rest.
pub fn for_speech(text: &str, max_chars: usize) -> String {
    let link = Regex::new(r"\[([^\]]+)\]\([^)]+\)").expect("valid regex");
    let url = Regex::new(r"https?://\S+").expect("valid regex");
    let list_marker = Regex::new(r"^(?:[-*+]|\d+[.)])\s+").expect("valid regex");

    let mut sentences = Vec::new();
    let mut in_code = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("```") {
            if !in_code {
                sentences.push("(kode)".to_string());
            }
            in_code = !in_code;
            continue;
        }
        if in_code || line.is_empty() || line.starts_with('|') {
            continue;
        }
        let line = line.trim_start_matches('#').trim_start_matches('>').trim();
        let line = list_marker.replace(line, "");
        let line = link.replace_all(&line, "$1");
        let line = url.replace_all(&line, "(lenke)");
        let mut line = line.replace(['`', '*'], "").replace("__", "");
        if !line.ends_with(['.', '!', '?', ':', ';']) {
            line.push('.');
        }
        sentences.push(line);
    }
    let spoken = sentences.join(" ");
    shorten(&spoken, max_chars)
}

/// Cuts `text` at the last sentence that fits in `max_chars`, or at a word if
/// the first sentence is too long.
fn shorten(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let cut: String = text.chars().take(max_chars).collect();
    let end = cut
        .rfind(['.', '!', '?'])
        .map(|i| i + 1)
        .or_else(|| cut.rfind(' '))
        .unwrap_or(cut.len());
    format!("{} {REST_IN_PANE}", cut[..end].trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_best_norwegian_voice() {
        let listing = "\
Albert              en_US    # Hello! My name is Albert.
Nora                nb_NO    # Hei! Jeg heter Nora.
Nora (Forbedret)    nb_NO    # Hei! Jeg heter Nora.
Eddy (Engelsk (USA)) en_US    # Hello! My name is Eddy.";
        assert_eq!(best_voice(listing), Some("Nora (Forbedret)".to_string()));
        assert_eq!(
            best_voice(&listing.replace("(Forbedret)", "(Premium)")),
            Some("Nora (Premium)".to_string())
        );
        assert_eq!(best_voice("Albert  en_US    # Hello!"), None);
    }

    #[test]
    fn speaks_prose_and_skips_code_and_tables() {
        let answer = "\
## Ferdig
Jeg har fikset **testen** i `herdr.rs`.

```rust
fn main() {}
```

| fil | endring |
| --- | --- |
- Kjør [testene](https://example.com)
- Se https://github.com/x/y";
        assert_eq!(
            for_speech(answer, 500),
            "Ferdig. Jeg har fikset testen i herdr.rs. (kode) Kjør testene. Se (lenke)."
        );
    }

    #[test]
    fn long_answers_stop_at_a_sentence() {
        let text = "Første setning er her. Andre setning er litt lengre enn den første.";
        assert_eq!(
            for_speech(text, 40),
            format!("Første setning er her. {REST_IN_PANE}")
        );
        assert_eq!(
            for_speech("ett to tre fire fem seks", 12),
            format!("ett to tre {REST_IN_PANE}")
        );
    }
}
