use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};

use crate::error::HistoryError;
use crate::model::{Tick, World};

pub trait HistoryStore {
    fn reset(&mut self) -> Result<(), HistoryError>;
    fn record(&mut self, world: &World) -> Result<(), HistoryError>;
    fn get(&self, tick: Tick) -> Result<Option<World>, HistoryError>;
}

#[derive(Debug, Default)]
pub struct MemoryHistory {
    states: BTreeMap<Tick, World>,
}

impl MemoryHistory {
    pub fn new() -> Self {
        Self::default()
    }
}

impl HistoryStore for MemoryHistory {
    fn reset(&mut self) -> Result<(), HistoryError> {
        self.states.clear();
        Ok(())
    }

    fn record(&mut self, world: &World) -> Result<(), HistoryError> {
        self.states.insert(world.tick, world.clone());
        Ok(())
    }

    fn get(&self, tick: Tick) -> Result<Option<World>, HistoryError> {
        Ok(self.states.get(&tick).cloned())
    }
}

#[derive(Debug)]
pub struct DiskHistory {
    directory: PathBuf,
}

impl DiskHistory {
    pub fn new(directory: impl Into<PathBuf>) -> Result<Self, HistoryError> {
        let directory = directory.into();
        fs::create_dir_all(&directory)?;
        Ok(Self { directory })
    }

    fn snapshot_path(&self, tick: Tick) -> PathBuf {
        self.directory.join(format!("{tick}.json"))
    }
}

impl HistoryStore for DiskHistory {
    fn reset(&mut self) -> Result<(), HistoryError> {
        fs::create_dir_all(&self.directory)?;
        for entry in fs::read_dir(&self.directory)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|value| value.to_str()) == Some("json") {
                fs::remove_file(path)?;
            }
        }
        Ok(())
    }

    fn record(&mut self, world: &World) -> Result<(), HistoryError> {
        fs::create_dir_all(&self.directory)?;
        let path = self.snapshot_path(world.tick);
        let temporary = path.with_extension("json.tmp");
        let data = serde_json::to_vec(world)?;
        fs::write(&temporary, data)?;
        fs::rename(temporary, path)?;
        Ok(())
    }

    fn get(&self, tick: Tick) -> Result<Option<World>, HistoryError> {
        let path = self.snapshot_path(tick);
        match fs::read(&path) {
            Ok(data) => Ok(Some(serde_json::from_slice(&data)?)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }
}

#[derive(Debug)]
pub struct SqliteHistory {
    connection: Connection,
}

impl SqliteHistory {
    pub fn new(path: impl AsRef<Path>) -> Result<Self, HistoryError> {
        let connection = Connection::open(path)?;
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS history (
                tick INTEGER PRIMARY KEY,
                state TEXT NOT NULL
            );",
        )?;
        Ok(Self { connection })
    }
}

impl HistoryStore for SqliteHistory {
    fn reset(&mut self) -> Result<(), HistoryError> {
        self.connection.execute("DELETE FROM history", [])?;
        Ok(())
    }

    fn record(&mut self, world: &World) -> Result<(), HistoryError> {
        let state = serde_json::to_string(world)?;
        self.connection.execute(
            "INSERT OR REPLACE INTO history (tick, state) VALUES (?1, ?2)",
            params![world.tick.0 as i64, state],
        )?;
        Ok(())
    }

    fn get(&self, tick: Tick) -> Result<Option<World>, HistoryError> {
        let state: Option<String> = self
            .connection
            .query_row(
                "SELECT state FROM history WHERE tick = ?1",
                params![tick.0 as i64],
                |row| row.get(0),
            )
            .optional()?;
        match state {
            Some(state) => Ok(Some(serde_json::from_str(&state)?)),
            None => Ok(None),
        }
    }
}
