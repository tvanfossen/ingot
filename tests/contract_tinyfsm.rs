//! Contract mode with `--emit-tinyfsm`: one event struct per readable key in
//! `tinyfsm/dm_key_events.hpp`, and per principal a (key ID, event) type list of exactly the keys
//! its read rights give. The lists are checked against contract.json's rights, against the struct
//! header, and by instantiating every list in one C++ translation unit against a stand-in
//! `tinyfsm::Event` and a consumer's own key-event and list templates.

mod common;

use common::*;
use std::fs;
use std::path::Path;

/// The generic models and variants the lists are checked on.
const MODELS: [(&str, &str); 3] = [("v1_0", "sku_a"), ("v1_1", "sku_a"), ("v2_0", "sku_b")];

/// @brief Generate `version` for `variant` into `out` with `--emit-tinyfsm`.
/// @version 1
fn generate_events(version: &str, variant: &str, out: &Path) {
    generate_ok(version, out, &["--variant", variant, "--emit-tinyfsm"]);
}

/// @brief The C identifier part of a dotted name (a principal's file and alias suffix).
/// @version 1
fn ident(name: &str) -> String {
    name.replace('.', "_")
}

/// @brief The event struct a key path is named after.
/// @version 1
fn event_of(path: &str) -> String {
    format!("FSM_EVENT_{}", ident(path).to_uppercase())
}

