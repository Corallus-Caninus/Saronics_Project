use fleet_sim::Engine;
use serde_json::{json, Value};

const INIT: &str = r#"{"command":"init","parameters":{"travel_times":[[0,4,7],[4,0,3],[7,3,0]],"dock_throughput":[2,4,1],"vessels":[{"id":"v1","location":0},{"id":"v2","location":2}]}}"#;
const TICK: &str = r#"{"command":"tick","parameters":{}}"#;

fn run(lines: &[&str]) -> Vec<Value> {
    let mut engine = Engine::new();
    lines
        .iter()
        .map(|line| serde_json::to_value(engine.handle_line(line)).unwrap())
        .collect()
}

fn payload(response: &Value) -> &Value {
    assert_eq!(response["status"], "ok", "expected ok response: {response}");
    &response["payload"]
}

fn error_message(response: &Value) -> &str {
    assert_eq!(
        response["status"], "error",
        "expected error response: {response}"
    );
    response["payload"]["message"].as_str().unwrap()
}

#[test]
fn base_example_sequence() {
    let responses = run(&[
        INIT,
        r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":2}}"#,
        r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":1}}"#,
        TICK,
        r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":2}}"#,
        TICK,
        TICK,
        TICK,
        r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":2}}"#,
    ]);

    assert_eq!(
        payload(&responses[0]),
        &json!({
            "tick": 0,
            "vessels": {
                "v1": {"state": "idle", "location": 0, "cargo": []},
                "v2": {"state": "idle", "location": 2, "cargo": []}
            },
            "cargo": []
        })
    );
    assert_eq!(
        payload(&responses[1])["vessels"]["v1"],
        json!({"state": "transit", "from": 0, "to": 2, "arrives_at_tick": 7, "cargo": []})
    );
    assert_eq!(
        payload(&responses[2])["vessels"]["v1"],
        json!({"state": "transit", "from": 0, "to": 1, "arrives_at_tick": 4, "cargo": []})
    );
    assert_eq!(
        payload(&responses[3])["vessels"]["v1"],
        json!({"state": "transit", "from": 0, "to": 1, "arrives_at_tick": 4, "cargo": []})
    );
    assert_eq!(error_message(&responses[4]), "vessel v1 is not idle");
    assert_eq!(
        payload(&responses[7])["vessels"]["v1"],
        json!({"state": "idle", "location": 1, "cargo": []})
    );
    assert_eq!(
        payload(&responses[8])["vessels"]["v1"],
        json!({"state": "transit", "from": 1, "to": 2, "arrives_at_tick": 7, "cargo": []})
    );
}

fn cargo_example_lines() -> Vec<&'static str> {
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
    ]);
    lines
}

#[test]
fn cargo_and_dock_example_sequence() {
    let responses = run(&cargo_example_lines());

    assert_eq!(payload(&responses[0])["cargo"], json!([]));
    assert_eq!(
        payload(&responses[1])["cargo"],
        json!([
            {"location": 0, "destination": 2, "quantity": 1},
            {"location": 0, "destination": 1, "quantity": 1}
        ])
    );
    assert_eq!(
        payload(&responses[1])["vessels"]["v1"],
        json!({"state": "idle", "location": 0, "cargo": []})
    );
    assert_eq!(
        payload(&responses[2])["vessels"]["v1"],
        json!({"state": "docked", "location": 0, "cargo": []})
    );
    assert_eq!(
        payload(&responses[4])["vessels"]["v1"]["cargo"],
        json!([{"destination": 2, "quantity": 1}])
    );
    assert_eq!(
        payload(&responses[4])["cargo"],
        json!([{"location": 0, "destination": 1, "quantity": 1}])
    );
    assert_eq!(
        payload(&responses[5])["vessels"]["v1"]["cargo"],
        json!([
            {"destination": 2, "quantity": 1},
            {"destination": 1, "quantity": 1}
        ])
    );
    assert_eq!(payload(&responses[5])["cargo"], json!([]));
    assert_eq!(
        payload(&responses[7])["vessels"]["v1"],
        json!({"state": "idle", "location": 0, "cargo": [
            {"destination": 2, "quantity": 1},
            {"destination": 1, "quantity": 1}
        ]})
    );
    assert_eq!(
        payload(&responses[9])["vessels"]["v1"],
        json!({"state": "transit", "from": 0, "to": 2, "arrives_at_tick": 11, "cargo": [
            {"destination": 2, "quantity": 1},
            {"destination": 1, "quantity": 1}
        ]})
    );
    assert_eq!(
        payload(&responses[16])["vessels"]["v1"],
        json!({"state": "idle", "location": 2, "cargo": [
            {"destination": 2, "quantity": 1},
            {"destination": 1, "quantity": 1}
        ]})
    );
    assert_eq!(
        payload(&responses[19])["vessels"]["v1"],
        json!({"state": "docked", "location": 2, "cargo": [
            {"destination": 1, "quantity": 1}
        ]})
    );
    assert_eq!(payload(&responses[19])["cargo"], json!([]));
}

