//! Data locations for the Rust slice.
//!
//! The slice deliberately uses its own directory (`lecturo-gpui`) so the C#
//! application's database and settings at `~/.local/share/lecturo` and
//! `~/.config/lecturo` stay untouched until the rewrite replaces it.

use std::env;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// Where the slice keeps its SQLite database, copied documents, crops and cached
/// page renders. `LECTURO_DATA_DIR` overrides the default for tests/dev runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub data_dir: PathBuf,
}

impl AppPaths {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
        }
    }

    /// `$LECTURO_DATA_DIR`, else `$XDG_DATA_HOME/lecturo-gpui`, else
    /// `~/.local/share/lecturo-gpui`.
    pub fn from_env() -> Self {
        if let Some(dir) = env::var_os("LECTURO_DATA_DIR").filter(|dir| !dir.is_empty()) {
            return Self::new(PathBuf::from(dir));
        }
        if let Some(dir) = env::var_os("XDG_DATA_HOME").filter(|dir| !dir.is_empty()) {
            return Self::new(PathBuf::from(dir).join("lecturo-gpui"));
        }
        let home = env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        Self::new(home.join(".local").join("share").join("lecturo-gpui"))
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("lecturo.db")
    }

    pub fn documents_dir(&self) -> PathBuf {
        self.data_dir.join("documents")
    }

    pub fn crops_dir(&self) -> PathBuf {
        self.data_dir.join("crops")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.data_dir.join("cache")
    }

    /// Cached document covers. `covers::ensure_cover` writes through
    /// [`AppPaths::ensure`] or the covers module's own parent creation.
    pub fn covers_dir(&self) -> PathBuf {
        self.data_dir.join("covers")
    }

    pub fn ensure(&self) -> Result<()> {
        for dir in [
            &self.data_dir,
            &self.documents_dir(),
            &self.crops_dir(),
            &self.cache_dir(),
            &self.covers_dir(),
        ] {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        Ok(())
    }

    pub fn document_path(&self, file_name: &str) -> PathBuf {
        self.documents_dir().join(file_name)
    }

    pub fn crop_path(&self, file_name: &str) -> PathBuf {
        self.crops_dir().join(file_name)
    }

    pub fn ensure_parent(path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        Ok(())
    }
}

impl Default for AppPaths {
    fn default() -> Self {
        Self::from_env()
    }
}
