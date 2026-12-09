//! Post-processing applied to raw transcripts before they are delivered.
//!
//! Whitespace normalization, dictionary replacements, filler removal and smart
//! trailing punctuation.

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use regex::{NoExpand, Regex};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DictionaryEntry {
    pub id: String,
    pub trigger: String,
    pub replacement: String,
    #[serde(default = "yes")]
    pub is_enabled: bool,
    #[serde(default = "yes")]
    pub match_whole_word: bool,
}

fn yes() -> bool {
    true
}

/// Developer terms, one per line, most important first. See the file's header.
const GLOSSARY: &str = include_str!("../glossary.txt");

/// whisper.cpp keeps only the last 224 tokens of a prompt. Mixed-case terms
/// take about three characters a token, so this stays safely inside that.
const MAX_PROMPT_CHARS: usize = 600;

fn glossary_terms() -> impl Iterator<Item = &'static str> {
    GLOSSARY
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
}

/// A Whisper prompt that primes the user's dictionary words, then glossary
/// terms in file order, until the prompt is full.
pub fn vocabulary_prompt(dictionary: &[DictionaryEntry]) -> String {
    let own = dictionary
        .iter()
        .filter(|entry| entry.is_enabled)
        .map(|entry| entry.replacement.trim())
        .filter(|word| !word.is_empty() && word.len() <= 40 && !word.contains('\n'));
    let mut seen = HashSet::new();
    let mut prompt = String::new();
    for term in own.chain(glossary_terms().map(|term| -> &str { term })) {
        if !seen.insert(term.to_lowercase()) {
            continue;
        }
        // Room for ", " before the term and the final ".".
        if prompt.len() + term.len() + 3 > MAX_PROMPT_CHARS {
            break;
        }
        if !prompt.is_empty() {
            prompt.push_str(", ");
        }
        prompt.push_str(term);
    }
    if !prompt.is_empty() {
        prompt.push('.');
    }
    prompt
}

/// Glossary terms whose spelling can be restored wherever they're heard.
struct Corrections {
    pattern: Regex,
    /// Canonical spelling, by the matched text's lowercase letters and digits.
    canonical: HashMap<String, &'static str>,
}

static CORRECTIONS: LazyLock<Corrections> = LazyLock::new(|| {
    let mut canonical = HashMap::new();
    let mut alternatives = Vec::new();
    for term in glossary_terms() {
        let Some((annotation, parts)) = correctable(term) else {
            continue;
        };
        if canonical.insert(letters_and_digits(term), term).is_some() {
            continue;
        }
        let body = parts
            .iter()
            .map(|part| regex::escape(&part.to_lowercase()))
            .collect::<Vec<_>>()
            .join(r"[\s./_\-]?");
        // Annotations may come out as "@GetMapping", "at get mapping" or "get mapping".
        let prefix = if annotation { r"(?:@|\bat\s)?" } else { "" };
        alternatives.push(format!(r"{prefix}\b{body}"));
    }
    // Longer alternatives first, so "Spring Boot Actuator" wins over "Spring Boot".
    alternatives.sort_by_key(|a| std::cmp::Reverse(a.len()));
    let pattern = Regex::new(&format!(r"(?i)(?:{})\b", alternatives.join("|")))
        .expect("glossary terms are escaped");
    Corrections { pattern, canonical }
});

