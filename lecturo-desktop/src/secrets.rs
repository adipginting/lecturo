//! Provider API keys: the OS secret store plus deterministic test adapters.
//!
//! The production adapter (`KeyringSecretStore`) talks to the freedesktop
//! Secret Service over D-Bus through `keyring`'s pure-Rust `async-secret-service`
//! backend (zbus). It never writes a key into SQLite or a plain file. When no
//! secret service is reachable the app falls back to a session-only in-memory
//! store and reports that in Settings; keys are then not persisted at all.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, RwLock};

use anyhow::{Context, Result};

use crate::ports::SecretStore;

/// The keyring service name under which Lecturo entries live.
pub const KEYRING_SERVICE: &str = "lecturo-desktop";

/// The well-known name for a provider's API key (`openai-api-key`, ...),
/// matching the names the C# desktop used.
pub fn api_key_name(provider: &str) -> String {
    format!("{}-api-key", provider.trim().to_ascii_lowercase())
}

/// The production adapter: the system secret service (gnome-keyring, KWallet's
/// Secret Service compatibility layer, or any freedesktop Secret Service).
pub struct KeyringSecretStore {
    service: String,
}

impl KeyringSecretStore {
    pub fn new() -> Self {
        Self {
            service: KEYRING_SERVICE.to_owned(),
        }
    }

    #[allow(dead_code)]
    #[cfg(test)]
    fn with_service(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    /// Whether a Secret Service is answerable right now. Reads a probe entry;
    /// `NoEntry` is a healthy answer and means the store is available.
    pub fn is_available(&self) -> bool {
        match keyring::Entry::new(&self.service, "__lecturo_probe__") {
            Ok(entry) => match entry.get_password() {
                Ok(_) | Err(keyring::Error::NoEntry) => true,
                Err(_) => false,
            },
            Err(_) => false,
        }
    }

    fn entry(&self, key: &str) -> Result<keyring::Entry> {
        keyring::Entry::new(&self.service, key)
            .with_context(|| format!("opening keyring entry {key}"))
    }
}

impl Default for KeyringSecretStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SecretStore for KeyringSecretStore {
    fn get(&self, key: &str) -> Result<Option<String>> {
        match self.entry(key)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(anyhow::anyhow!("OS secret store read failed: {error}")),
        }
    }

    fn set(&self, key: &str, value: &str) -> Result<()> {
        self.entry(key)?
            .set_password(value)
            .map_err(|error| anyhow::anyhow!("OS secret store write failed: {error}"))
    }

    fn delete(&self, key: &str) -> Result<()> {
        match self.entry(key)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(anyhow::anyhow!("OS secret store delete failed: {error}")),
        }
    }

    fn backend(&self) -> &'static str {
        "OS secret store (freedesktop Secret Service)"
    }
}

/// Deterministic in-memory adapter. Used by tests and, when no OS secret store
/// is available, as a clearly-reported session-only fallback (never persisted).
#[derive(Default)]
pub struct MemorySecretStore {
    entries: RwLock<HashMap<String, String>>,
    backend: &'static str,
    warning: Option<String>,
}

impl MemorySecretStore {
    pub fn new() -> Self {
        Self {
            entries: RwLock::new(HashMap::new()),
            backend: "in-memory (test adapter)",
            warning: None,
        }
    }

    /// The session-only fallback: no claim to be the test adapter, and an
    /// explicit warning shown in Settings.
    pub fn session_only() -> Self {
        Self {
            entries: RwLock::new(HashMap::new()),
            backend: "in-memory (session only)",
            warning: Some(
                "The OS secret store is unavailable; API keys are kept for this session only \
                 and will not be saved."
                    .to_owned(),
            ),
        }
    }

    pub fn snapshot(&self) -> HashMap<String, String> {
        self.entries
            .read()
            .map(|entries| entries.clone())
            .unwrap_or_default()
    }
}

impl SecretStore for MemorySecretStore {
    fn get(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .entries
            .read()
            .map_err(|_| anyhow::anyhow!("secret store lock poisoned"))?
            .get(key)
            .cloned())
    }

    fn set(&self, key: &str, value: &str) -> Result<()> {
        self.entries
            .write()
            .map_err(|_| anyhow::anyhow!("secret store lock poisoned"))?
            .insert(key.to_owned(), value.to_owned());
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<()> {
        self.entries
            .write()
            .map_err(|_| anyhow::anyhow!("secret store lock poisoned"))?
            .remove(key);
        Ok(())
    }

    fn backend(&self) -> &'static str {
        self.backend
    }

    fn warning(&self) -> Option<String> {
        self.warning.clone()
    }
}

/// Deterministic file-backed test adapter. **Tests/dev only**: it writes
/// secrets in plain text, so production code never constructs it (see
/// [`create_secret_store`]).
#[derive(Debug, Clone)]
pub struct FileSecretStore {
    path: PathBuf,
    entries: std::sync::Arc<Mutex<HashMap<String, String>>>,
}

impl FileSecretStore {
    pub fn open(path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        let entries = if path.exists() {
            let text =
                fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
            serde_json::from_str::<HashMap<String, String>>(&text)
                .with_context(|| format!("parsing {}", path.display()))?
        } else {
            HashMap::new()
        };
        Ok(Self {
            path,
            entries: std::sync::Arc::new(Mutex::new(entries)),
        })
    }

    fn persist(&self, entries: &HashMap<String, String>) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
        }
        let text = serde_json::to_string_pretty(entries)?;
        fs::write(&self.path, text).with_context(|| format!("writing {}", self.path.display()))?;
        Ok(())
    }
}

impl SecretStore for FileSecretStore {
    fn get(&self, key: &str) -> Result<Option<String>> {
        let entries = self
            .entries
            .lock()
            .map_err(|_| anyhow::anyhow!("secret store lock poisoned"))?;
        Ok(entries.get(key).cloned())
    }

    fn set(&self, key: &str, value: &str) -> Result<()> {
        let mut entries = self
            .entries
            .lock()
            .map_err(|_| anyhow::anyhow!("secret store lock poisoned"))?;
        entries.insert(key.to_owned(), value.to_owned());
        self.persist(&entries)
    }

    fn delete(&self, key: &str) -> Result<()> {
        let mut entries = self
            .entries
            .lock()
            .map_err(|_| anyhow::anyhow!("secret store lock poisoned"))?;
        entries.remove(key);
        self.persist(&entries)
    }

    fn backend(&self) -> &'static str {
        "file (test adapter only)"
    }
}

/// Picks the production store: the OS secret store when a Secret Service
/// answers, otherwise a session-only in-memory store with a visible warning.
/// There is no plain-file fallback for production keys.
pub fn create_secret_store() -> Box<dyn SecretStore> {
    let keyring = KeyringSecretStore::new();
    if keyring.is_available() {
        Box::new(keyring)
    } else {
        Box::new(MemorySecretStore::session_only())
    }
}
