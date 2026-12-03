//! Event keys (`event = true`): the DMT_KF_EVENT flag and contract.json field, the four
//! refusals, event_queue_bound and the queue and snapshot bounds, the event class frozen within
//! a major, the tinyfsm edge marker and the SDK key lists by class. The generic model has no
//! event key; each test adds `drive.state.bump` to a copy of it.

mod common;

use common::*;
use std::fs;
use std::path::Path;

/// @brief Generate the model in `model` into `gen` with `extra` flags; (success, stderr).
/// @version 1
fn run(model: &Path, gen: &Path, extra: &[&str]) -> (bool, String) {
    generate(&model.join("contract.toml"), gen, extra)
}

/// @brief The `dmt_keys` row of key ID `id` in the generated dmt_tables.c of `gen`.
/// @version 1
fn key_row(gen: &Path, id: u64) -> String {
    let c = fs::read_to_string(gen.join("dmt_tables.c")).unwrap();
    let needle = format!("{{ {id:#010X}U,");
    c.lines()
        .find(|l| l.trim_start().starts_with(&needle))
        .unwrap_or_else(|| panic!("no row for {id:#010X}"))
        .to_string()
}

/// @brief The flags field (the ninth) of a `dmt_keys` row.
/// @version 1
fn flags_of(row: &str) -> u32 {
    let field = row.split(',').nth(8).unwrap().trim();
    u32::from_str_radix(field.trim_start_matches("0x").trim_end_matches('u'), 16).unwrap()
}

#[test]
fn an_event_key_carries_the_flag_and_only_it_does() {
    let dir = unique_dir("evk_flag");
    let (model, gen) = (dir.join("model"), dir.join("gen"));
    with_event_key("v1_0", &model, BUMP, &[]);
    let (ok, stderr) = run(&model, &gen, &[]);
    assert!(ok, "{stderr}");
    run_c_check(&gen, "check_tables");
    let bump = key_json(&gen, "drive.state.bump");
    assert_eq!(bump["event"], true);
    assert_eq!(
        flags_of(&key_row(&gen, bump["id"].as_u64().unwrap())),
        0x0100
    );
    for key in contract_json(&gen)["keys"].as_array().unwrap() {
        let flag = flags_of(&key_row(&gen, key["id"].as_u64().unwrap())) & 0x0100 != 0;
        let event = key["path"] == "drive.state.bump";
        assert_eq!(
            (flag, key["event"] == true),
            (event, event),
            "{}",
            key["path"]
        );
    }
    let _ = fs::remove_dir_all(&dir);
}