/// Splits a term into the parts that may be spoken or written apart, if its
/// spelling is distinctive enough to correct without hitting ordinary words:
/// inner capitals (JUnit), digits (Log4j), separators (Vue.js), or a phrase
/// with a capital (Spring Boot). Returns whether it's an annotation, too.
fn correctable(term: &str) -> Option<(bool, Vec<String>)> {
    let (annotation, body) = match term.strip_prefix('@') {
        Some(rest) => (true, rest),
        None => (false, term),
    };
    if !body
        .chars()
        .all(|c| c.is_alphanumeric() || " ./_-".contains(c))
    {
        return None;
    }
    let words: Vec<&str> = body.split_whitespace().collect();
    let inner_capital = words.iter().any(|word| {
        word.chars().skip(1).any(char::is_uppercase) && word.chars().any(char::is_lowercase)
    });
    let digit = body.chars().any(|c| c.is_ascii_digit());
    let separator = words.iter().any(|word| word.contains(['.', '/', '_', '-']));
    let capitalized_phrase = words.len() > 1 && body.chars().any(char::is_uppercase);
    if !(inner_capital || digit || separator || capitalized_phrase) {
        return None;
    }
    let parts: Vec<String> = body
        .split(|c: char| !c.is_alphanumeric())
        .flat_map(split_case)
        .collect();
    (!parts.is_empty()).then_some((annotation, parts))
}

/// "XMLHttpRequest" → ["XML", "Http", "Request"], "Log4j" → ["Log", "4", "j"].
fn split_case(word: &str) -> Vec<String> {
    let chars: Vec<char> = word.chars().collect();
    let mut parts = Vec::new();
    let mut current = String::new();
    for (i, &c) in chars.iter().enumerate() {
        let prev = i.checked_sub(1).map(|p| chars[p]);
        let next = chars.get(i + 1);
        let boundary = prev.is_some_and(|p| {
            (p.is_lowercase() && c.is_uppercase())
                || (p.is_alphabetic() != c.is_alphabetic())
                || (p.is_uppercase() && c.is_uppercase() && next.is_some_and(|n| n.is_lowercase()))
        });
        if boundary && !current.is_empty() {
            parts.push(std::mem::take(&mut current));
        }
        current.push(c);
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

fn letters_and_digits(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Restores the glossary spelling of distinctive terms, e.g. "type script" →
/// "TypeScript" and "nodejs" → "Node.js".
pub fn apply_glossary(text: &str) -> String {
    let corrections = &*CORRECTIONS;
    corrections
        .pattern
        .replace_all(text, |caps: &regex::Captures| {
            let found = &caps[0];
            let key = letters_and_digits(found);
            let canonical = corrections.canonical.get(&key).or_else(|| {
                // An annotation spoken as "at …".
                key.strip_prefix("at")
                    .and_then(|rest| corrections.canonical.get(rest))
            });
            canonical.map_or_else(|| found.to_string(), |c| (*c).to_string())
        })
        .into_owned()
}

/// Full pipeline: engine cleanup, glossary spellings, dictionary, then trailing punctuation.
pub fn process(raw: &str, dictionary: &[DictionaryEntry]) -> String {
    let text = normalize_transcription(raw);
    let text = apply_glossary(&text);
    let text = apply_dictionary(&text, dictionary);
    strip_trailing_period(&text)
}

/// Subtitle credits and outros Whisper has learned from video and repeats
/// over silence or noise.
const CREDITS: &[&str] = &[
    "teksting av",
    "tekstet av",
    "undertekster av",
    "undertekst av",
    "nicolai winther",
    "ai media",
    "amara org",
];
const OUTROS: &[&str] = &[
    "you",
    "thanks for watching",
    "thank you for watching",
    "takk for at du så på",
    "takk for at dere så på",
    "takk for at du så",
];

/// Whether a transcript is something Whisper made up rather than heard:
/// nothing but punctuation, letters outside the Latin alphabet (Norwegian
/// and English use none), or subtitle credits.
pub fn is_hallucination(text: &str) -> bool {
    if !text.chars().any(char::is_alphanumeric) {
        return true;
    }
    let latin = |c: char| matches!(c, '\0'..='\u{24F}' | '\u{1E00}'..='\u{1EFF}');
    if text.chars().any(|c| c.is_alphabetic() && !latin(c)) {
        return true;
    }
    let words = text
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    CREDITS.iter().any(|credit| words.contains(credit)) || OUTROS.contains(&words.as_str())
}

/// The patterns below are fixed at compile time and exercised by the tests, so
/// failing to compile one is a programming error.
const STATIC_PATTERN: &str = "static regex pattern is valid";

static PLACEHOLDERS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"\[(?:BLANK_AUDIO|SILENCE)\]",
        r"<\|nospeech\|>",
        r"\[\s*S\s*\]",
    ]
    .iter()
    .map(|p| Regex::new(p).expect(STATIC_PATTERN))
    .collect()
});

