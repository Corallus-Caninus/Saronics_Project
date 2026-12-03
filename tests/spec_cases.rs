use fleet_sim::Engine;
use serde_json::{json, Value};

const INIT: &str = r#"{"command":"init","parameters":{"travel_times":[[0,4,7],[4,0,3],[7,3,0]],"dock_throughput":[2,4,1],"vessels":[{"id":"v1","location":0},{"id":"v2","location":2}]}}"#;
const INIT2: &str = r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1,1],"vessels":[{"id":"v1","location":0}]}}"#;
const TICK: &str = r#"{"command":"tick","parameters":{}}"#;

fn run(lines: &[&str]) -> Vec<Value> {
    let mut engine = Engine::new();
    lines
        .iter()
        .map(|line| serde_json::to_value(engine.handle_line(line)).unwrap())
        .collect()
}

fn ok(response: &Value) -> &Value {
    assert_eq!(response["status"], "ok", "expected ok response: {response}");
    &response["payload"]
}

fn error(response: &Value) -> &str {
    assert_eq!(
        response["status"], "error",
        "expected error response: {response}"
    );
    response["payload"]["message"].as_str().unwrap()
}

#[test]
fn init_rejects_every_invalid_parameter_shape() {
    let cases = [
        (
            r#"{"command":"init","parameters":{"travel_times":[],"dock_throughput":[],"vessels":[]}}"#,
            "travel_times must be a non-empty N x N matrix",
        ),
        (
            r#"{"command":"init","parameters":{"travel_times":[[0,1],[1]],"dock_throughput":[1,1],"vessels":[]}}"#,
            "travel_times row 1 has 1 entries, expected 2",
        ),
        (
            r#"{"command":"init","parameters":{"travel_times":[[1,1],[1,0]],"dock_throughput":[1,1],"vessels":[]}}"#,
            "travel_times[0][0] must be 0",
        ),
        (
            r#"{"command":"init","parameters":{"travel_times":[[0,0],[1,0]],"dock_throughput":[1,1],"vessels":[]}}"#,
            "travel_times[0][1] must be positive",
        ),
        (
            r#"{"command":"init","parameters":{"travel_times":[[0,-1],[1,0]],"dock_throughput":[1,1],"vessels":[]}}"#,
            "travel_times[0][1] must be non-negative",
        ),
        (
            r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"vessels":[]}}"#,
            "init requires dock_throughput",
        ),
        (
            r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1],"vessels":[]}}"#,
            "dock_throughput must have 2 entries",
        ),
        (
            r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1,0],"vessels":[]}}"#,
            "dock_throughput[1] must be positive",
        ),
        (
            r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[-1,1],"vessels":[]}}"#,
            "dock_throughput[0] must be positive",
        ),
        (
            r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1,1],"vessels":[{"id":"v1","location":0},{"id":"v1","location":1}]}}"#,
            "duplicate vessel id: v1",
        ),
        (
            r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1,1],"vessels":[{"id":"v1","location":-1}]}}"#,
            "vessel v1 location must be non-negative",
        ),
        (
            r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1,1],"vessels":[{"id":"v1","location":2}]}}"#,
            "vessel v1 location 2 is out of range (0..2)",
        ),
        (
            r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1,1],"vessels":[],"cargo_manifest":[{"location":2,"destination":0,"quantity":1}]}}"#,
            "cargo_manifest[0].location 2 is out of range (0..2)",
        ),
        (
            r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1,1],"vessels":[],"cargo_manifest":[{"location":0,"destination":2,"quantity":1}]}}"#,
            "cargo_manifest[0].destination 2 is out of range (0..2)",
        ),
        (
            r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1,1],"vessels":[],"cargo_manifest":[{"location":0,"destination":1,"quantity":0}]}}"#,
            "cargo_manifest[0].quantity must be positive",
        ),
        (
            r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1,1],"vessels":[],"cargo_manifest":[{"location":0,"destination":1,"quantity":-1}]}}"#,
            "cargo_manifest[0].quantity must be positive",
        ),
    ];

    for (line, expected) in cases {
        let responses = run(&[line]);
        assert_eq!(error(&responses[0]), expected, "case: {line}");
    }

    let responses = run(&[
        r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[0,1],"vessels":[]}}"#,
        r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1,1],"vessels":[]}}"#,
    ]);
    assert_eq!(error(&responses[0]), "dock_throughput[0] must be positive");
    assert_eq!(ok(&responses[1])["tick"], 0);
}

