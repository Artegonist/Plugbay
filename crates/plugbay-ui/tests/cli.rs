use serde_json::Value;
use std::process::{Command, Output};

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_plugbay"))
        .args(args)
        .output()
        .unwrap()
}

fn json(args: &[&str]) -> Value {
    let result = cli(args);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout.iter().filter(|&&c| c == 10).count(), 1);
    serde_json::from_slice(&result.stdout).unwrap()
}

#[test]
fn status_is_one_waybar_record() {
    let status = json(&["--mock", "status", "--json"]);
    assert_eq!(status["mock"], true);
    assert_eq!(
        status["devices"].as_array().unwrap().len(),
        plugbay_core::DeviceModel::CATALOG.len()
    );
    assert_eq!(status["text"], "Demo 82%");
    assert!(
        status["tooltip"]
            .as_str()
            .unwrap()
            .contains("CMF Watch Pro 2")
    );
    assert_eq!(status["devices"][0]["battery"]["case"], 64);
    assert_eq!(status["devices"][2]["battery"]["case"], 94);
    assert_eq!(status["devices"][3]["battery"]["device"], 86);
    assert!(status["devices"][1]["battery"]["case"].is_null());
}

#[test]
fn all_anc_modes_and_invalid_input() {
    for mode in ["off", "on", "transparency"] {
        assert_eq!(json(&["anc", mode, "--mock"])["devices"][0]["anc"], mode);
    }
    assert!(!cli(&["--mock", "anc", "invalid"]).status.success());
    let state = json(&["--mock", "anc", "off", "--device", "mock-ear-a"]);
    assert_eq!(state["devices"][5]["anc"], "off");
    assert_eq!(state["devices"][0]["anc"], "on");
    for id in [
        "mock-watch",
        "mock-freeclip",
        "mock-ch520",
        "mock-buds-plus",
        "unknown",
    ] {
        assert!(
            !cli(&["--mock", "anc", "off", "--device", id])
                .status
                .success()
        );
    }
}

#[test]
fn no_implicit_simulation() {
    let output = cli(&["status", "--json"]);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("--mock"));
}

#[test]
fn gadgetbridge_inspection_is_explicit_and_independent_of_bluetooth() {
    let output = cli(&["gadgetbridge", "missing-export.db", "--json"]);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("экспорта Gadgetbridge"));
    assert!(!error.contains("--mock"));
    let help = cli(&["--help"]);
    assert!(String::from_utf8_lossy(&help.stdout).contains("Экспериментально"));
}

#[test]
fn companion_json_is_inspected_without_bluetooth_or_implicit_simulation() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../mobile/apple/Tests/PlugbayBridgeCoreTests/Fixtures/snapshot-v1.json"
    );
    let before = std::fs::read(path).unwrap();
    let snapshot = json(&["companion", path, "--json"]);
    assert_eq!(snapshot["experimental"], true);
    assert_eq!(snapshot["watches"][0]["steps"]["value"], 1500);
    assert_eq!(snapshot["watches"][0]["heart_rate"]["value"], 72);
    assert!(
        snapshot["watches"][0]["source"]
            .as_str()
            .unwrap()
            .contains("Plugbay Companion")
    );
    assert_eq!(before, std::fs::read(path).unwrap());
    let missing = cli(&["companion", "missing-snapshot.json", "--json"]);
    assert!(!missing.status.success());
    assert!(missing.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&missing.stderr).contains("--mock"));
}