const NOISE_TERMS: &[&str] = &[
    "applause",
    "background noise",
    "blank audio",
    "breathing",
    "cough",
    "coughing",
    "exhale",
    "heartbeat",
    "indistinct",
    "inaudible",
    "inhale",
    "laughing",
    "laughter",
    "loud noise",
    "muffled speech",
    "music",
    "noise",
    "silence",
    "sigh",
    "sighs",
    "sniffing",
    "static",
    "unclear speech",
    "unintelligible",
    "wind",
    "wind blowing",
    "wind noise",
];

static NOISE_LABEL: LazyLock<Regex> = LazyLock::new(|| {
    let terms: Vec<String> = NOISE_TERMS.iter().map(|t| regex::escape(t)).collect();
    Regex::new(&format!(r"(?i)[\[(]\s*(?:{})\s*[\])]", terms.join("|"))).expect(STATIC_PATTERN)
});

static WHITESPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").expect(STATIC_PATTERN));

// A lookahead, `(?=$|[\s,.;:!?])`, would be simplest, but the regex crate
// doesn't support it. `remove_fillers` checks that boundary by hand instead.
static FILLER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(^|[\s,.;:!?])(?:uh+|um+|umm+|uhm+|erm+|hmm+|øh+m*|eh+m*)")
        .expect(STATIC_PATTERN)
});

static SPACE_BEFORE_PUNCTUATION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s+([,.;:!?])").expect(STATIC_PATTERN));

/// Removes Whisper's placeholder tokens, bracketed noise labels and filler words.
pub fn normalize_transcription(text: &str) -> String {
    let mut out = text.to_string();
    for re in PLACEHOLDERS.iter() {
        out = re.replace_all(&out, " ").into_owned();
    }
    out = NOISE_LABEL.replace_all(&out, " ").into_owned();
    out = WHITESPACE.replace_all(&out, " ").into_owned();

    out = remove_fillers(&out);
    out = SPACE_BEFORE_PUNCTUATION
        .replace_all(&out, "$1")
        .into_owned();
    out = WHITESPACE.replace_all(&out, " ").into_owned();
    out.trim().to_string()
}

fn is_filler_boundary(c: char) -> bool {
    c.is_whitespace() || ",.;:!?".contains(c)
}

fn remove_fillers(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut copied_to = 0;
    let mut search_from = 0;

    while let Some(caps) = FILLER.captures_at(text, search_from) {
        // Group 0 is the whole match and group 1 always participates (it can
        // match the empty `^`), so both are present on every match.
        let (Some(whole), Some(boundary)) = (caps.get(0), caps.get(1)) else {
            break;
        };
        let rest = &text[whole.end()..];
        let mut after = rest.chars();
        let boundary_ok = match after.next() {
            None => true,
            Some(c) => is_filler_boundary(c),
        };

        if !boundary_ok {
            // Retry one character further on, as a backtracking engine would.
            match text[whole.start()..].chars().next() {
                Some(c) => search_from = whole.start() + c.len_utf8(),
                None => break,
            }
            continue;
        }

        // Keep the boundary character before the filler, drop the filler and at
        // most one punctuation mark straight after it.
        let mut end = whole.end();
        if let Some(c) = rest.chars().next()
            && ",.;:!?".contains(c)
        {
            end += c.len_utf8();
        }
        out.push_str(&text[copied_to..whole.start()]);
        out.push_str(boundary.as_str());
        copied_to = end;
        search_from = end;
        if search_from >= text.len() {
            break;
        }
    }
    out.push_str(&text[copied_to..]);
    out
}