#[test]
fn historical_queries_use_committed_state() {
    let responses = run(&[
        INIT,
        r#"{"command":"tick","parameters":{"cargo_manifest":[{"location":0,"destination":2,"quantity":1},{"location":0,"destination":1,"quantity":1}]}}"#,
        r#"{"command":"get_state_at","parameters":{"tick":0}}"#,
        r#"{"command":"get_state_at","parameters":{"tick":1}}"#,
        r#"{"command":"get_state_at","parameters":{"tick":2}}"#,
        r#"{"command":"get_state_at","parameters":{"tick":-1}}"#,
        r#"{"command":"dock","parameters":{"vessel_id":"v1"}}"#,
        TICK,
        r#"{"command":"load","parameters":{"vessel_id":"v1","destination":2}}"#,
        r#"{"command":"get_state_at","parameters":{"tick":2}}"#,
        r#"{"command":"get_state","parameters":{}}"#,
    ]);

    assert_eq!(payload(&responses[2])["cargo"], json!([]));
    assert_eq!(
        payload(&responses[3])["cargo"],
        json!([
            {"location": 0, "destination": 2, "quantity": 1},
            {"location": 0, "destination": 1, "quantity": 1}
        ])
    );
    assert_eq!(
        error_message(&responses[4]),
        "tick 2 is in the future (current tick: 1)"
    );
    assert_eq!(
        error_message(&responses[5]),
        "tick -1 is invalid (must be between 0 and 1)"
    );
    assert_eq!(payload(&responses[9])["vessels"]["v1"]["cargo"], json!([]));
    assert_eq!(
        payload(&responses[10])["vessels"]["v1"]["cargo"],
        json!([{"destination": 2, "quantity": 1}])
    );
}

#[test]
fn rejects_commands_before_init_and_double_init() {
    let responses = run(&[
        TICK,
        r#"{"command":"get_state","parameters":{}}"#,
        INIT,
        INIT,
    ]);

    assert_eq!(
        error_message(&responses[0]),
        "init must be the first command"
    );
    assert_eq!(
        error_message(&responses[1]),
        "init must be the first command"
    );
    assert_eq!(payload(&responses[2])["tick"], 0);
    assert_eq!(error_message(&responses[3]), "already initialized");
}

#[test]
fn invalid_init_does_not_consume_initialization() {
    let responses = run(&[
        r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1],"vessels":[]}}"#,
        r#"{"command":"init","parameters":{"travel_times":[[0,0],[1,0]],"dock_throughput":[1,1],"vessels":[]}}"#,
        r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1,1],"vessels":[]}}"#,
    ]);

    assert_eq!(
        error_message(&responses[0]),
        "dock_throughput must have 2 entries"
    );
    assert_eq!(
        error_message(&responses[1]),
        "travel_times[0][1] must be positive"
    );
    assert_eq!(payload(&responses[2])["tick"], 0);
}

#[test]
fn validates_init_inputs() {
    let cases = [
        r#"{"command":"init","parameters":{"travel_times":[],"dock_throughput":[],"vessels":[]}}"#,
        r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1,1],"vessels":[{"id":"v1","location":0},{"id":"v1","location":1}]}}"#,
        r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1,1],"vessels":[{"id":"v1","location":2}]}}"#,
        r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1,0],"vessels":[]}}"#,
        r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1,1],"vessels":[],"cargo_manifest":[{"location":2,"destination":0,"quantity":1}]}}"#,
        r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1,1],"vessels":[],"cargo_manifest":[{"location":0,"destination":1,"quantity":0}]}}"#,
    ];

    for case in cases {
        let responses = run(&[case]);
        assert_eq!(responses[0]["status"], "error", "case should fail: {case}");
    }
}