/// @brief Principal names in contract.json order.
/// @version 1
fn principals(gen: &Path) -> Vec<String> {
    contract_json(gen)["principals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap().to_string())
        .collect()
}

/// @brief (key ID, event struct) of every key principal `name` may read, by contract.json, in
/// key ID order.
/// @version 1
fn readable(gen: &Path, name: &str) -> Vec<(u32, String)> {
    let json = contract_json(gen);
    let rights = &json["rights"][name];
    let mut keys: Vec<(u32, String)> = json["keys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| (k["path"].as_str().unwrap(), k["id"].as_u64().unwrap()))
        .filter(|(path, _)| rights[*path].as_str().unwrap_or("").contains('r'))
        .map(|(path, id)| (u32::try_from(id).unwrap(), event_of(path)))
        .collect();
    keys.sort();
    keys
}

/// @brief The text of principal `name`'s list header in `gen`.
/// @version 1
fn list_text(gen: &Path, name: &str) -> String {
    let file = format!("dm_key_event_list_{}.hpp", ident(name));
    fs::read_to_string(gen.join("tinyfsm").join(file)).unwrap()
}

/// @brief `(key ID, event struct)` of the `KE<...>` rows of a list header, in order.
/// @version 1
fn list_rows(hpp: &str) -> Vec<(u32, String)> {
    hpp.lines()
        .filter_map(|l| l.trim().strip_prefix("KE<"))
        .map(|rest| {
            let inner = rest.trim_end_matches(',').trim_end_matches('>');
            let (k, e) = inner.split_once(", ").expect("KE<key, event> row");
            let hex = k.trim_start_matches("0x").trim_end_matches('U');
            (u32::from_str_radix(hex, 16).unwrap(), e.to_string())
        })
        .collect()
}

/// @brief (name, edge marker) of every event struct, in order, from a contract-mode
/// `dm_key_events.hpp`; panics on a struct without a marker.
/// @version 1
fn marked_structs(hpp: &str) -> Vec<(String, bool)> {
    hpp.lines()
        .filter_map(|l| l.strip_prefix("struct "))
        .map(|l| {
            let (name, body) = l.split_once(" : tinyfsm::Event { ").expect("event struct");
            let edge = match body {
                "static constexpr bool edge = true; };" => true,
                "static constexpr bool edge = false; };" => false,
                other => panic!("{name}: no edge marker in '{other}'"),
            };
            (name.to_string(), edge)
        })
        .collect()
}

/// @brief Event struct names, in order, from a contract-mode `dm_key_events.hpp`.
/// v2: through marked_structs (every struct carries its edge marker).
/// @version 2
fn event_structs(hpp: &str) -> Vec<String> {
    marked_structs(hpp).into_iter().map(|(n, _)| n).collect()
}

#[test]
fn each_principal_s_list_is_exactly_the_keys_it_may_read() {
    let dir = unique_dir("tinyfsm_lists");
    for (version, variant) in MODELS {
        let gen = dir.join(format!("{version}_{variant}"));
        generate_events(version, variant, &gen);
        for name in principals(&gen) {
            let hpp = list_text(&gen, &name);
            let expected = readable(&gen, &name);
            assert_eq!(list_rows(&hpp), expected, "{version}/{variant} {name}");
            let p = ident(&name);
            for needle in [
                format!("using dm_event_list_{p} = L<"),
                format!("dm_event_count_{p} = {}U;", expected.len()),
            ] {
                assert!(hpp.contains(&needle), "{name}: no '{needle}' in:\n{hpp}");
            }
        }
    }
    let _ = fs::remove_dir_all(&dir);
}

/// mcu's grants on drive.state.speed and its alias target drive.state.velocity (an alias and
/// its target carry the same rights), and the same grants without read.
const MCU_RW: &str = "{ key = \"drive.state.speed\", access = \"rw\" },\n  { key = \"drive.state.velocity\", access = \"rw\" },";
const MCU_W: &str = "{ key = \"drive.state.speed\", access = \"w\" },\n  { key = \"drive.state.velocity\", access = \"w\" },";

/// @brief The list row of the key at `path` in `gen`: its ID and its event struct.
/// @version 1
fn row(gen: &Path, path: &str) -> (u32, String) {
    let id = key_json(gen, path)["id"].as_u64().unwrap();
    (u32::try_from(id).unwrap(), event_of(path))
}

/// @brief mcu's list rows in a generation of the 1.1 model with `edits` applied, under `dir`.
/// @version 1
fn mcu_rows(dir: &Path, edits: &[(&str, &str, &str)]) -> Vec<(u32, String)> {
    let model = dir.join("model");
    edited_copy("v1_1", &model, edits);
    let gen = dir.join("gen");
    let (ok, stderr) = generate(&model.join("contract.toml"), &gen, &["--emit-tinyfsm"]);
    assert!(ok, "{stderr}");
    list_rows(&list_text(&gen, "mcu"))
}

#[test]
fn a_principal_s_list_follows_its_read_grant() {
    let dir = unique_dir("tinyfsm_grant");
    let base = mcu_rows(&dir.join("base"), &[]);
    let gen = dir.join("base/gen");
    let gone = [
        row(&gen, "drive.state.speed"),
        row(&gen, "drive.state.velocity"),
    ];
    assert!(gone.iter().all(|r| base.contains(r)), "mcu reads both");
    assert!(base.len() > gone.len(), "mcu reads other keys too");

    // mcu keeps write on both but loses read: they leave its list, and only they.
    let edited = mcu_rows(&dir.join("edited"), &[("contract.toml", MCU_RW, MCU_W)]);
    let expected: Vec<_> = base.into_iter().filter(|r| !gone.contains(r)).collect();
    assert_eq!(edited, expected);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_header_declares_exactly_the_structs_the_lists_use() {
    let dir = unique_dir("tinyfsm_header");
    let gen = dir.join("gen");
    generate_events("v2_0", "sku_a", &gen);
    let mut used: Vec<(u32, String)> = principals(&gen)
        .iter()
        .flat_map(|name| readable(&gen, name))
        .collect();
    used.sort();
    used.dedup();
    let used: Vec<String> = used.into_iter().map(|(_, e)| e).collect();
    let header = fs::read_to_string(gen.join("tinyfsm/dm_key_events.hpp")).unwrap();
    assert_eq!(event_structs(&header), used);
    assert!(header.contains("#include \"tinyfsm.hpp\""), "{header}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_files_carry_the_ingot_version_and_commit() {
    let dir = unique_dir("tinyfsm_stamp");
    let gen = dir.join("gen");
    generate_events("v1_0", "sku_a", &gen);
    let commit = contract_json(&gen)["ingot"]["commit"]
        .as_str()
        .unwrap()
        .to_string();
    let stamp = format!(
        "/* Generated by ingot v{} ({commit}) — do not edit */",
        env!("CARGO_PKG_VERSION")
    );
    let name = principals(&gen)[0].clone();
    for text in [
        fs::read_to_string(gen.join("tinyfsm/dm_key_events.hpp")).unwrap(),
        list_text(&gen, &name),
    ] {
        assert!(text.starts_with(&stamp), "expected '{stamp}' in:\n{text}");
    }
    let _ = fs::remove_dir_all(&dir);
}

/// A stand-in for tinyfsm's event base, enough for the lists to instantiate.
const TINYFSM_STUB: &str = "#pragma once\nnamespace tinyfsm { struct Event { }; }\n";

/// @brief The C++ source asserting principal `name`'s list instantiates with `rows`.
/// @version 1
fn list_check(name: &str, rows: &[(u32, String)]) -> String {
    let p = ident(name);
    let ids: Vec<String> = rows.iter().map(|(id, _)| format!("{id}U")).collect();
    format!(
        "#include \"dm_key_event_list_{p}.hpp\"\n\
         using List_{p} = dm_event_list_{p}<KeyEvent, KeyList>;\n\
         static_assert(List_{p}::size == dm_event_count_{p}, \"{p} count\");\n\
         static_assert(List_{p}::size == {n}, \"{p} size\");\n\
         static_assert(List_{p}::ids == std::array<std::uint32_t, {n}>{{{{{ids}}}}}, \"{p} ids\");\n",
        n = rows.len(),
        ids = ids.join(", ")
    )
}

/// A consumer's key-event and list templates, the shape a router takes.
const CONSUMER: &str = "#include <array>\n#include <cstdint>\n#include <type_traits>\n\
#include \"tinyfsm.hpp\"\n\
template<std::uint32_t Id, class E> struct KeyEvent {\n\
    static_assert(std::is_base_of<tinyfsm::Event, E>::value, \"a tinyfsm event\");\n\
    static constexpr std::uint32_t id = Id;\n\
    using event = E;\n\
};\n\
template<class... KE> struct KeyList {\n\
    static constexpr std::size_t size = sizeof...(KE);\n\
    static constexpr std::array<std::uint32_t, sizeof...(KE)> ids = {{ KE::id... }};\n\
};\n";

/// @brief Compile `file` as strict C++20 with the tinyfsm stand-in in `stub` and the event
/// headers of `gen` on the include path.
/// @version 1
fn compile_lists(stub: &Path, gen: &Path, file: &Path) {
    let includes = [
        format!("-I{}", stub.display()),
        format!("-I{}", gen.join("tinyfsm").display()),
    ];
    let out = file.with_extension("o");
    let strict = ["-std=c++20", "-Wall", "-Wextra", "-pedantic", "-Werror"];
    let tail = ["-c", "-o", out.to_str().unwrap(), file.to_str().unwrap()];
    let args: Vec<&str> = strict
        .iter()
        .copied()
        .chain(includes.iter().map(String::as_str))
        .chain(tail)
        .collect();
    compile("c++", &args);
}

#[test]
fn every_principal_s_list_instantiates_in_one_translation_unit() {
    let dir = unique_dir("tinyfsm_cxx");
    let gen = dir.join("gen");
    generate_events("v1_1", "sku_a", &gen);
    fs::write(dir.join("tinyfsm.hpp"), TINYFSM_STUB).unwrap();
    let mut source = CONSUMER.to_string();
    for name in principals(&gen) {
        source += &list_check(&name, &readable(&gen, &name));
    }
    source += "int main() { return 0; }\n";
    let file = dir.join("lists.cpp");
    fs::write(&file, source).unwrap();
    compile_lists(&dir, &gen, &file);
    let _ = fs::remove_dir_all(&dir);
}

/// @brief Generate the 1.1 model with the event key `drive.state.bump` into `<dir>/gen` with
/// `--emit-tinyfsm`; returns the output directory.
/// @version 1
fn generate_with_event_key(dir: &Path) -> std::path::PathBuf {
    let (model, gen) = (dir.join("model"), dir.join("gen"));
    with_event_key("v1_1", &model, BUMP, &[]);
    let (ok, stderr) = generate(&model.join("contract.toml"), &gen, &["--emit-tinyfsm"]);
    assert!(ok, "{stderr}");
    gen
}

/// @brief (event struct, event flag) of every key in the contract.json of `gen`.
/// @version 1
fn events_by_struct(gen: &Path) -> Vec<(String, bool)> {
    let json = contract_json(gen);
    let keys = json["keys"].as_array().unwrap();
    keys.iter()
        .map(|k| (event_of(k["path"].as_str().unwrap()), k["event"] == true))
        .collect()
}

#[test]
fn every_struct_marks_an_edge_exactly_for_an_event_key() {
    let dir = unique_dir("tinyfsm_edge");
    let gen = generate_with_event_key(&dir);
    let events = events_by_struct(&gen);
    let header = fs::read_to_string(gen.join("tinyfsm/dm_key_events.hpp")).unwrap();
    let marked = marked_structs(&header);
    assert!(marked.contains(&("FSM_EVENT_DRIVE_STATE_BUMP".into(), true)));
    for struct_edge in &marked {
        assert!(events.contains(struct_edge), "{struct_edge:?}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_event_key_is_listed_like_any_key_and_its_marker_is_read_at_compile_time() {
    let dir = unique_dir("tinyfsm_edge_cxx");
    let gen = generate_with_event_key(&dir);
    let rows = readable(&gen, "app");
    assert!(rows.iter().any(|(_, e)| e == "FSM_EVENT_DRIVE_STATE_BUMP"));
    assert_eq!(list_rows(&list_text(&gen, "app")), rows);
    fs::write(dir.join("tinyfsm.hpp"), TINYFSM_STUB).unwrap();
    let source = format!(
        "{CONSUMER}#include \"dm_key_event_list_app.hpp\"\n\
         static_assert(FSM_EVENT_DRIVE_STATE_BUMP::edge, \"an edge\");\n\
         static_assert(!FSM_EVENT_DRIVE_STATE_SPEED::edge, \"a state change\");\n\
         int main() {{ return 0; }}\n"
    );
    let file = dir.join("edges.cpp");
    fs::write(&file, source).unwrap();
    compile_lists(&dir, &gen, &file);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn nothing_is_emitted_without_the_flag_or_for_a_refused_contract() {
    let dir = unique_dir("tinyfsm_none");
    let gen = dir.join("gen");
    generate_ok("v1_0", &gen, &[]);
    assert!(gen.join("contract.json").exists());
    assert!(
        !gen.join("tinyfsm").exists(),
        "no tinyfsm/ without the flag"
    );

    let model = dir.join("model");
    edited_copy(
        "v1_0",
        &model,
        &[("ns/drive.toml", "deferred_ms = 5000", "deferred_ms = 0")],
    );
    let refused = dir.join("refused");
    let (ok, stderr) = generate(&model.join("contract.toml"), &refused, &["--emit-tinyfsm"]);
    assert!(!ok && stderr.contains("deferred_ms > 0"), "{stderr}");
    assert!(
        !refused.join("tinyfsm").exists(),
        "nothing for a refused contract"
    );
    let _ = fs::remove_dir_all(&dir);
}