/// Applies enabled dictionary entries in order. Each entry sees the output of
/// the ones before it.
pub fn apply_dictionary(text: &str, entries: &[DictionaryEntry]) -> String {
    if text.is_empty() || entries.is_empty() {
        return text.to_string();
    }
    let mut out = text.to_string();
    for entry in entries.iter().filter(|e| e.is_enabled) {
        let trigger = entry.trigger.trim();
        if trigger.is_empty() {
            continue;
        }
        let Some(re) = dictionary_regex(trigger, entry.match_whole_word) else {
            continue;
        };
        out = re
            .replace_all(&out, NoExpand(&entry.replacement))
            .into_owned();
    }
    out
}

fn dictionary_regex(trigger: &str, whole_word: bool) -> Option<Regex> {
    let mut pattern = regex::escape(trigger).replace(' ', r"\s+");
    let is_word_char = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    if whole_word && is_word_char(trigger.chars().next()) {
        pattern = format!(r"\b{pattern}");
    }
    if whole_word && is_word_char(trigger.chars().last()) {
        pattern = format!(r"{pattern}\b");
    }
    Regex::new(&format!("(?i){pattern}")).ok()
}

static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^\+?\(?\d(?:[\d\s.,\-()/:]*\d)?$").expect(STATIC_PATTERN));
static EMAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^[^\s@]+@[^\s@]+\.[^\s@]+$").expect(STATIC_PATTERN));
static URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^(?:[a-z][a-z0-9+.\-]*://\S+|www\.\S+\.\S+|[a-z0-9\-]+(?:\.[a-z0-9\-]+)*\.[a-z]{2,}(?:[/:?#]\S*)?)$",
    )
    .expect(STATIC_PATTERN)
});

