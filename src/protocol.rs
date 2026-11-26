use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;

use crate::model::WorldView;

#[derive(Deserialize)]
pub struct Request {
    pub command: String,
    #[serde(default)]
    pub parameters: Value,
}

#[derive(Serialize)]
#[serde(tag = "status", content = "payload", rename_all = "lowercase")]
pub enum Response {
    Ok(WorldView),
    Error(ErrorPayload),
}

impl Response {
    pub fn error(message: impl Into<String>) -> Self {
        Response::Error(ErrorPayload {
            message: message.into(),
        })
    }
}

#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct ErrorPayload {
    pub message: String,
}

#[derive(Deserialize)]
pub struct InitParams {
    pub travel_times: Vec<Vec<i64>>,
    pub dock_throughput: Option<Vec<i64>>,
    pub vessels: Vec<InitVessel>,
    #[serde(default)]
    pub cargo_manifest: Option<Vec<ManifestEntry>>,
}

#[derive(Deserialize)]
pub struct InitVessel {
    pub id: String,
    pub location: i64,
}

#[derive(Deserialize)]
pub struct ManifestEntry {
    pub location: i64,
    pub destination: i64,
    pub quantity: i64,
}

#[derive(Deserialize, Default)]
pub struct TickParams {
    #[serde(default)]
    pub cargo_manifest: Option<Vec<ManifestEntry>>,
}

#[derive(Deserialize)]
pub struct SetDestinationParams {
    pub vessel_id: String,
    pub destination: i64,
}

#[derive(Deserialize)]
pub struct VesselParams {
    pub vessel_id: String,
}

#[derive(Deserialize)]
pub struct LoadParams {
    pub vessel_id: String,
    pub destination: i64,
}

#[derive(Deserialize)]
pub struct SwapParams {
    pub vessel_id: String,
    pub load_destination: i64,
    pub unload_destination: i64,
}

#[derive(Deserialize)]
pub struct GetStateAtParams {
    pub tick: i64,
}

pub fn parse_params<T: DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|error| format!("invalid parameters: {error}"))
}

pub fn parse_params_or_default<T: DeserializeOwned + Default>(value: Value) -> Result<T, String> {
    if value.is_null() {
        Ok(T::default())
    } else {
        parse_params(value)
    }
}
