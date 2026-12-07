use std::path::PathBuf;

use thiserror::Error;

use crate::model::{Location, Tick, VesselId};

#[derive(Debug, Error)]
pub enum HistoryError {
    #[error("history path is required for the {0} backend")]
    MissingPath(&'static str),
    #[error("history I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("history serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("sqlite history error: {0}")]
    Sqlite(#[from] rusqlite::Error),
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("failed to read config {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("failed to parse config {path}: {source}")]
    Parse {
        path: PathBuf,
        source: toml::de::Error,
    },
    #[error("history configuration error: {0}")]
    History(#[from] HistoryError),
}

#[derive(Debug, Error)]
pub enum DomainError {
    #[error("init must be the first command")]
    NotInitialized,
    #[error("already initialized")]
    AlreadyInitialized,
    #[error("invalid JSON: {0}")]
    InvalidJson(String),
    #[error("invalid parameters: {0}")]
    InvalidParams(String),
    #[error("unknown command: {0}")]
    UnknownCommand(String),
    #[error("unknown vessel: {0}")]
    UnknownVessel(VesselId),
    #[error("vessel {0} is not idle")]
    VesselNotIdle(VesselId),
    #[error("vessel {0} is not docked")]
    VesselNotDocked(VesselId),
    #[error("vessel {0} is already at location {1}")]
    AlreadyAtLocation(VesselId, Location),
    #[error("{field} must be non-negative")]
    NegativeIndex { field: String },
    #[error("{field} {value} is out of range (0..{limit})")]
    OutOfRange {
        field: String,
        value: usize,
        limit: usize,
    },
    #[error("duplicate vessel id: {0}")]
    DuplicateVessel(VesselId),
    #[error("travel_times must be a non-empty N x N matrix")]
    EmptyTravelTimes,
    #[error("travel_times row {row} has {actual} entries, expected {expected}")]
    TravelTimesRow {
        row: usize,
        actual: usize,
        expected: usize,
    },
    #[error("travel_times[{from}][{to}] must be non-negative")]
    TravelTimesNegative { from: usize, to: usize },
    #[error("travel_times[{from}][{to}] must be 0")]
    TravelTimesDiagonal { from: usize, to: usize },
    #[error("travel_times[{from}][{to}] must be positive")]
    TravelTimesZero { from: usize, to: usize },
    #[error("init requires dock_throughput")]
    MissingDockThroughput,
    #[error("dock_throughput must have {0} entries")]
    ThroughputLength(usize),
    #[error("dock_throughput[{0}] must be positive")]
    InvalidThroughput(usize),
    #[error("cargo_manifest[{index}].quantity must be positive")]
    InvalidManifestQuantity { index: usize },
    #[error("cargo quantity overflow for destination {destination}")]
    QuantityOverflow { destination: Location },
    #[error("cargo with destination {destination} is missing")]
    CargoMissing { destination: Location },
    #[error("dock at location {location} has no cargo with destination {destination}")]
    NoDockCargo {
        location: Location,
        destination: Location,
    },
    #[error("vessel {vessel} has no cargo with destination {destination}")]
    NoVesselCargo {
        vessel: VesselId,
        destination: Location,
    },
    #[error("transfer of {attempted} operations exceeds dock throughput of {limit} at location {location}")]
    Throughput {
        attempted: u64,
        limit: u64,
        location: Location,
    },
    #[error("operation count overflow")]
    OperationOverflow,
    #[error("tick {tick} is in the future (current tick: {current})")]
    FutureTick { tick: Tick, current: Tick },
    #[error("tick {tick} is invalid (must be between 0 and {current})")]
    InvalidTick { tick: i64, current: Tick },
    #[error("tick {0} is unavailable")]
    TickUnavailable(Tick),
    #[error("tick overflow")]
    TickOverflow,
    #[error("history error: {0}")]
    History(#[from] HistoryError),
}
