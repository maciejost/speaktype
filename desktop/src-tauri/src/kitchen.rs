//! Kitchen mode's memory: which agents were prompted by voice, where the next
//! prompt goes, and what to say when they reply. Pure, so the controller does
//! the talking to herdr and the speaker.

use std::collections::HashSet;

use regex::Regex;

use crate::{
    inbox::{Reply, ReplyKind},
    speech,
};

/// About half a minute of speech.
const MAX_SPOKEN_CHARS: usize = 600;

#[derive(Debug, Default)]
pub struct Kitchen {
    /// Panes prompted by voice. Only their replies are read aloud.
    prompted: HashSet<String>,
    /// Where the next prompt goes: the pane last prompted or switched to.
    /// `None` means herdr's focused pane.
    pub current: Option<String>,
    /// The last thing read aloud, for "gjenta".
    pub last_spoken: Option<String>,
    /// A pane whose agent is waiting for a permission decision.
    pub permission: Option<String>,
    /// The name asked for in "bytt til …", while herdr looks it up.
    pub switching_to: Option<String>,
}

/// Something said instead of a prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Stop reading aloud.
    Stop,
    /// Read the last reply again.
    Repeat,
    /// Interrupt the agent, like pressing Escape.
    Interrupt,
    /// Answer a permission request: yes, no, or one of its numbered options.
    Allow,
    Deny,
    Choose(u8),
    /// Send the next prompts to the agent with this name.
    SwitchTo(String),
}

/// The command `transcript` is, if it's one. Short answers like "ja" and
/// "to" only count while a permission request is waiting; otherwise they're
/// replies to Claude.
pub fn command(transcript: &str, permission_waiting: bool) -> Option<Command> {
    let normalized = transcript
        .to_lowercase()
        .replace(|c: char| !c.is_alphanumeric() && !c.is_whitespace(), " ");
    let words: Vec<&str> = normalized.split_whitespace().collect();
    let phrase = words.join(" ");

    for prefix in ["bytt til ", "gå til ", "switch to "] {
        if let Some(name) = phrase.strip_prefix(prefix) {
            return Some(Command::SwitchTo(name.to_string()));
        }
    }
    let command = match phrase.as_str() {
        "stopp" | "stop" | "stille" | "ti stille" | "stopp opplesingen" => Command::Stop,
        "gjenta" | "si det igjen" | "hva sa du" | "repeat" => Command::Repeat,
        "avbryt" | "cancel" | "stopp claude" => Command::Interrupt,
        _ if !permission_waiting => return None,
        "ja" | "yes" | "ok" | "greit" | "godta" | "godkjenn" => Command::Allow,
        "nei" | "no" | "avslå" => Command::Deny,
        "en" | "én" | "ett" | "1" => Command::Choose(1),
        "to" | "2" => Command::Choose(2),
        "tre" | "3" => Command::Choose(3),
        _ => return None,
    };
    Some(command)
}

impl Kitchen {
    pub fn submitted(&mut self, pane_id: String) {
        if self.permission.as_ref() == Some(&pane_id) {
            self.permission = None;
        }
        self.prompted.insert(pane_id.clone());
        self.current = Some(pane_id);
    }

    /// What to say about `reply`, if it comes from an agent prompted by voice.
    pub fn reply(&mut self, reply: &Reply) -> Option<String> {
        if !self.prompted.contains(&reply.pane_id) {
            return None;
        }
        let spoken = match reply.kind {
            ReplyKind::Stop => {
                if self.permission.as_ref() == Some(&reply.pane_id) {
                    self.permission = None;
                }
                let text = speech::for_speech(&reply.text, MAX_SPOKEN_CHARS);
                if text.is_empty() {
                    "Claude er ferdig.".to_string()
                } else {
                    text
                }
            }
            ReplyKind::Permission => {
                self.permission = Some(reply.pane_id.clone());
                format!("{} Si ja eller nei.", permission_question(&reply.text))
            }
        };
        self.last_spoken = Some(spoken.clone());
        Some(spoken)
    }
}

/// How Whisper tends to spell "Claude" at the start of a sentence.
const WAKE_WORDS: &[&str] = &[
    "claude", "claud", "clod", "clode", "cloud", "klod", "klode", "kloden", "klaud", "klo",
];