#[test]
fn dock_state_edge_cases() {
    let responses = run(&[
        INIT,
        r#"{"command":"dock","parameters":{"vessel_id":"v1"}}"#,
        r#"{"command":"dock","parameters":{"vessel_id":"v1"}}"#,
        r#"{"command":"undock","parameters":{"vessel_id":"v1"}}"#,
        TICK,
        r#"{"command":"undock","parameters":{"vessel_id":"v1"}}"#,
        r#"{"command":"undock","parameters":{"vessel_id":"v1"}}"#,
        r#"{"command":"dock","parameters":{"vessel_id":"v1"}}"#,
        r#"{"command":"undock","parameters":{"vessel_id":"v1"}}"#,
        r#"{"command":"load","parameters":{"vessel_id":"v1","destination":1}}"#,
    ]);

    assert_eq!(payload(&responses[1])["vessels"]["v1"]["state"], "docked");
    assert_eq!(payload(&responses[2])["vessels"]["v1"]["state"], "docked");
    assert_eq!(error_message(&responses[3]), "vessel v1 is not docked");
    assert_eq!(payload(&responses[4])["vessels"]["v1"]["state"], "docked");
    assert_eq!(payload(&responses[5])["vessels"]["v1"]["state"], "idle");
    assert_eq!(payload(&responses[6])["vessels"]["v1"]["state"], "idle");
    assert_eq!(error_message(&responses[7]), "vessel v1 is not idle");
    assert_eq!(payload(&responses[8])["vessels"]["v1"]["state"], "idle");
    assert_eq!(error_message(&responses[9]), "vessel v1 is not docked");
}

#[test]
fn load_after_undock_is_rejected_but_undock_after_load_is_allowed() {
    let responses = run(&[
        INIT,
        r#"{"command":"tick","parameters":{"cargo_manifest":[{"location":0,"destination":1,"quantity":1}]}}"#,
        r#"{"command":"dock","parameters":{"vessel_id":"v1"}}"#,
        TICK,
        r#"{"command":"load","parameters":{"vessel_id":"v1","destination":1}}"#,
        r#"{"command":"undock","parameters":{"vessel_id":"v1"}}"#,
        r#"{"command":"load","parameters":{"vessel_id":"v1","destination":1}}"#,
        TICK,
    ]);

    assert_eq!(
        payload(&responses[4])["vessels"]["v1"]["cargo"],
        json!([{"destination": 1, "quantity": 1}])
    );
    assert_eq!(payload(&responses[5])["vessels"]["v1"]["state"], "idle");
    assert_eq!(error_message(&responses[6]), "vessel v1 is not docked");
    assert_eq!(
        payload(&responses[7])["vessels"]["v1"]["cargo"],
        json!([{"destination": 1, "quantity": 1}])
    );
}

#[test]
fn destination_validation_and_same_location() {
    let responses = run(&[
        INIT,
        r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":0}}"#,
        r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":3}}"#,
        r#"{"command":"set_destination","parameters":{"vessel_id":"nope","destination":1}}"#,
        r#"{"command":"set_destination","parameters":{"vessel_id":"v1","destination":1}}"#,
    ]);

    assert_eq!(
        error_message(&responses[1]),
        "vessel v1 is already at location 0"
    );
    assert_eq!(
        error_message(&responses[2]),
        "destination 3 is out of range (0..3)"
    );
    assert_eq!(error_message(&responses[3]), "unknown vessel: nope");
    assert_eq!(payload(&responses[4])["vessels"]["v1"]["state"], "transit");
}

#[test]
fn throughput_is_shared_per_dock_and_resets_on_tick() {
    let responses = run(&[
        r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1,1],"vessels":[{"id":"v1","location":0},{"id":"v2","location":0}],"cargo_manifest":[{"location":0,"destination":1,"quantity":2}]}}"#,
        r#"{"command":"dock","parameters":{"vessel_id":"v1"}}"#,
        r#"{"command":"dock","parameters":{"vessel_id":"v2"}}"#,
        TICK,
        r#"{"command":"load","parameters":{"vessel_id":"v1","destination":1}}"#,
        r#"{"command":"load","parameters":{"vessel_id":"v2","destination":1}}"#,
        TICK,
        r#"{"command":"load","parameters":{"vessel_id":"v2","destination":1}}"#,
    ]);

    assert_eq!(
        payload(&responses[4])["cargo"],
        json!([{"location": 0, "destination": 1, "quantity": 1}])
    );
    assert_eq!(
        error_message(&responses[5]),
        "transfer of 2 operations exceeds dock throughput of 1 at location 0"
    );
    assert_eq!(
        payload(&responses[7])["vessels"]["v2"]["cargo"],
        json!([{"destination": 1, "quantity": 1}])
    );
}

#[test]
fn failed_operations_do_not_consume_throughput() {
    let responses = run(&[
        r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1,1],"vessels":[{"id":"v1","location":0}],"cargo_manifest":[{"location":0,"destination":1,"quantity":1}]}}"#,
        r#"{"command":"dock","parameters":{"vessel_id":"v1"}}"#,
        TICK,
        r#"{"command":"load","parameters":{"vessel_id":"v1","destination":0}}"#,
        r#"{"command":"load","parameters":{"vessel_id":"v1","destination":1}}"#,
    ]);

    assert!(error_message(&responses[3]).contains("has no cargo"));
    assert_eq!(
        payload(&responses[4])["vessels"]["v1"]["cargo"],
        json!([{"destination": 1, "quantity": 1}])
    );
}