/// One event key refusal: the edit of BUMP and the message, which names the key.
type Refusal = (&'static str, &'static str, &'static str);

/// Each event key refusal, one edit of BUMP each.
const REFUSALS: [Refusal; 5] = [
    (
        "type = \"uint8\"",
        "type = \"struct\"\nmax_size = 64",
        "drive.state.bump: an event key may not be a struct key",
    ),
    (
        "event = true",
        "event = true\npersistence = \"durable\"",
        "drive.state.bump: an event key may not persist",
    ),
    (
        "event = true",
        "event = true\nsurvives_reset = true",
        "drive.state.bump: an event key may not persist",
    ),
    (
        "write_rate = \"1000/s\"\n",
        "",
        "drive.state.bump: an event key needs a write_rate",
    ),
    (
        "event = true",
        "event = true\ndefault = 1",
        "drive.state.bump: an event key has no stored value, so no default",
    ),
];

#[test]
fn each_event_key_refusal_names_the_key_and_writes_nothing() {
    let dir = unique_dir("evk_refusals");
    for (n, (from, to, expected)) in REFUSALS.iter().enumerate() {
        let bump = BUMP.replacen(from, to, 1);
        assert_ne!(bump, BUMP, "case {n} must edit the key");
        let (model, gen) = (dir.join(format!("m{n}")), dir.join(format!("g{n}")));
        with_event_key("v1_0", &model, &bump, &[]);
        let (ok, stderr) = run(&model, &gen, &[]);
        assert!(!ok, "case {n} must be refused");
        assert!(
            stderr.contains(expected),
            "expected '{expected}' in:\n{stderr}"
        );
        assert!(!gen.join("dmt_tables.c").exists(), "case {n} wrote tables");
    }
    let _ = fs::remove_dir_all(&dir);
}

/// integrator's latency budget raised to 50 s, so its bounds leave min_queue.
const SLOW_INTEGRATOR: (&str, &str, &str) = (
    "contract.toml",
    "latency_budget_ms = 50\ncaps = { inflight_fd = 4",
    "latency_budget_ms = 50000\ncaps = { inflight_fd = 4",
);

#[test]
fn the_event_queue_bound_counts_the_readable_event_keys_only() {
    // event keys: ceil(200 * 86_400_000 * 50_000 / 8.64e9) = 100_000 for integrator (50 s),
    // ceil(200 * 86_400_000 * 100 / 8.64e9) = 200 for app (100 ms); tool reads none: 0.
    // queue_bound keeps the state keys' 1409 (tests/contract_mode.rs).
    let dir = unique_dir("evk_bound");
    let (model, gen) = (dir.join("model"), dir.join("gen"));
    with_event_key("v1_0", &model, BUMP, &[SLOW_INTEGRATOR]);
    let (ok, stderr) = run(&model, &gen, &[]);
    assert!(ok, "{stderr}");
    let bounds = |name: &str| {
        let p = principal(&gen, name);
        (p["queue_bound"].clone(), p["event_queue_bound"].clone())
    };
    assert_eq!(bounds("integrator"), (1409.into(), 100_000.into()));
    assert_eq!(bounds("app"), (16.into(), 200.into()));
    assert_eq!(bounds("tool"), (16.into(), 0.into()));
    let c = fs::read_to_string(gen.join("dmt_tables.c")).unwrap();
    assert!(
        c.contains(", 0u, 100000u },"),
        "integrator's row ends with its event bound"
    );
    run_c_check(&gen, "check_tables");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn event_keys_raise_the_in_process_queue_floor_but_not_the_snapshot_floor() {
    // inproc reads bump: its event queue max(16, ceil(200 * 86_400_000 * 50 / 8.64e9)) = 100
    // entries of 1 byte raise the queue floor from 512 to 612; a snapshot holds no event.
    let dir = unique_dir("evk_floors");
    let case = |tag: &str, edit: (&'static str, &'static str, &'static str)| {
        let (model, gen) = (dir.join(format!("m_{tag}")), dir.join(format!("g_{tag}")));
        with_event_key("v1_0", &model, BUMP, &[edit]);
        run(&model, &gen, &[])
    };
    let queue = |bytes: &'static str| ("contract.toml", "inproc_queue_bytes = 8192", bytes);
    let (ok, stderr) = case("q611", queue("inproc_queue_bytes = 611"));
    assert!(
        !ok && stderr.contains("inproc_queue_bytes 611 is below its lower bound 612"),
        "{stderr}"
    );
    let (ok, stderr) = case("q612", queue("inproc_queue_bytes = 612"));
    assert!(ok, "{stderr}");
    let snapshot = (
        "contract.toml",
        "inproc_snapshot_bytes = 4096",
        "inproc_snapshot_bytes = 68",
    );
    let (ok, stderr) = case("s68", snapshot);
    assert!(ok, "a snapshot floor of 68 still holds:\n{stderr}");
    let _ = fs::remove_dir_all(&dir);
}

/// `drive.state.speed` made an event key (it has a write rate and no default).
const SPEED_EVENT: (&str, &str, &str) = (
    "ns/drive.toml",
    "id = \"speed\"\nkey_index = 0",
    "id = \"speed\"\nevent = true\nkey_index = 0",
);

#[test]
fn a_key_may_not_change_its_event_class_in_a_minor() {
    let dir = unique_dir("evk_previous");
    let (state, event) = (dir.join("state"), dir.join("event"));
    edited_copy("v1_0", &event, &[SPEED_EVENT]);
    copy_dir(&model("v1_0"), &state);
    let (state_out, event_out) = (dir.join("state_out"), dir.join("event_out"));
    for (m, out) in [(&state, &state_out), (&event, &event_out)] {
        let (ok, stderr) = run(m, out, &[]);
        assert!(ok, "{stderr}");
    }
    refused_against(
        &event.join("contract.toml"),
        &state_out,
        "drive.state.speed: a state key became an event key in a minor",
    );
    refused_against(
        &state.join("contract.toml"),
        &event_out,
        "drive.state.speed: an event key became a state key in a minor",
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_major_may_change_a_key_s_event_class() {
    let dir = unique_dir("evk_major");
    let (prev, cur) = (dir.join("prev"), dir.join("cur"));
    generate_ok("v1_1", &prev, &[]);
    let model = dir.join("model");
    edited_copy(
        "v2_0",
        &model,
        &[(
            "ns/drive.toml",
            "id = \"velocity\"\nkey_index = 5",
            "id = \"velocity\"\nevent = true\nkey_index = 5",
        )],
    );
    let previous = prev.join("contract.json");
    let (ok, stderr) = run(
        &model,
        &cur,
        &["--previous-contract", previous.to_str().unwrap()],
    );
    assert!(ok, "{stderr}");
    assert_eq!(key_json(&cur, "drive.state.velocity")["event"], true);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_contract_json_without_event_fields_reads_as_state() {
    let dir = unique_dir("evk_old_json");
    let base = dir.join("base");
    generate_ok("v1_0", &base, &[]);
    let path = base.join("contract.json");
    let stripped = fs::read_to_string(&path)
        .unwrap()
        .replace("\"event\": false,", "")
        .replace("\"event\":false,", "");
    assert!(!stripped.contains("\"event\""), "every event field removed");
    fs::write(&path, stripped).unwrap();
    let out = dir.join("out");
    let previous = path.to_str().unwrap();
    let (ok, stderr) = generate(
        &model("v1_0").join("contract.toml"),
        &out,
        &["--previous-contract", previous],
    );
    assert!(ok, "{stderr}");
    let _ = fs::remove_dir_all(&dir);
}