/// What was said after the wake word, if `transcript` starts with one, as in
/// "Claude, kjør testene" or "Hei Claude." (empty then).
pub fn after_wake_word(transcript: &str) -> Option<String> {
    let mut rest = transcript.trim_start();
    let mut seen_greeting = false;
    loop {
        let end = rest
            .find(|c: char| !c.is_alphanumeric())
            .unwrap_or(rest.len());
        let word = rest[..end].to_lowercase();
        if !seen_greeting && ["hei", "hey", "ok", "okei"].contains(&word.as_str()) {
            seen_greeting = true;
        } else if WAKE_WORDS.contains(&word.as_str()) {
            let rest = rest[end..].trim_start_matches(|c: char| !c.is_alphanumeric());
            return Some(rest.trim_end().to_string());
        } else {
            return None;
        }
        rest = rest[end..].trim_start_matches(|c: char| !c.is_alphanumeric());
    }
}

/// Claude Code's "Claude needs your permission to use Bash" in Norwegian.
fn permission_question(message: &str) -> String {
    let tool = Regex::new(r"(?i)permission to use (.+?)\.?$").expect("valid regex");
    match tool.captures(message.trim()) {
        Some(c) => format!("Claude vil bruke {}.", &c[1]),
        None => "Claude trenger tillatelse.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_follows_the_wake_word() {
        assert_eq!(
            after_wake_word("Claude, kjør testene."),
            Some("kjør testene.".to_string())
        );
        assert_eq!(
            after_wake_word("Hei Klod! Stopp."),
            Some("Stopp.".to_string())
        );
        assert_eq!(after_wake_word("Claude."), Some(String::new()));
        assert_eq!(
            after_wake_word("Ok, cloud, gjenta"),
            Some("gjenta".to_string())
        );
        assert_eq!(after_wake_word("Hva er klokka?"), None);
        assert_eq!(after_wake_word("Jeg sa til Claude at"), None);
        assert_eq!(after_wake_word(""), None);
    }

    #[test]
    fn recognizes_commands_but_lets_prompts_through() {
        assert_eq!(command("Stopp.", false), Some(Command::Stop));
        assert_eq!(command("Si det igjen!", false), Some(Command::Repeat));
        assert_eq!(command("avbryt", false), Some(Command::Interrupt));
        assert_eq!(
            command("Bytt til review, ny meny.", false),
            Some(Command::SwitchTo("review ny meny".into()))
        );
        assert_eq!(command("Stopp å bruke mocks i testene", false), None);
        assert_eq!(command("ja", false), None, "an answer to Claude's question");
        assert_eq!(command("Ja.", true), Some(Command::Allow));
        assert_eq!(command("nei", true), Some(Command::Deny));
        assert_eq!(command("To.", true), Some(Command::Choose(2)));
    }

    fn reply(pane: &str, kind: ReplyKind, text: &str) -> Reply {
        Reply {
            pane_id: pane.into(),
            kind,
            text: text.into(),
        }
    }

    #[test]
    fn reads_replies_only_from_agents_prompted_by_voice() {
        let mut kitchen = Kitchen::default();
        assert_eq!(
            kitchen.reply(&reply("w1:p1", ReplyKind::Stop, "Hei.")),
            None
        );

        kitchen.submitted("w1:p1".into());
        assert_eq!(kitchen.current.as_deref(), Some("w1:p1"));
        assert_eq!(
            kitchen.reply(&reply("w1:p1", ReplyKind::Stop, "Testene er **grønne**.")),
            Some("Testene er grønne.".to_string())
        );
        assert_eq!(kitchen.last_spoken.as_deref(), Some("Testene er grønne."));
        assert_eq!(
            kitchen.reply(&reply("w2:p1", ReplyKind::Stop, "Hei.")),
            None
        );
        assert_eq!(
            kitchen.reply(&reply("w1:p1", ReplyKind::Stop, "```\nkode\n```")),
            Some("(kode)".to_string())
        );
    }

    #[test]
    fn asks_about_permissions_until_answered() {
        let mut kitchen = Kitchen::default();
        kitchen.submitted("w1:p1".into());
        assert_eq!(
            kitchen.reply(&reply(
                "w1:p1",
                ReplyKind::Permission,
                "Claude needs your permission to use Bash"
            )),
            Some("Claude vil bruke Bash. Si ja eller nei.".to_string())
        );
        assert_eq!(kitchen.permission.as_deref(), Some("w1:p1"));

        kitchen.reply(&reply("w1:p1", ReplyKind::Stop, "Ferdig."));
        assert_eq!(kitchen.permission, None, "the turn ended");

        kitchen.reply(&reply("w1:p1", ReplyKind::Permission, "Something else"));
        assert_eq!(
            kitchen.last_spoken.as_deref(),
            Some("Claude trenger tillatelse. Si ja eller nei.")
        );
        kitchen.submitted("w1:p1".into());
        assert_eq!(kitchen.permission, None, "a new prompt moves on");
    }
}