#[test]
fn swap_counts_as_one_operation_and_is_atomic() {
    let responses = run(&[
        r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[1,1],"vessels":[{"id":"v1","location":0}],"cargo_manifest":[{"location":0,"destination":1,"quantity":1}]}}"#,
        r#"{"command":"dock","parameters":{"vessel_id":"v1"}}"#,
        TICK,
        r#"{"command":"load","parameters":{"vessel_id":"v1","destination":1}}"#,
        TICK,
        r#"{"command":"tick","parameters":{"cargo_manifest":[{"location":0,"destination":1,"quantity":1}]}}"#,
        r#"{"command":"swap","parameters":{"vessel_id":"v1","load_destination":1,"unload_destination":1}}"#,
        r#"{"command":"swap","parameters":{"vessel_id":"v1","load_destination":1,"unload_destination":1}}"#,
        r#"{"command":"swap","parameters":{"vessel_id":"v1","load_destination":0,"unload_destination":1}}"#,
    ]);

    assert_eq!(
        payload(&responses[6])["vessels"]["v1"]["cargo"],
        json!([{"destination": 1, "quantity": 1}])
    );
    assert_eq!(
        payload(&responses[6])["cargo"],
        json!([{"location": 0, "destination": 1, "quantity": 1}])
    );
    assert_eq!(
        error_message(&responses[7]),
        "transfer of 2 operations exceeds dock throughput of 1 at location 0"
    );
    assert_eq!(
        error_message(&responses[8]),
        "dock at location 0 has no cargo with destination 0"
    );
}

#[test]
fn delivered_cargo_is_removed_and_load_unload_counts_as_two_ops() {
    let responses = run(&[
        r#"{"command":"init","parameters":{"travel_times":[[0,1],[1,0]],"dock_throughput":[2,1],"vessels":[{"id":"v1","location":0}],"cargo_manifest":[{"location":0,"destination":0,"quantity":1}]}}"#,
        r#"{"command":"dock","parameters":{"vessel_id":"v1"}}"#,
        TICK,
        r#"{"command":"load","parameters":{"vessel_id":"v1","destination":0}}"#,
        r#"{"command":"get_state","parameters":{}}"#,
        r#"{"command":"unload","parameters":{"vessel_id":"v1","destination":0}}"#,
        r#"{"command":"unload","parameters":{"vessel_id":"v1","destination":0}}"#,
    ]);

    assert_eq!(
        payload(&responses[3])["vessels"]["v1"]["cargo"],
        json!([{"destination": 0, "quantity": 1}])
    );
    assert_eq!(payload(&responses[4])["cargo"], json!([]));
    assert_eq!(payload(&responses[5])["vessels"]["v1"]["cargo"], json!([]));
    assert_eq!(payload(&responses[5])["cargo"], json!([]));
    assert_eq!(
        error_message(&responses[6]),
        "vessel v1 has no cargo with destination 0"
    );
}

#[test]
fn malformed_and_unknown_commands_are_recoverable() {
    let responses = run(&[
        INIT,
        "not json",
        r#"{"command":"does_not_exist","parameters":{}}"#,
        r#"{"command":"tick","parameters":{}}"#,
    ]);

    assert!(responses[1]["payload"]["message"]
        .as_str()
        .unwrap()
        .starts_with("invalid JSON:"));
    assert_eq!(
        error_message(&responses[2]),
        "unknown command: does_not_exist"
    );
    assert_eq!(payload(&responses[3])["tick"], 1);
}

#[test]
fn initialization_gating_precedes_parameter_parsing() {
    let responses = run(&[
        r#"{"command":"tick","parameters":{"unexpected":true}}"#,
        r#"{"command":"does_not_exist","parameters":{}}"#,
        "not json",
        INIT,
        r#"{"command":"init","parameters":{}}"#,
        r#"{"command":"does_not_exist","parameters":{}}"#,
    ]);

    assert_eq!(
        error_message(&responses[0]),
        "init must be the first command"
    );
    assert_eq!(
        error_message(&responses[1]),
        "init must be the first command"
    );
    assert!(error_message(&responses[2]).starts_with("invalid JSON:"));
    assert_eq!(payload(&responses[3])["tick"], 0);
    assert_eq!(error_message(&responses[4]), "already initialized");
    assert_eq!(
        error_message(&responses[5]),
        "unknown command: does_not_exist"
    );
}