/// Drops the period Whisper adds after short non-prose dictations such as an
/// email address, URL, number or single word. Sentences keep their period.
pub fn strip_trailing_period(text: &str) -> String {
    let Some(candidate) = text.trim().strip_suffix('.') else {
        return text.to_string();
    };
    if candidate.is_empty() || candidate.ends_with('.') {
        return text.to_string();
    }
    let is_plain_token = !candidate.chars().any(|c| c.is_whitespace() || c == '.');
    if NUMBER.is_match(candidate)
        || EMAIL.is_match(candidate)
        || URL.is_match(candidate)
        || is_plain_token
    {
        candidate.to_string()
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(trigger: &str, replacement: &str, whole_word: bool) -> DictionaryEntry {
        DictionaryEntry {
            id: trigger.to_string(),
            trigger: trigger.to_string(),
            replacement: replacement.to_string(),
            is_enabled: true,
            match_whole_word: whole_word,
        }
    }

    #[test]
    fn normalization_removes_whisper_placeholders() {
        assert_eq!(
            normalize_transcription(" [BLANK_AUDIO]  hello   <|nospeech|> [SILENCE] "),
            "hello"
        );
        assert_eq!(
            normalize_transcription("[wind blowing] (heartbeat) answer [S]"),
            "answer"
        );
        assert_eq!(
            normalize_transcription("[wind] (Loud noise) (indistinct)"),
            ""
        );
    }

    #[test]
    fn placeholders_are_case_sensitive_but_noise_labels_are_not() {
        assert_eq!(
            normalize_transcription("[blank_audio] hi"),
            "[blank_audio] hi"
        );
        assert_eq!(normalize_transcription("[MUSIC] hi (wind)"), "hi");
    }

    #[test]
    fn auto_edit_removes_fillers() {
        assert_eq!(normalize_transcription("um um"), "");
        assert_eq!(
            normalize_transcription("So, um, I think uhh we should go."),
            "So, I think we should go."
        );
        assert_eq!(normalize_transcription("Hmm. Okay"), "Okay");
        // Words that merely start with a filler are left alone.
        assert_eq!(
            normalize_transcription("umbrella hummus"),
            "umbrella hummus"
        );
        assert_eq!(normalize_transcription("um, hm er"), "hm er");
        // Norwegian fillers go too.
        assert_eq!(
            normalize_transcription("Så, øh, vi kan ehm deploye."),
            "Så, vi kan deploye."
        );
    }

    #[test]
    fn dictionary_matches_whole_words_case_insensitively() {
        let entries = [entry("bm speak", "BM Speak", true)];
        assert_eq!(
            apply_dictionary("I use bm   SPEAK daily", &entries),
            "I use BM Speak daily"
        );
        let entries = [entry("cat", "dog", true)];
        assert_eq!(
            apply_dictionary("cat concatenate", &entries),
            "dog concatenate"
        );
        let entries = [entry("cat", "dog", false)];
        assert_eq!(
            apply_dictionary("cat concatenate", &entries),
            "dog condogenate"
        );
    }

    #[test]
    fn dictionary_skips_boundaries_for_symbols_and_inserts_literally() {
        let entries = [entry("@home", "$1 home", true)];
        assert_eq!(
            apply_dictionary("at x@home now", &entries),
            "at x$1 home now"
        );
    }

    #[test]
    fn dictionary_rules_chain_and_skip_disabled() {
        let mut disabled = entry("b", "z", true);
        disabled.is_enabled = false;
        let entries = [entry("a", "b", true), disabled, entry("b", "c", true)];
        assert_eq!(apply_dictionary("a", &entries), "c");
    }

    #[test]
    fn smart_trailing_punctuation_strips_non_prose() {
        let cases = [
            ("roy.sanhik@gmail.com.", "roy.sanhik@gmail.com"),
            (
                "https://example.com/pricing.",
                "https://example.com/pricing",
            ),
            ("www.example.com.", "www.example.com"),
            ("example.com.", "example.com"),
            ("example.com/docs/setup.", "example.com/docs/setup"),
            ("3.14.", "3.14"),
            ("1,000.", "1,000"),
            ("1.2.3.", "1.2.3"),
            ("+49 170 1234567.", "+49 170 1234567"),
            ("(555) 123-4567.", "(555) 123-4567"),
            ("5.", "5"),
            ("Hello.", "Hello"),
            ("ABC123.", "ABC123"),
            ("€1,000.", "€1,000"),
            (" roy.sanhik@gmail.com. ", "roy.sanhik@gmail.com"),
        ];
        for (input, expected) in cases {
            assert_eq!(strip_trailing_period(input), expected, "input: {input:?}");
        }
    }

    #[test]
    fn smart_trailing_punctuation_keeps_prose() {
        for input in [
            "This is a normal sentence.",
            "Email me at roy@gmail.com.",
            "Wait...",
            "Wait…",
            "U.S.",
            "Really?",
            "Stop!",
            ".",
            "",
            "roy@gmail.com",
        ] {
            assert_eq!(strip_trailing_period(input), input, "input: {input:?}");
        }
    }

    #[test]
    fn filler_removal_handles_unicode_neighbours() {
        // Accented letters after a filler make it part of a word.
        assert_eq!(normalize_transcription("umé ummé"), "umé ummé");
        // Multi-byte text around a removed filler survives intact.
        assert_eq!(
            normalize_transcription("café, um, naïve 日本語 uh"),
            "café, naïve 日本語"
        );
        // An ellipsis character isn't a boundary, so the filler stays.
        assert_eq!(normalize_transcription("um… right"), "um… right");
        assert_eq!(normalize_transcription(""), "");
        assert_eq!(normalize_transcription("   "), "");
    }

    #[test]
    fn dictionary_handles_unicode_and_empty_input() {
        let entries = [entry("café", "coffee shop", true)];
        assert_eq!(
            apply_dictionary("Meet at the CAFÉ, not cafés", &entries),
            "Meet at the coffee shop, not cafés"
        );
        let entries = [entry("  ", "x", true), entry("ß", "ss", false)];
        assert_eq!(apply_dictionary("Straße", &entries), "Strasse");
        assert_eq!(apply_dictionary("", &entries), "");
    }

    #[test]
    fn smart_trailing_punctuation_handles_unicode() {
        assert_eq!(strip_trailing_period("東京."), "東京");
        assert_eq!(strip_trailing_period("naïve café."), "naïve café.");
        assert_eq!(strip_trailing_period("é"), "é");
    }

    #[test]
    fn process_cleans_up_and_strips_a_lone_trailing_period() {
        assert_eq!(process("um Hello.", &[]), "Hello");
        assert_eq!(process("example.com.", &[]), "example.com");
        assert_eq!(
            process("We should ship it today.", &[]),
            "We should ship it today."
        );
    }

    #[test]
    fn prompt_puts_dictionary_words_first_and_stays_within_budget() {
        let mut off = entry("kube", "Kubernetes", true);
        off.is_enabled = false;
        let prompt = vocabulary_prompt(&[
            entry("bm speak", "BM Speak", true),
            off,
            entry("x", " ", true),
        ]);
        assert!(
            prompt.starts_with("BM Speak, TypeScript, JavaScript"),
            "{prompt}"
        );
        assert!(prompt.ends_with('.'));
        assert!(prompt.len() <= MAX_PROMPT_CHARS);
        // Duplicates of glossary terms aren't repeated.
        let own = vocabulary_prompt(&[entry("ts", "TypeScript", true)]);
        assert_eq!(own.matches("TypeScript").count(), 1);
    }

    #[test]
    fn glossary_restores_distinctive_spellings() {
        assert_eq!(
            apply_glossary("we use type script and nodejs with spring boot"),
            "we use TypeScript and Node.js with Spring Boot"
        );
        assert_eq!(
            apply_glossary("Junit og log 4 j i intellij, postgresql og graph ql"),
            "JUnit og Log4j i IntelliJ, PostgreSQL og GraphQL"
        );
        assert_eq!(
            apply_glossary("legg på at get mapping, @RestController og rest controller"),
            "legg på @GetMapping, @RestController og @RestController"
        );
        assert_eq!(
            apply_glossary("a null pointer exception in the ci cd pipeline"),
            "a NullPointerException in the CI/CD pipeline"
        );
        assert_eq!(
            apply_glossary("Spring Boot Actuator and spring boot"),
            "Spring Boot Actuator and Spring Boot"
        );
    }

    #[test]
    fn glossary_leaves_ordinary_words_alone() {
        let text = "Let's rest, react calmly, and test the data at the dom later.";
        assert_eq!(apply_glossary(text), text);
        assert_eq!(apply_glossary("TypeScriptish"), "TypeScriptish");
    }

    #[test]
    fn splits_terms_into_spoken_parts() {
        assert_eq!(split_case("XMLHttpRequest"), ["XML", "Http", "Request"]);
        assert_eq!(split_case("Log4j"), ["Log", "4", "j"]);
        assert_eq!(split_case("JUnit"), ["J", "Unit"]);
        assert!(correctable("React").is_none());
        assert!(correctable("REST").is_none());
        assert!(correctable("N+1 query").is_none());
        assert!(correctable("@Test").is_none());
    }

    #[test]
    fn spots_what_whisper_makes_up() {
        for made_up in [
            ".",
            "…",
            "и пипупу, пипупу",
            "ご視聴ありがとうございました",
            "Teksting av Nicolai Winther",
            "Undertekster av Ai-Media",
            "you",
            "Thanks for watching!",
            "Takk for at du så på.",
        ] {
            assert!(is_hallucination(made_up), "{made_up}");
        }
        for heard in [
            "Kjør testene på nytt",
            "Fix the bug in the café menu",
            "Ålesund, Tromsø og Bodø",
            "Takk for at du så på PR-en min",
            "Are you there",
        ] {
            assert!(!is_hallucination(heard), "{heard}");
        }
    }
}
