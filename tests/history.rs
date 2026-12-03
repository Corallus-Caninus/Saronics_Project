use std::collections::BTreeMap;
use std::io::Cursor;

use fleet_sim::config::{Config, HistoryBackend};
use fleet_sim::history::{DiskHistory, HistoryStore, MemoryHistory, SqliteHistory};
use fleet_sim::model::{Tick, World};
use fleet_sim::Engine;
use serde_json::Value;
use tempfile::tempdir;

const INIT: &str = r#"{"command":"init","parameters":{"travel_times":[[0,4,7],[4,0,3],[7,3,0]],"dock_throughput":[2,4,1],"vessels":[{"id":"v1","location":0},{"id":"v2","location":2}]}}"#;
const TICK: &str = r#"{"command":"tick","parameters":{}}"#;

fn run_lines(engine: &mut Engine, lines: &[&str]) -> Vec<Value> {
    lines
        .iter()
        .map(|line| serde_json::to_value(engine.handle_line(line)).unwrap())
        .collect()
}

fn empty_world(tick: Tick) -> World {
    World {
        tick,
        vessels: BTreeMap::new(),
        docks: BTreeMap::new(),
    }
}

#[test]
fn memory_history_is_the_default() {
    let mut engine = Engine::new();
    let responses = run_lines(
        &mut engine,
        &[
            INIT,
            TICK,
            r#"{"command":"get_state_at","parameters":{"tick":0}}"#,
        ],
    );

    assert_eq!(responses[2]["status"], "ok");
    assert_eq!(responses[2]["payload"]["tick"], 0);
}

#[test]
fn disk_history_records_and_reopens() {
    let directory = tempdir().unwrap();
    let world = empty_world(Tick(7));

    {
        let mut history = DiskHistory::new(directory.path()).unwrap();
        history.reset().unwrap();
        history.record(&world).unwrap();
    }

    let history = DiskHistory::new(directory.path()).unwrap();
    assert_eq!(history.get(Tick(7)).unwrap(), Some(world));
    assert_eq!(history.get(Tick(8)).unwrap(), None);
}

#[test]
fn sqlite_history_records_and_reopens() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("history.sqlite");
    let world = empty_world(Tick(9));

    {
        let mut history = SqliteHistory::new(&path).unwrap();
        history.reset().unwrap();
        history.record(&world).unwrap();
    }

    let history = SqliteHistory::new(&path).unwrap();
    assert_eq!(history.get(Tick(9)).unwrap(), Some(world));
    assert_eq!(history.get(Tick(10)).unwrap(), None);
}

#[test]
fn memory_history_records_via_engine() {
    let mut history = MemoryHistory::new();
    history.record(&empty_world(Tick(3))).unwrap();
    assert_eq!(history.get(Tick(3)).unwrap(), Some(empty_world(Tick(3))));
}

#[test]
fn engine_works_with_disk_history() {
    let directory = tempdir().unwrap();
    let history = DiskHistory::new(directory.path()).unwrap();
    let mut engine = Engine::with_history(Box::new(history));

    let responses = run_lines(
        &mut engine,
        &[
            INIT,
            TICK,
            r#"{"command":"get_state_at","parameters":{"tick":0}}"#,
            r#"{"command":"get_state_at","parameters":{"tick":1}}"#,
        ],
    );

    assert_eq!(responses[2]["status"], "ok");
    assert_eq!(responses[2]["payload"]["tick"], 0);
    assert_eq!(responses[3]["status"], "ok");
    assert_eq!(responses[3]["payload"]["tick"], 1);
}

#[test]
fn engine_works_with_sqlite_history() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("history.sqlite");
    let history = SqliteHistory::new(&path).unwrap();
    let mut engine = Engine::with_history(Box::new(history));

    let responses = run_lines(
        &mut engine,
        &[
            INIT,
            TICK,
            r#"{"command":"get_state_at","parameters":{"tick":1}}"#,
        ],
    );

    assert_eq!(responses[2]["status"], "ok");
    assert_eq!(responses[2]["payload"]["tick"], 1);
}

#[test]
fn config_parses_all_backends() {
    let memory = Config::from_toml_str("[history]\nbackend = \"memory\"\n").unwrap();
    assert_eq!(memory.history.backend, HistoryBackend::Memory);

    let disk = Config::from_toml_str("[history]\nbackend = \"disk\"\npath = \"state\"\n").unwrap();
    assert_eq!(disk.history.backend, HistoryBackend::Disk);
    assert_eq!(
        disk.history.path.as_deref(),
        Some(std::path::Path::new("state"))
    );

    let sqlite =
        Config::from_toml_str("[history]\nbackend = \"sqlite\"\npath = \"state.sqlite\"\n")
            .unwrap();
    assert_eq!(sqlite.history.backend, HistoryBackend::Sqlite);
}

#[test]
fn config_rejects_missing_backend_paths() {
    let disk = Config::from_toml_str("[history]\nbackend = \"disk\"\n").unwrap();
    assert!(disk.history.build(std::path::Path::new(".")).is_err());

    let sqlite = Config::from_toml_str("[history]\nbackend = \"sqlite\"\n").unwrap();
    assert!(sqlite.history.build(std::path::Path::new(".")).is_err());
}

#[test]
fn config_loads_from_file() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("fleet-sim.toml");
    std::fs::write(
        &path,
        "[history]\nbackend = \"disk\"\npath = \"history-dir\"\n",
    )
    .unwrap();

    let config = Config::load(&path).unwrap();
    assert_eq!(config.history.backend, HistoryBackend::Disk);
}

#[test]
fn runner_skips_blank_lines_and_reports_errors() {
    let input = format!("{INIT}\n\nnot json\n{TICK}\n");
    let mut output = Vec::new();
    fleet_sim::run(Cursor::new(input), &mut output, Engine::new()).unwrap();

    let text = String::from_utf8(output).unwrap();
    let lines: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();

    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0]["status"], "ok");
    assert_eq!(lines[1]["status"], "error");
    assert!(lines[1]["payload"]["message"]
        .as_str()
        .unwrap()
        .starts_with("invalid JSON:"));
    assert_eq!(lines[2]["status"], "ok");
}