#[test]
fn init_merges_duplicate_manifests_and_rejects_second_init() {
    let responses = run(&[INIT]);
    assert_eq!(ok(&responses[0])["cargo"], json!([]));
    assert_eq!(
        ok(&responses[0])["vessels"]["v1"],
        json!({"state": "idle", "location": 0, "cargo": []})
    );

    let init = r#"{"command":"init","parameters":{"travel_times":[[0,1,1],[1,0,1],[1,1,0]],"dock_throughput":[1,1,1],"vessels":[{"id":"v1","location":0},{"id":"v2","location":2}],"cargo_manifest":[{"location":0,"destination":1,"quantity":1},{"location":0,"destination":1,"quantity":2},{"location":1,"destination":2,"quantity":1}]}}"#;
    let responses = run(&[init, init]);

    assert_eq!(ok(&responses[0])["tick"], 0);
    assert_eq!(
        ok(&responses[0])["vessels"]["v1"],
        json!({"state": "idle", "location": 0, "cargo": []})
    );
    assert_eq!(
        ok(&responses[0])["vessels"]["v2"],
        json!({"state": "idle", "location": 2, "cargo": []})
    );
    assert_eq!(
        ok(&responses[0])["cargo"],
        json!([
            {"location": 0, "destination": 1, "quantity": 3},
            {"location": 1, "destination": 2, "quantity": 1}
        ])
    );
    assert_eq!(error(&responses[1]), "already initialized");
}

#[test]
fn base_tick_arrival_and_destination_rules() {
    let responses = run(&[
        TICK,
        INIT,
        r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":2}}"#,
        r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":1}}"#,
        TICK,
        r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":2}}"#,
        TICK,
        TICK,
        TICK,
        r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":1}}"#,
        r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":3}}"#,
        r#"{"command":"set_destination","parameters":{"vessel_id":"nope","destination":1}}"#,
        r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":2}}"#,
        r#"{"command":"get_state","parameters":{}}"#,
        r#"{"command":"get_state_at","parameters":{"tick":4}}"#,
    ]);

    assert_eq!(error(&responses[0]), "init must be the first command");
    assert_eq!(ok(&responses[1])["tick"], 0);
    assert_eq!(
        ok(&responses[2])["vessels"]["v1"],
        json!({"state": "transit", "from": 0, "to": 2, "arrives_at_tick": 7, "cargo": []})
    );
    assert_eq!(
        ok(&responses[3])["vessels"]["v1"],
        json!({"state": "transit", "from": 0, "to": 1, "arrives_at_tick": 4, "cargo": []})
    );
    assert_eq!(ok(&responses[4])["tick"], 1);
    assert_eq!(
        ok(&responses[4])["vessels"]["v1"],
        json!({"state": "transit", "from": 0, "to": 1, "arrives_at_tick": 4, "cargo": []})
    );
    assert_eq!(error(&responses[5]), "vessel v1 is not idle");
    assert_eq!(ok(&responses[6])["tick"], 2);
    assert_eq!(ok(&responses[7])["tick"], 3);
    assert_eq!(ok(&responses[8])["tick"], 4);
    assert_eq!(
        ok(&responses[8])["vessels"]["v1"],
        json!({"state": "idle", "location": 1, "cargo": []})
    );
    assert_eq!(error(&responses[9]), "vessel v1 is already at location 1");
    assert_eq!(
        error(&responses[10]),
        "destination 3 is out of range (0..3)"
    );
    assert_eq!(error(&responses[11]), "unknown vessel: nope");
    assert_eq!(
        ok(&responses[12])["vessels"]["v1"],
        json!({"state": "transit", "from": 1, "to": 2, "arrives_at_tick": 7, "cargo": []})
    );
    assert_eq!(
        ok(&responses[13])["vessels"]["v1"],
        json!({"state": "transit", "from": 1, "to": 2, "arrives_at_tick": 7, "cargo": []})
    );
    assert_eq!(
        ok(&responses[14])["vessels"]["v1"],
        json!({"state": "idle", "location": 1, "cargo": []})
    );
}

