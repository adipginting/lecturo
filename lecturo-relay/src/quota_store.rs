//! The quota counters, kept in a small JSON file: day → device → usage, with
//! only the last two days retained. A rewrite is a temp file and a rename, so
//! a crash mid-save cannot leave half a file behind.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use crate::quota::DeviceUsage;

type Days = BTreeMap<String, BTreeMap<String, DeviceUsage>>;

#[derive(Debug, Default, Serialize, Deserialize)]
struct StoredQuota {
    #[serde(default)]
    days: Days,
}

pub struct FileQuotaStore {
    file: PathBuf,
    days: Mutex<Days>,
}

impl FileQuotaStore {
    /// Open the store, starting empty when the file is missing or corrupt.
    pub fn open(path: impl Into<PathBuf>) -> Self {
        let file = path.into();
        let days = load(&file);
        Self {
            file,
            days: Mutex::new(days),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Days> {
        self.days
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn usage(&self, device_id: &str, day: &str) -> DeviceUsage {
        self.lock()
            .get(day)
            .and_then(|devices| devices.get(device_id))
            .copied()
            .unwrap_or_default()
    }

    pub fn record(&self, device_id: &str, day: &str, requests: i64, tokens: i64) -> DeviceUsage {
        let mut days = self.lock();
        let updated = {
            let devices = days.entry(day.to_owned()).or_default();
            let usage = devices.entry(device_id.to_owned()).or_default();
            *usage = usage.plus(requests, tokens);
            *usage
        };
        prune(&mut days);
        if let Err(error) = save(&self.file, &days) {
            eprintln!(
                "lecturo-relay: failed to save quota file {}: {error}",
                self.file.display()
            );
        }
        updated
    }
}

fn load(file: &Path) -> Days {
    let Ok(text) = fs::read_to_string(file) else {
        return Days::new();
    };
    serde_json::from_str::<StoredQuota>(&text)
        .map(|stored| stored.days)
        .unwrap_or_default()
}

fn prune(days: &mut Days) {
    while days.len() > 2 {
        let Some(oldest) = days.keys().next().cloned() else {
            break;
        };
        days.remove(&oldest);
    }
}

fn temp_path(file: &Path) -> PathBuf {
    let mut name = file.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    file.with_file_name(name)
}

fn save(file: &Path, days: &Days) -> io::Result<()> {
    let stored = StoredQuota { days: days.clone() };
    let json = serde_json::to_string_pretty(&stored)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let temp = temp_path(file);
    fs::write(&temp, json)?;
    fs::rename(&temp, file)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn the_store_remembers_counters_across_reloads_and_separates_devices() {
        let directory = tempfile::tempdir().expect("temp dir");
        let file = directory.path().join("quota.json");
        {
            let store = FileQuotaStore::open(&file);
            store.record("device-a", "2026-09-14", 1, 100);
            store.record("device-a", "2026-09-14", 2, 50);
            store.record("device-b", "2026-09-14", 1, 10);
        }

        let reloaded = FileQuotaStore::open(&file);
        assert_eq!(
            reloaded.usage("device-a", "2026-09-14"),
            DeviceUsage {
                requests: 3,
                tokens: 150
            }
        );
        assert_eq!(
            reloaded.usage("device-b", "2026-09-14"),
            DeviceUsage {
                requests: 1,
                tokens: 10
            }
        );
        assert_eq!(
            reloaded.usage("device-c", "2026-09-14"),
            DeviceUsage::default()
        );
        assert!(!temp_path(&file).exists(), "temp file is renamed away");
    }

    #[test]
    fn only_the_last_two_days_are_kept() {
        let directory = tempfile::tempdir().expect("temp dir");
        let file = directory.path().join("quota.json");
        let store = FileQuotaStore::open(&file);
        store.record("device", "2026-09-12", 1, 1);
        store.record("device", "2026-09-13", 1, 1);
        store.record("device", "2026-09-14", 1, 1);

        let reloaded = FileQuotaStore::open(&file);
        assert_eq!(
            reloaded.usage("device", "2026-09-12"),
            DeviceUsage::default()
        );
        assert_eq!(
            reloaded.usage("device", "2026-09-13"),
            DeviceUsage {
                requests: 1,
                tokens: 1
            }
        );
        assert_eq!(
            reloaded.usage("device", "2026-09-14"),
            DeviceUsage {
                requests: 1,
                tokens: 1
            }
        );
    }

    #[test]
    fn a_corrupt_file_starts_the_day_over_instead_of_failing() {
        let directory = tempfile::tempdir().expect("temp dir");
        let file = directory.path().join("quota.json");
        fs::write(&file, "{ not json").expect("write corrupt file");
        let store = FileQuotaStore::open(&file);
        assert_eq!(store.usage("device", "2026-09-14"), DeviceUsage::default());
        store.record("device", "2026-09-14", 1, 5);
        let reloaded = FileQuotaStore::open(&file);
        assert_eq!(
            reloaded.usage("device", "2026-09-14"),
            DeviceUsage {
                requests: 1,
                tokens: 5
            }
        );
    }

    #[test]
    fn a_missing_file_starts_empty() {
        let directory = tempfile::tempdir().expect("temp dir");
        let file = directory.path().join("missing.json");
        let store = FileQuotaStore::open(&file);
        assert_eq!(store.usage("device", "2026-09-14"), DeviceUsage::default());
    }

    #[test]
    fn the_file_is_kotlin_compatible_and_pretty_printed() {
        let directory = tempfile::tempdir().expect("temp dir");
        let file = directory.path().join("quota.json");
        let store = FileQuotaStore::open(&file);
        store.record("device-a", "2026-09-14", 1, 100);
        let text = fs::read_to_string(&file).expect("read quota file");
        assert!(text.contains('\n'), "pretty-printed JSON");
        let value: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
        assert_eq!(value["days"]["2026-09-14"]["device-a"]["requests"], 1);
        assert_eq!(value["days"]["2026-09-14"]["device-a"]["tokens"], 100);
        assert_eq!(value.as_object().map(|object| object.len()), Some(1));
        assert_eq!(value["days"].as_object().map(|days| days.len()), Some(1));
    }

    #[test]
    fn unknown_fields_are_ignored_when_loading() {
        let directory = tempfile::tempdir().expect("temp dir");
        let file = directory.path().join("quota.json");
        fs::write(
            &file,
            r#"{"days":{"2026-09-14":{"device":{"requests":2,"tokens":9,"extra":true}}},"future":1}"#,
        )
        .expect("write quota file");
        let store = FileQuotaStore::open(&file);
        assert_eq!(
            store.usage("device", "2026-09-14"),
            DeviceUsage {
                requests: 2,
                tokens: 9
            }
        );
    }

    #[test]
    fn recording_is_thread_safe() {
        let directory = tempfile::tempdir().expect("temp dir");
        let file = directory.path().join("quota.json");
        let store = Arc::new(FileQuotaStore::open(&file));
        let mut handles = Vec::new();
        for _ in 0..8 {
            let store = Arc::clone(&store);
            handles.push(std::thread::spawn(move || {
                for _ in 0..25 {
                    store.record("device", "2026-09-14", 1, 10);
                }
            }));
        }
        for handle in handles {
            handle.join().expect("worker thread");
        }

        assert_eq!(
            store.usage("device", "2026-09-14"),
            DeviceUsage {
                requests: 200,
                tokens: 2_000
            }
        );
        let reloaded = FileQuotaStore::open(&file);
        assert_eq!(
            reloaded.usage("device", "2026-09-14"),
            DeviceUsage {
                requests: 200,
                tokens: 2_000
            }
        );
    }
}
