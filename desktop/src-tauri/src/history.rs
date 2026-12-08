//! Past dictations, stored as JSON in the app's data directory.
//!
//! Changes apply in memory first and are then saved. If saving fails the error
//! is returned, and the change is written with the next successful save.

use std::{
    fs::{self, File},
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub id: String,
    /// Milliseconds since the Unix epoch.
    pub created_at: u64,
    pub transcript: String,
    pub duration_secs: f64,
    pub model: String,
    pub word_count: usize,
}

pub struct History {
    path: PathBuf,
    items: Vec<HistoryItem>,
}

impl History {
    /// Reads history from `data_dir`. A missing file starts empty.
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("history.json");
        Self {
            items: read_json(&path),
            path,
        }
    }

    /// Newest first.
    pub fn items(&self) -> &[HistoryItem] {
        &self.items
    }

    /// Records a transcript. Empty transcripts aren't kept and return `None`.
    pub fn add(
        &mut self,
        transcript: &str,
        duration_secs: f64,
        model: &str,
    ) -> Result<Option<HistoryItem>, String> {
        if transcript.is_empty() {
            return Ok(None);
        }
        let item = HistoryItem {
            id: uuid::Uuid::new_v4().to_string(),
            created_at: now_ms(),
            transcript: transcript.to_string(),
            duration_secs,
            model: model.to_string(),
            word_count: transcript.split_whitespace().count(),
        };
        self.items.insert(0, item.clone());
        write_json(&self.path, &self.items).map(|()| Some(item))
    }

    pub fn delete(&mut self, id: &str) -> Result<(), String> {
        let Some(index) = self.items.iter().position(|item| item.id == id) else {
            return Ok(());
        };
        self.items.remove(index);
        write_json(&self.path, &self.items)
    }

    pub fn clear(&mut self) -> Result<(), String> {
        self.items.clear();
        write_json(&self.path, &self.items)
    }
}
/// Milliseconds since the Unix epoch, or 0 if the clock is set before 1970.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or_default()
}

/// Reads a JSON file, or the default when there isn't one yet.
///
/// A file that exists but can't be read is moved aside to `*.corrupt` and
/// logged, so the next save doesn't silently overwrite data that might still be
/// recovered by hand.
fn read_json<T: DeserializeOwned + Default>(path: &Path) -> T {
    let parsed = match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
        Err(e) if e.kind() == ErrorKind::NotFound => return T::default(),
        Err(e) => Err(e.to_string()),
    };
    parsed.unwrap_or_else(|e| {
        let backup = path.with_extension("json.corrupt");
        eprintln!(
            "[history] couldn't read {}: {e}; moving it to {}",
            path.display(),
            backup.display()
        );
        if let Err(e) = fs::rename(path, &backup) {
            eprintln!("[history] couldn't move it aside: {e}");
        }
        T::default()
    })
}

/// Writes to a temporary file, flushes it to disk and renames it over `path`, so
/// a crash or power loss leaves either the old file or the new one, never a
/// truncated mix.
fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    let result = write_synced(&tmp, &json).and_then(|()| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(|e| e.to_string())
}

fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh directory under the system temp dir, removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("speaktype-test-{}", uuid::Uuid::new_v4()));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn items_survive_a_reload() {
        let dir = TempDir::new();
        let mut history = History::load(&dir.0);
        assert!(history.items().is_empty());

        assert!(history.add("", 1.0, "Tiny").unwrap().is_none());
        let first = history.add("hello world", 1.5, "Tiny").unwrap().unwrap();
        let second = history
            .add("  three  short words ", 2.0, "Base")
            .unwrap()
            .unwrap();
        assert_eq!(second.word_count, 3);

        let reloaded = History::load(&dir.0);
        let ids: Vec<_> = reloaded.items().iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, [second.id.as_str(), first.id.as_str()]);
        assert_eq!(reloaded.items()[1].transcript, "hello world");
        assert!(!dir.0.join("history.json.tmp").exists());
    }

    #[test]
    fn delete_and_clear_are_saved() {
        let dir = TempDir::new();
        let mut history = History::load(&dir.0);
        history.add("keep me", 1.0, "Tiny").unwrap();
        let item = history.add("delete me", 1.0, "Tiny").unwrap().unwrap();

        history.delete("no such id").unwrap();
        history.delete(&item.id).unwrap();
        assert_eq!(History::load(&dir.0).items().len(), 1);

        history.clear().unwrap();
        assert!(History::load(&dir.0).items().is_empty());
    }

    #[test]
    fn unreadable_files_are_set_aside_instead_of_overwritten() {
        let dir = TempDir::new();
        let path = dir.0.join("history.json");
        fs::write(&path, "{ not json").unwrap();

        let mut history = History::load(&dir.0);
        assert!(history.items().is_empty());
        assert_eq!(
            fs::read_to_string(dir.0.join("history.json.corrupt")).unwrap(),
            "{ not json"
        );
        history.add("fresh start", 1.0, "Tiny").unwrap();
        assert_eq!(History::load(&dir.0).items().len(), 1);
    }
}