#[test]
fn cargo_and_dock_example_lifecycle() {
    let mut lines = vec![
        INIT,
        r#"{"command":"tick","parameters":{"cargo_manifest":[{"location":0,"destination":2,"quantity":1},{"location":0,"destination":1,"quantity":1}]}}"#,
        r#"{"command":"dock","parameters":{"vessel_id":"v1"}}"#,
        TICK,
        r#"{"command":"load","parameters":{"vessel_id":"v1","destination":2}}"#,
        r#"{"command":"load","parameters":{"vessel_id":"v1","destination":1}}"#,
        TICK,
        r#"{"command":"undock","parameters":{"vessel_id":"v1"}}"#,
        TICK,
        r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":2}}"#,
    ];
    lines.extend([TICK; 7]);
    lines.extend([
        r#"{"command":"dock","parameters":{"vessel_id":"v1"}}"#,
        TICK,
        r#"{"command":"unload","parameters":{"vessel_id":"v1","destination":2}}"#,
        TICK,
        r#"{"command":"undock","parameters":{"vessel_id":"v1"}}"#,
        TICK,
    ]);

    let responses = run(&lines);

    assert_eq!(ok(&responses[1])["tick"], 1);
    assert_eq!(
        ok(&responses[1])["cargo"],
        json!([
            {"location": 0, "destination": 2, "quantity": 1},
            {"location": 0, "destination": 1, "quantity": 1}
        ])
    );
    assert_eq!(
        ok(&responses[2])["vessels"]["v1"],
        json!({"state": "docked", "location": 0, "cargo": []})
    );
    assert_eq!(ok(&responses[3])["tick"], 2);
    assert_eq!(
        ok(&responses[4])["vessels"]["v1"]["cargo"],
        json!([{"destination": 2, "quantity": 1}])
    );
    assert_eq!(
        ok(&responses[4])["cargo"],
        json!([{"location": 0, "destination": 1, "quantity": 1}])
    );
    assert_eq!(
        ok(&responses[5])["vessels"]["v1"]["cargo"],
        json!([
            {"destination": 2, "quantity": 1},
            {"destination": 1, "quantity": 1}
        ])
    );
    assert_eq!(ok(&responses[5])["cargo"], json!([]));
    assert_eq!(
        ok(&responses[7])["vessels"]["v1"],
        json!({"state": "idle", "location": 0, "cargo": [
            {"destination": 2, "quantity": 1},
            {"destination": 1, "quantity": 1}
        ]})
    );
    assert_eq!(ok(&responses[8])["tick"], 4);
    assert_eq!(
        ok(&responses[9])["vessels"]["v1"],
        json!({"state": "transit", "from": 0, "to": 2, "arrives_at_tick": 11, "cargo": [
            {"destination": 2, "quantity": 1},
            {"destination": 1, "quantity": 1}
        ]})
    );
    assert_eq!(ok(&responses[16])["tick"], 11);
    assert_eq!(
        ok(&responses[16])["vessels"]["v1"],
        json!({"state": "idle", "location": 2, "cargo": [
            {"destination": 2, "quantity": 1},
            {"destination": 1, "quantity": 1}
        ]})
    );
    assert_eq!(ok(&responses[18])["tick"], 12);
    assert_eq!(
        ok(&responses[19])["vessels"]["v1"],
        json!({"state": "docked", "location": 2, "cargo": [
            {"destination": 1, "quantity": 1}
        ]})
    );
    assert_eq!(ok(&responses[19])["cargo"], json!([]));
    assert_eq!(ok(&responses[20])["tick"], 13);
    assert_eq!(
        ok(&responses[21])["vessels"]["v1"],
        json!({"state": "idle", "location": 2, "cargo": [
            {"destination": 1, "quantity": 1}
        ]})
    );
    assert_eq!(ok(&responses[22])["tick"], 14);
    assert_eq!(
        ok(&responses[22])["vessels"]["v1"],
        json!({"state": "idle", "location": 2, "cargo": [
            {"destination": 1, "quantity": 1}
        ]})
    );
}

