//! Namespace enums: every enum a namespace declares gets its codes as
//! `DMT_E_<NAMESPACE>_<ENUM>_<VALUE>` in dmt_constants.h, as the variant resolves it, whether or
//! not a key, a command or a topic var uses it, and contract.json lists its names and codes
//! under `enums`. Nothing else generated depends on an enum nothing uses.

mod common;

use common::*;
use std::fs;
use std::path::{Path, PathBuf};

/// The drive outcome enum's last base value, the text an added enum follows.
const BUSY: &str = "busy = 2\n";

/// A payload-only enum: no key, command or var names it; sku_b renames 1 and adds 7.
const CUE: &str = "busy = 2\n\n[enums.cue.values]\nnone = 0\nbump = 1\ndocked = 4\n\n\
[enums.cue.variants.sku_b.values]\nfind_me = 1\nwifi_lost = 7\n";

/// The cue enum with `docked` renumbered from 4 to 5.
const CUE_RENUMBERED: &str = "busy = 2\n\n[enums.cue.values]\nnone = 0\nbump = 1\ndocked = 5\n\n\
[enums.cue.variants.sku_b.values]\nfind_me = 1\nwifi_lost = 7\n";

/// @brief Copy `version` into `dir/model` with the drive outcome enum's last value replaced by
/// `busy` (e.g. followed by an added enum); returns the contract path.
/// @version 1
fn model_with(dir: &Path, version: &str, busy: &str) -> PathBuf {
    let model_dir = dir.join("model");
    edited_copy(version, &model_dir, &[("ns/drive.toml", BUSY, busy)]);
    model_dir.join("contract.toml")
}

/// @brief Generate `contract` into `out` with `extra`, asserting success.
/// @version 1
fn generated(contract: &Path, out: &Path, extra: &[&str]) {
    let (ok, stderr) = generate(contract, out, extra);
    assert!(ok, "{stderr}");
}

/// @brief The `#define DMT_E_` lines of dmt_constants.h in `gen`, whitespace collapsed.
/// @version 1
fn defines(gen: &Path) -> Vec<String> {
    let h = fs::read_to_string(gen.join("dmt_constants.h")).unwrap();
    h.lines()
        .filter(|l| l.starts_with("#define DMT_E_"))
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect()
}

/// @brief The defines of `gen` that start with `prefix`.
/// @version 1
fn defines_of(gen: &Path, prefix: &str) -> Vec<String> {
    let prefix = format!("#define {prefix}");
    defines(gen)
        .into_iter()
        .filter(|d| d.starts_with(&prefix))
        .collect()
}

/// @brief Compile a use of `constant` from dmt_constants.h in `gen` as strict C11 and as C++.
/// @version 1
fn compiles_with(gen: &Path, constant: &str) {
    let src = gen.join("use_namespace_enum.c");
    let body = format!("#include \"dmt_constants.h\"\nint main(void) {{ return {constant}; }}\n");
    fs::write(&src, body).unwrap();
    let strict = ["-fsyntax-only", "-Wall", "-Wextra", "-pedantic", "-Werror"];
    let file = src.to_str().unwrap();
    compile(
        "cc",
        &[&strict[..], &["-std=c11", "-x", "c", file]].concat(),
    );
    compile("c++", &[&strict[..], &["-x", "c++", file]].concat());
}

