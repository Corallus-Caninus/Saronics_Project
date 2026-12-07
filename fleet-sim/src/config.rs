use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::{ConfigError, HistoryError};
use crate::history::{DiskHistory, HistoryStore, MemoryHistory, SqliteHistory};

#[derive(Debug, Deserialize, Default)]
pub struct Config {
    #[serde(default)]
    pub history: HistoryConfig,
}

#[derive(Debug, Deserialize, Default)]
pub struct HistoryConfig {
    #[serde(default)]
    pub backend: HistoryBackend,
    pub path: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum HistoryBackend {
    #[default]
    Memory,
    Disk,
    Sqlite,
}

impl Config {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, ConfigError> {
        let path = path.as_ref().to_path_buf();
        let text = fs::read_to_string(&path).map_err(|source| ConfigError::Read {
            path: path.clone(),
            source,
        })?;
        toml::from_str(&text).map_err(|source| ConfigError::Parse { path, source })
    }

    pub fn from_toml_str(text: &str) -> Result<Self, ConfigError> {
        toml::from_str(text).map_err(|source| ConfigError::Parse {
            path: PathBuf::from("<memory>"),
            source,
        })
    }
}

impl HistoryConfig {
    pub fn build(&self, base: &Path) -> Result<Box<dyn HistoryStore>, HistoryError> {
        match self.backend {
            HistoryBackend::Memory => Ok(Box::new(MemoryHistory::new())),
            HistoryBackend::Disk => {
                let path = self
                    .path
                    .as_ref()
                    .ok_or(HistoryError::MissingPath("disk"))?;
                Ok(Box::new(DiskHistory::new(resolve(base, path))?))
            }
            HistoryBackend::Sqlite => {
                let path = self
                    .path
                    .as_ref()
                    .ok_or(HistoryError::MissingPath("sqlite"))?;
                let path = resolve(base, path);
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent)?;
                }
                Ok(Box::new(SqliteHistory::new(path)?))
            }
        }
    }
}

fn resolve(base: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}