#[test]
fn dock_and_undock_gating_and_idempotence() {
    let responses = run(&[
        r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[2,1],"vessels":[{"id":"v1","location":0}],"cargo_manifest":[{"location":0,"destination":1,"quantity":1}]}}"#,
        r#"{"command":"dock","parameters":{"vessel_id":"v1"}}"#,
        r#"{"command":"dock","parameters":{"vessel_id":"v1"}}"#,
        r#"{"command":"undock","parameters":{"vessel_id":"v1"}}"#,
        r#"{"command":"load","parameters":{"vessel_id":"v1","destination":1}}"#,
        TICK,
        r#"{"command":"undock","parameters":{"vessel_id":"v1"}}"#,
        r#"{"command":"undock","parameters":{"vessel_id":"v1"}}"#,
        r#"{"command":"load","parameters":{"vessel_id":"v1","destination":1}}"#,
        r#"{"command":"dock","parameters":{"vessel_id":"v1"}}"#,
        r#"{"command":"unload","parameters":{"vessel_id":"v1","destination":1}}"#,
        r#"{"command":"swap","parameters":{"vessel_id":"v1","load_destination":1,"unload_destination":1}}"#,
        TICK,
        r#"{"command":"dock","parameters":{"vessel_id":"v1"}}"#,
        TICK,
        r#"{"command":"load","parameters":{"vessel_id":"v1","destination":1}}"#,
        r#"{"command":"undock","parameters":{"vessel_id":"v1"}}"#,
        TICK,
        r#"{"command":"load","parameters":{"vessel_id":"v1","destination":1}}"#,
    ]);

    assert_eq!(
        ok(&responses[1])["vessels"]["v1"],
        json!({"state": "docked", "location": 0, "cargo": []})
    );
    assert_eq!(
        ok(&responses[2])["vessels"]["v1"],
        json!({"state": "docked", "location": 0, "cargo": []})
    );
    assert_eq!(error(&responses[3]), "vessel v1 is not docked");
    assert_eq!(error(&responses[4]), "vessel v1 is not docked");
    assert_eq!(ok(&responses[5])["tick"], 1);
    assert_eq!(
        ok(&responses[6])["vessels"]["v1"],
        json!({"state": "idle", "location": 0, "cargo": []})
    );
    assert_eq!(
        ok(&responses[7])["vessels"]["v1"],
        json!({"state": "idle", "location": 0, "cargo": []})
    );
    assert_eq!(error(&responses[8]), "vessel v1 is not docked");
    assert_eq!(error(&responses[9]), "vessel v1 is not idle");
    assert_eq!(error(&responses[10]), "vessel v1 is not docked");
    assert_eq!(error(&responses[11]), "vessel v1 is not docked");
    assert_eq!(ok(&responses[12])["tick"], 2);
    assert_eq!(ok(&responses[13])["tick"], 2);
    assert_eq!(ok(&responses[14])["tick"], 3);
    assert_eq!(
        ok(&responses[15])["vessels"]["v1"]["cargo"],
        json!([{"destination": 1, "quantity": 1}])
    );
    assert_eq!(
        ok(&responses[16])["vessels"]["v1"],
        json!({"state": "idle", "location": 0, "cargo": [
            {"destination": 1, "quantity": 1}
        ]})
    );
    assert_eq!(ok(&responses[17])["tick"], 4);
    assert_eq!(error(&responses[18]), "vessel v1 is not docked");
}