#[test]
fn an_unused_enum_is_defined_as_its_variant_resolves_it() {
    let dir = unique_dir("ns_enum_unused");
    let contract = model_with(&dir, "v1_1", CUE);
    let (a, b) = (dir.join("sku_a"), dir.join("sku_b"));
    generated(&contract, &a, &["--variant", "sku_a"]);
    generated(&contract, &b, &["--variant", "sku_b"]);
    let on_a = [
        "#define DMT_E_DRIVE_CUE_NONE 0",
        "#define DMT_E_DRIVE_CUE_BUMP 1",
        "#define DMT_E_DRIVE_CUE_DOCKED 4",
    ];
    assert_eq!(defines_of(&a, "DMT_E_DRIVE_CUE_"), on_a);
    let on_b = [
        "#define DMT_E_DRIVE_CUE_NONE 0",
        "#define DMT_E_DRIVE_CUE_FIND_ME 1",
        "#define DMT_E_DRIVE_CUE_DOCKED 4",
        "#define DMT_E_DRIVE_CUE_WIFI_LOST 7",
    ];
    assert_eq!(defines_of(&b, "DMT_E_DRIVE_CUE_"), on_b);
    let all = defines(&a);
    let first = all.iter().position(|d| d == on_a[0]).unwrap();
    let keyed = all
        .iter()
        .rposition(|d| d.starts_with("#define DMT_E_DRIVE_COMMAND_DRIVE_"))
        .unwrap();
    assert!(first > keyed, "after the key and command constants");
    let h = fs::read_to_string(a.join("dmt_constants.h")).unwrap();
    assert!(h.contains(" * Namespace enums: "), "{h}");
    compiles_with(&a, "DMT_E_DRIVE_CUE_DOCKED");
    compiles_with(&b, "DMT_E_DRIVE_CUE_WIFI_LOST");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_key_s_enum_is_defined_under_both_names() {
    let dir = unique_dir("ns_enum_keyed");
    let gen = dir.join("gen");
    generate_ok("v1_1", &gen, &[]);
    let modes = [
        "DMT_E_DRIVE_SETTINGS_MODE_OFF 0",
        "DMT_E_DRIVE_MODE_OFF 0",
        "DMT_E_DRIVE_COMMAND_DRIVE_ACCEPTED 0",
        "DMT_E_DRIVE_DRIVE_OUTCOME_ACCEPTED 0",
    ];
    let all = defines(&gen);
    for m in modes {
        let line = format!("#define {m}");
        assert_eq!(all.iter().filter(|d| **d == line).count(), 1, "{m}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn contract_json_lists_every_declared_enum() {
    let dir = unique_dir("ns_enum_json");
    let contract = model_with(&dir, "v1_1", CUE);
    let gen = dir.join("gen");
    generated(&contract, &gen, &["--variant", "sku_b"]);
    let enums = contract_json(&gen)["enums"].clone();
    let names: Vec<&String> = enums.as_object().unwrap().keys().collect();
    let declared = [
        "core::origin",
        "drive::cue",
        "drive::drive_outcome",
        "drive::fan",
        "drive::mode",
        "drive::tone",
    ];
    assert_eq!(names, declared);
    let cue = serde_json::json!({"none": 0, "find_me": 1, "docked": 4, "wifi_lost": 7});
    assert_eq!(enums["drive::cue"], cue);
    assert_eq!(
        enums["drive::mode"],
        serde_json::json!({"off": 0, "saver": 1, "turbo": 3})
    );
    let _ = fs::remove_dir_all(&dir);
}

/// @brief The lines of `file` in `gen` without those containing `hash`.
/// @version 1
fn without(gen: &Path, file: &str, hash: &str) -> Vec<String> {
    let text = fs::read(gen.join(file)).unwrap();
    String::from_utf8_lossy(&text)
        .lines()
        .filter(|l| !l.contains(hash))
        .map(str::to_string)
        .collect()
}

/// @brief Every file generated into `gen`, relative to it, sorted.
/// @version 1
fn files(gen: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut todo = vec![gen.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                todo.push(p);
            } else {
                out.push(p.strip_prefix(gen).unwrap().to_path_buf());
            }
        }
    }
    out.sort();
    out
}

/// @brief Assert contract.json of `with` is that of `plain` plus `enums["drive::cue"]`, apart
/// from the model hash.
/// @version 1
fn json_only_adds_the_enum(plain: &Path, with: &Path) {
    let mut a = contract_json(plain);
    let mut b = contract_json(with);
    let removed = b["enums"].as_object_mut().unwrap().remove("drive::cue");
    assert!(removed.is_some());
    for doc in [&mut a, &mut b] {
        doc["model_hash"] = serde_json::Value::Null;
    }
    assert_eq!(a, b);
}

/// @brief The lines of `file` in `gen` without its model hash and without the cue constants.
/// @version 1
fn hash_and_cue_free(gen: &Path, file: &str) -> Vec<String> {
    let doc = contract_json(gen);
    let mut lines = without(gen, file, doc["model_hash"].as_str().unwrap());
    lines.retain(|l| !l.starts_with("#define DMT_E_DRIVE_CUE_"));
    lines
}

#[test]
fn an_unused_enum_changes_only_its_constants_its_entry_and_the_model_hash() {
    let dir = unique_dir("ns_enum_only");
    let (plain, with) = (dir.join("plain"), dir.join("with"));
    generated(&model_with(&dir.join("a"), "v1_1", BUSY), &plain, &[]);
    generated(&model_with(&dir.join("b"), "v1_1", CUE), &with, &[]);
    assert_eq!(files(&plain), files(&with));
    for f in files(&plain) {
        let f = f.to_str().unwrap();
        if f == "contract.json" {
            json_only_adds_the_enum(&plain, &with);
        } else {
            let (a, b) = (hash_and_cue_free(&plain, f), hash_and_cue_free(&with, f));
            assert_eq!(a, b, "{f}");
        }
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_constant_of_an_equal_enum_is_written_once() {
    // drive.settings.mode's enum declared again as drive::settings_mode: every constant equals
    // a key constant of an equal enum, so none is repeated and none is refused
    let copy = "busy = 2\n\n[enums.settings_mode.values]\noff = 0\neco = 1\n\
sport = { value = 2, wire = \"sportMode\" }\n\n[enums.settings_mode.variants.sku_b]\n\
remove = [\"sport\"]\n\n[enums.settings_mode.variants.sku_b.values]\nsaver = 1\nturbo = 3\n";
    let dir = unique_dir("ns_enum_equal");
    let gen = dir.join("gen");
    generated(&model_with(&dir, "v1_1", copy), &gen, &[]);
    let on_a = [
        "#define DMT_E_DRIVE_SETTINGS_MODE_OFF 0",
        "#define DMT_E_DRIVE_SETTINGS_MODE_ECO 1",
        "#define DMT_E_DRIVE_SETTINGS_MODE_SPORT 2",
    ];
    assert_eq!(defines_of(&gen, "DMT_E_DRIVE_SETTINGS_MODE_"), on_a);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_clash_with_a_key_constant_of_another_enum_is_refused() {
    let other = "busy = 2\n\n[enums.settings_mode.values]\noff = 0\n";
    let dir = unique_dir("ns_enum_clash");
    let (ok, stderr) = generate(&model_with(&dir, "v1_1", other), &dir.join("gen"), &[]);
    let expected = "drive::settings_mode: enum constant DMT_E_DRIVE_SETTINGS_MODE_OFF is also drive.settings.mode's";
    assert!(!ok && stderr.contains(expected), "{stderr}");
    let _ = fs::remove_dir_all(&dir);
}

/// @brief Generate v1_0 with the drive outcome tail `prev_busy` into `dir/prev`, then v1_1 with
/// `busy` against it; returns (success, stderr).
/// @version 1
fn against_released(dir: &Path, prev_busy: &str, busy: &str) -> (bool, String) {
    let prev = dir.join("prev");
    generated(&model_with(&dir.join("p"), "v1_0", prev_busy), &prev, &[]);
    let previous = prev.join("contract.json");
    let args = ["--previous-contract", previous.to_str().unwrap()];
    generate(
        &model_with(&dir.join("c"), "v1_1", busy),
        &dir.join("gen"),
        &args,
    )
}

#[test]
fn a_minor_may_add_an_enum_and_keep_it() {
    let dir = unique_dir("ns_enum_minor_ok");
    let (ok, stderr) = against_released(&dir.join("added"), BUSY, CUE);
    assert!(ok, "added: {stderr}");
    let (ok, stderr) = against_released(&dir.join("kept"), CUE, CUE);
    assert!(ok, "kept: {stderr}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_minor_may_not_remove_an_enum_or_renumber_a_value() {
    let dir = unique_dir("ns_enum_minor_refused");
    let expected =
        "enum drive::cue: it was removed, or a value was removed or changed its code, in a minor";
    for (tag, busy) in [("removed", BUSY), ("renumbered", CUE_RENUMBERED)] {
        let (ok, stderr) = against_released(&dir.join(tag), CUE, busy);
        assert!(!ok && stderr.contains(expected), "{tag}: {stderr}");
    }
    let _ = fs::remove_dir_all(&dir);
}