#[test]
fn throughput_is_shared_cumulative_and_resets() {
    let responses = run(&[
        r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1,1],"vessels":[{"id":"v1","location":0},{"id":"v2","location":0}],"cargo_manifest":[{"location":0,"destination":1,"quantity":2}]}}"#,
        r#"{"command":"dock","parameters":{"vessel_id":"v1"}}"#,
        r#"{"command":"dock","parameters":{"vessel_id":"v2"}}"#,
        TICK,
        r#"{"command":"load","parameters":{"vessel_id":"v2","destination":0}}"#,
        r#"{"command":"load","parameters":{"vessel_id":"v1","destination":1}}"#,
        r#"{"command":"load","parameters":{"vessel_id":"v2","destination":1}}"#,
        r#"{"command":"get_state","parameters":{}}"#,
        TICK,
        r#"{"command":"load","parameters":{"vessel_id":"v2","destination":1}}"#,
        r#"{"command":"unload","parameters":{"vessel_id":"v1","destination":1}}"#,
        r#"{"command":"get_state","parameters":{}}"#,
        TICK,
        r#"{"command":"unload","parameters":{"vessel_id":"v1","destination":1}}"#,
        r#"{"command":"get_state","parameters":{}}"#,
    ]);

    assert_eq!(
        error(&responses[4]),
        "dock at location 0 has no cargo with destination 0"
    );
    assert_eq!(
        ok(&responses[5])["vessels"]["v1"]["cargo"],
        json!([{"destination": 1, "quantity": 1}])
    );
    assert_eq!(
        ok(&responses[5])["cargo"],
        json!([{"location": 0, "destination": 1, "quantity": 1}])
    );
    assert_eq!(
        error(&responses[6]),
        "transfer of 2 operations exceeds dock throughput of 1 at location 0"
    );
    assert_eq!(
        ok(&responses[7])["vessels"]["v1"]["cargo"],
        json!([{"destination": 1, "quantity": 1}])
    );
    assert_eq!(ok(&responses[7])["vessels"]["v2"]["cargo"], json!([]));
    assert_eq!(
        ok(&responses[7])["cargo"],
        json!([{"location": 0, "destination": 1, "quantity": 1}])
    );
    assert_eq!(ok(&responses[8])["tick"], 2);
    assert_eq!(
        ok(&responses[9])["vessels"]["v2"]["cargo"],
        json!([{"destination": 1, "quantity": 1}])
    );
    assert_eq!(ok(&responses[9])["cargo"], json!([]));
    assert_eq!(
        error(&responses[10]),
        "transfer of 2 operations exceeds dock throughput of 1 at location 0"
    );
    assert_eq!(
        ok(&responses[11])["vessels"]["v1"]["cargo"],
        json!([{"destination": 1, "quantity": 1}])
    );
    assert_eq!(
        ok(&responses[11])["vessels"]["v2"]["cargo"],
        json!([{"destination": 1, "quantity": 1}])
    );
    assert_eq!(ok(&responses[11])["cargo"], json!([]));
    assert_eq!(ok(&responses[12])["tick"], 3);
    assert_eq!(ok(&responses[13])["vessels"]["v1"]["cargo"], json!([]));
    assert_eq!(
        ok(&responses[13])["cargo"],
        json!([{"location": 0, "destination": 1, "quantity": 1}])
    );
    assert_eq!(ok(&responses[14])["vessels"]["v1"]["cargo"], json!([]));
    assert_eq!(
        ok(&responses[14])["cargo"],
        json!([{"location": 0, "destination": 1, "quantity": 1}])
    );
}

#[test]
fn throughput_is_per_dock_and_swap_counts_once() {
    let responses = run(&[
        r#"{"command":"init","parameters":{"travel_times":[[0,1,1],[1,0,1],[1,1,0]],"dock_throughput":[1,1,1],"vessels":[{"id":"v1","location":0},{"id":"v2","location":0},{"id":"v3","location":1}],"cargo_manifest":[{"location":0,"destination":1,"quantity":2},{"location":1,"destination":1,"quantity":1},{"location":1,"destination":2,"quantity":1}]}}"#,
        r#"{"command":"dock","parameters":{"vessel_id":"v1"}}"#,
        r#"{"command":"dock","parameters":{"vessel_id":"v2"}}"#,
        r#"{"command":"dock","parameters":{"vessel_id":"v3"}}"#,
        TICK,
        r#"{"command":"load","parameters":{"vessel_id":"v1","destination":1}}"#,
        r#"{"command":"load","parameters":{"vessel_id":"v2","destination":1}}"#,
        r#"{"command":"load","parameters":{"vessel_id":"v3","destination":1}}"#,
        TICK,
        r#"{"command":"swap","parameters":{"vessel_id":"v3","load_destination":2,"unload_destination":1}}"#,
        r#"{"command":"swap","parameters":{"vessel_id":"v3","load_destination":2,"unload_destination":2}}"#,
        r#"{"command":"get_state","parameters":{}}"#,
        r#"{"command":"undock","parameters":{"vessel_id":"v3"}}"#,
        TICK,
    ]);

    assert_eq!(
        ok(&responses[5])["vessels"]["v1"]["cargo"],
        json!([{"destination": 1, "quantity": 1}])
    );
    assert_eq!(
        error(&responses[6]),
        "transfer of 2 operations exceeds dock throughput of 1 at location 0"
    );
    assert_eq!(
        ok(&responses[7])["vessels"]["v3"]["cargo"],
        json!([{"destination": 1, "quantity": 1}])
    );
    assert_eq!(
        ok(&responses[7])["cargo"],
        json!([
            {"location": 0, "destination": 1, "quantity": 1},
            {"location": 1, "destination": 2, "quantity": 1}
        ])
    );
    assert_eq!(ok(&responses[8])["tick"], 2);
    assert_eq!(
        ok(&responses[9])["vessels"]["v3"],
        json!({"state": "docked", "location": 1, "cargo": [
            {"destination": 2, "quantity": 1}
        ]})
    );
    assert_eq!(
        ok(&responses[9])["cargo"],
        json!([{"location": 0, "destination": 1, "quantity": 1}])
    );
    assert_eq!(
        error(&responses[10]),
        "dock at location 1 has no cargo with destination 2"
    );
    assert_eq!(
        ok(&responses[11])["vessels"]["v3"],
        json!({"state": "docked", "location": 1, "cargo": [
            {"destination": 2, "quantity": 1}
        ]})
    );
    assert_eq!(
        ok(&responses[11])["cargo"],
        json!([{"location": 0, "destination": 1, "quantity": 1}])
    );
    assert_eq!(
        ok(&responses[12])["vessels"]["v3"],
        json!({"state": "idle", "location": 1, "cargo": [
            {"destination": 2, "quantity": 1}
        ]})
    );
    assert_eq!(ok(&responses[13])["tick"], 3);
    assert_eq!(
        ok(&responses[13])["vessels"]["v3"],
        json!({"state": "idle", "location": 1, "cargo": [
            {"destination": 2, "quantity": 1}
        ]})
    );
}

#[test]
fn load_then_unload_same_cargo_counts_two_operations() {
    let responses = run(&[
        r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1,1],"vessels":[{"id":"v1","location":0}],"cargo_manifest":[{"location":0,"destination":1,"quantity":1}]}}"#,
        r#"{"command":"dock","parameters":{"vessel_id":"v1"}}"#,
        TICK,
        r#"{"command":"load","parameters":{"vessel_id":"v1","destination":1}}"#,
        r#"{"command":"unload","parameters":{"vessel_id":"v1","destination":1}}"#,
        r#"{"command":"get_state","parameters":{}}"#,
        TICK,
        r#"{"command":"unload","parameters":{"vessel_id":"v1","destination":1}}"#,
        r#"{"command":"get_state","parameters":{}}"#,
    ]);

    assert_eq!(
        ok(&responses[3])["vessels"]["v1"]["cargo"],
        json!([{"destination": 1, "quantity": 1}])
    );
    assert_eq!(ok(&responses[3])["cargo"], json!([]));
    assert_eq!(
        error(&responses[4]),
        "transfer of 2 operations exceeds dock throughput of 1 at location 0"
    );
    assert_eq!(
        ok(&responses[5])["vessels"]["v1"]["cargo"],
        json!([{"destination": 1, "quantity": 1}])
    );
    assert_eq!(ok(&responses[5])["cargo"], json!([]));
    assert_eq!(ok(&responses[6])["tick"], 2);
    assert_eq!(ok(&responses[7])["vessels"]["v1"]["cargo"], json!([]));
    assert_eq!(
        ok(&responses[7])["cargo"],
        json!([{"location": 0, "destination": 1, "quantity": 1}])
    );
    assert_eq!(ok(&responses[8])["vessels"]["v1"]["cargo"], json!([]));
    assert_eq!(
        ok(&responses[8])["cargo"],
        json!([{"location": 0, "destination": 1, "quantity": 1}])
    );
}

#[test]
fn all_commands_validate_parameters_and_identity() {
    let responses = run(&[
        INIT2,
        r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":-1}}"#,
        r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":2}}"#,
        r#"{"command":"set_destination","parameters":{"vessel_id":"nope","destination":0}}"#,
        r#"{"command":"load","parameters":{"vessel_id":"v1","destination":-1}}"#,
        r#"{"command":"load","parameters":{"vessel_id":"v1","destination":2}}"#,
        r#"{"command":"load","parameters":{"vessel_id":"nope","destination":0}}"#,
        r#"{"command":"unload","parameters":{"vessel_id":"v1","destination":-1}}"#,
        r#"{"command":"unload","parameters":{"vessel_id":"v1","destination":2}}"#,
        r#"{"command":"unload","parameters":{"vessel_id":"nope","destination":0}}"#,
        r#"{"command":"swap","parameters":{"vessel_id":"v1","load_destination":-1,"unload_destination":0}}"#,
        r#"{"command":"swap","parameters":{"vessel_id":"v1","load_destination":2,"unload_destination":0}}"#,
        r#"{"command":"swap","parameters":{"vessel_id":"v1","load_destination":0,"unload_destination":-1}}"#,
        r#"{"command":"swap","parameters":{"vessel_id":"v1","load_destination":0,"unload_destination":2}}"#,
        r#"{"command":"swap","parameters":{"vessel_id":"nope","load_destination":0,"unload_destination":0}}"#,
        r#"{"command":"dock","parameters":{"vessel_id":"nope"}}"#,
        r#"{"command":"undock","parameters":{"vessel_id":"nope"}}"#,
        r#"{"command":"load","parameters":{"vessel_id":"v1"}}"#,
    ]);

    assert_eq!(error(&responses[1]), "destination must be non-negative");
    assert_eq!(error(&responses[2]), "destination 2 is out of range (0..2)");
    assert_eq!(error(&responses[3]), "unknown vessel: nope");
    assert_eq!(error(&responses[4]), "destination must be non-negative");
    assert_eq!(error(&responses[5]), "destination 2 is out of range (0..2)");
    assert_eq!(error(&responses[6]), "unknown vessel: nope");
    assert_eq!(error(&responses[7]), "destination must be non-negative");
    assert_eq!(error(&responses[8]), "destination 2 is out of range (0..2)");
    assert_eq!(error(&responses[9]), "unknown vessel: nope");
    assert_eq!(
        error(&responses[10]),
        "load_destination must be non-negative"
    );
    assert_eq!(
        error(&responses[11]),
        "load_destination 2 is out of range (0..2)"
    );
    assert_eq!(
        error(&responses[12]),
        "unload_destination must be non-negative"
    );
    assert_eq!(
        error(&responses[13]),
        "unload_destination 2 is out of range (0..2)"
    );
    assert_eq!(error(&responses[14]), "unknown vessel: nope");
    assert_eq!(error(&responses[15]), "unknown vessel: nope");
    assert_eq!(error(&responses[16]), "unknown vessel: nope");
    assert!(error(&responses[17]).starts_with("invalid parameters:"));
}

#[test]
fn tick_manifest_is_atomic_and_history_only_commits() {
    let responses = run(&[
        INIT2,
        r#"{"command":"tick","parameters":{"cargo_manifest":[{"location":2,"destination":0,"quantity":1}]}}"#,
        r#"{"command":"get_state","parameters":{}}"#,
        r#"{"command":"get_state_at","parameters":{"tick":0}}"#,
        r#"{"command":"tick","parameters":{"cargo_manifest":[{"location":0,"destination":1,"quantity":1},{"location":0,"destination":1,"quantity":2},{"location":1,"destination":0,"quantity":1}]}}"#,
        r#"{"command":"get_state_at","parameters":{"tick":1}}"#,
        r#"{"command":"get_state_at","parameters":{"tick":2}}"#,
        r#"{"command":"get_state_at","parameters":{"tick":-1}}"#,
    ]);

    assert_eq!(
        error(&responses[1]),
        "cargo_manifest[0].location 2 is out of range (0..2)"
    );
    assert_eq!(ok(&responses[2])["tick"], 0);
    assert_eq!(ok(&responses[2])["cargo"], json!([]));
    assert_eq!(ok(&responses[3])["tick"], 0);
    assert_eq!(ok(&responses[3])["cargo"], json!([]));
    assert_eq!(ok(&responses[4])["tick"], 1);
    assert_eq!(
        ok(&responses[4])["cargo"],
        json!([
            {"location": 0, "destination": 1, "quantity": 3},
            {"location": 1, "destination": 0, "quantity": 1}
        ])
    );
    assert_eq!(
        ok(&responses[5])["cargo"],
        json!([
            {"location": 0, "destination": 1, "quantity": 3},
            {"location": 1, "destination": 0, "quantity": 1}
        ])
    );
    assert_eq!(
        error(&responses[6]),
        "tick 2 is in the future (current tick: 1)"
    );
    assert_eq!(
        error(&responses[7]),
        "tick -1 is invalid (must be between 0 and 1)"
    );
}
