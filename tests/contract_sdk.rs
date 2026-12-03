//! The per-principal SDKs through a binding: every principal's SDK, rendered with the neutral
//! test binding (tests/fixtures/sdk_binding), compiled against its test store, the generic
//! model's SDKs driven against a recording store
//! (tests/fixtures/sdk/check_sdk.c), the handshake identity against contract.json, the
//! accessors each principal's rights give, and the event views of the struct keys it reads.

mod common;

use common::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// @brief The fixture directory of the SDK tests.
/// @version 1
fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sdk")
}

/// @brief Generate the 1.1 model into `gen` with the neutral test binding.
/// @version 1
fn generate_bound(gen: &Path) {
    let binding = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sdk_binding");
    generate_ok("v1_1", gen, &["--sdk-binding", binding.to_str().unwrap()]);
}

/// @brief Run `cc` with `args` as strict C11, asserting success.
/// @version 1
fn cc(args: &[String]) {
    let strict = ["-std=c11", "-Wall", "-Wextra", "-pedantic", "-Werror"];
    let out = Command::new("cc")
        .args(strict)
        .args(args)
        .output()
        .expect("spawn cc");
    assert!(
        out.status.success(),
        "cc {args:?}:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// @brief The include flags and source of principal `p`'s SDK in `gen`.
/// @version 1
fn sdk(gen: &Path, p: &str) -> [String; 2] {
    let dir = gen.join("sdk").join(p);
    [
        format!("-I{}", dir.display()),
        dir.join(format!("sdk_{p}.c")).display().to_string(),
    ]
}

/// @brief The text of principal `p`'s SDK header or source (`ext` "h" or "c").
/// @version 1
fn text(gen: &Path, p: &str, ext: &str) -> String {
    fs::read_to_string(gen.join("sdk").join(p).join(format!("sdk_{p}.{ext}"))).unwrap()
}

/// @brief The include flags of the runtime stand-in and the generated tables in `gen`.
/// @version 1
fn includes(gen: &Path) -> Vec<String> {
    vec![
        format!("-I{}", fixtures().display()),
        format!("-I{}", gen.display()),
    ]
}

#[test]
fn every_principal_s_sdk_compiles() {
    let dir = unique_dir("sdk_build");
    let gen = dir.join("gen");
    generate_bound(&gen);
    for entry in fs::read_dir(gen.join("sdk")).unwrap() {
        let p = entry.unwrap().file_name().to_string_lossy().into_owned();
        let obj = dir.join(format!("{p}.o"));
        let tail = vec!["-c".into(), "-o".into(), obj.display().to_string()];
        cc(&[includes(&gen), sdk(&gen, &p).to_vec(), tail].concat());
    }
    let _ = fs::remove_dir_all(&dir);
}

/// @brief The neutral test binding, as-is or (`tera`) with every template named `<name>.tera`,
/// copied into `dir`.
/// @version 1
fn test_binding(dir: &Path, tera: bool) -> PathBuf {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sdk_binding");
    let to = dir.join(if tera { "binding_tera" } else { "binding" });
    fs::create_dir_all(&to).unwrap();
    for entry in fs::read_dir(&from).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        let target = if tera {
            format!("{name}.tera")
        } else {
            name.clone()
        };
        fs::copy(from.join(&name), to.join(target)).unwrap();
    }
    to
}

/// @brief Generate the 1.1 model with the test binding (`tera`: suffixed names), build the
/// drive check against the recording store and run it.
/// @version 1
fn drive(dir: &Path, tera: bool) {
    let gen = dir.join(format!("gen_{tera}"));
    let binding = test_binding(dir, tera);
    generate_ok("v1_1", &gen, &["--sdk-binding", binding.to_str().unwrap()]);
    let exe = dir.join(format!("check_sdk_{tera}"));
    let mut args = includes(&gen);
    for p in ["inproc", "integrator", "app_cloud", "app_map"] {
        args.extend(sdk(&gen, p));
    }
    for f in ["store_fake.c", "check_sdk.c"] {
        args.push(fixtures().join(f).display().to_string());
    }
    args.extend(["-o".into(), exe.display().to_string()]);
    cc(&args);
    assert!(
        Command::new(&exe).status().unwrap().success(),
        "check_sdk ({tera})"
    );
}

#[test]
fn the_generic_sdks_drive_the_runtime() {
    let dir = unique_dir("sdk_drive");
    drive(&dir, false);
    drive(&dir, true);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_tera_suffix_is_stripped_and_output_names_stay_unique() {
    let dir = unique_dir("sdk_tera_suffix");
    let contract = model("v1_1").join("contract.toml");
    let case = |files: &[&str], tag: &str| {
        let binding = dir.join(tag).join("binding");
        fs::create_dir_all(&binding).unwrap();
        for f in files {
            fs::write(binding.join(f), "{{ p }}").unwrap();
        }
        let out = dir.join(tag).join("out");
        let (ok, stderr) = generate(
            &contract,
            &out,
            &["--sdk-binding", binding.to_str().unwrap()],
        );
        (ok, stderr, out)
    };
    let (ok, stderr, out) = case(&["PRINCIPAL.txt.tera", "plain.txt"], "strip");
    assert!(ok, "{stderr}");
    assert_eq!(
        fs::read_to_string(out.join("sdk/app_map/app_map.txt")).unwrap(),
        "app_map\n"
    );
    assert!(out.join("sdk/app_map/plain.txt").exists());
    let (ok, stderr, _) = case(&["a.txt", "a.txt.tera"], "collide");
    assert!(
        !ok && stderr.contains("a.txt.tera: renders to a.txt, as another template does"),
        "{stderr}"
    );
    let (ok, stderr, _) = case(&[".tera"], "empty");
    assert!(
        !ok && stderr.contains(".tera: a template's output name is empty"),
        "{stderr}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_identity_is_the_principal_s_digest_and_keyset() {
    let dir = unique_dir("sdk_identity");
    let gen = dir.join("gen");
    generate_bound(&gen);
    for (name, p) in [("integrator", "integrator"), ("app.cloud", "app_cloud")] {
        let digest = digests(&gen, name).last().unwrap().clone();
        let bytes: Vec<String> = (0..64)
            .step_by(2)
            .map(|i| format!("0x{}U", &digest[i..i + 2]))
            .collect();
        let c = text(&gen, p, "c");
        assert!(
            c.contains(&format!(
                "digest[STORE_DIGEST_BYTES] = {{ {} }}",
                bytes.join(", ")
            )),
            "{name}"
        );
        let keys = contract_json(&gen)["rights"][name]
            .as_object()
            .unwrap()
            .len();
        assert!(
            c.contains(&format!("id.keyset_len = {keys}u;")),
            "{name}: {keys} keys"
        );
    }
    let h = text(&gen, "integrator", "h");
    assert!(h.contains("#define SDK_CONTRACT_MINOR         1u"));
    assert!(h.contains(&format!(
        "#define SDK_MODEL_HASH             \"{}\"",
        contract_json(&gen)["model_hash"].as_str().unwrap()
    )));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn accessors_follow_rights_kinds_and_command_parts() {
    let dir = unique_dir("sdk_rights");
    let gen = dir.join("gen");
    generate_bound(&gen);
    let tool = text(&gen, "tool", "h");
    assert!(
        tool.contains("sdk_tool_get_core_diag_corruption") && !tool.contains("_set_"),
        "read only"
    );
    let integrator = text(&gen, "integrator", "h");
    assert!(
        integrator.contains("sdk_integrator_get_drive_command_drive("),
        "a command it reads"
    );
    assert!(
        !integrator.contains("submit_drive_command_drive"),
        "a command it may not submit"
    );
    assert!(
        !integrator.contains("set_drive_settings_gain"),
        "a setting it only reads"
    );
    let inproc = text(&gen, "inproc", "h");
    assert!(inproc.contains("sdk_inproc_submit_drive_command_drive("));
    assert!(
        !inproc.contains("set_drive_command_drive("),
        "a command key has no plain setter"
    );
    let map = text(&gen, "app_map", "h");
    assert!(map.contains("sdk_app_map_set_drive_map_map_data(store_client_t *c, const void *v"));
    assert!(
        !map.contains("get_drive_map_map_data"),
        "struct values are read by subscribing"
    );
    let cloud = text(&gen, "app_cloud", "c");
    assert!(cloud.contains("cfg.transport = (uint32_t)STORE_TRANSPORT_UNIX;"));
    assert!(text(&gen, "mcu", "c")
        .contains("cfg.transport = (uint32_t)STORE_TRANSPORT_UART;\n    cfg.principal_id = 1u;"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_read_only_struct_and_a_write_only_key_have_no_getter() {
    let dir = unique_dir("sdk_kinds");
    let gen = dir.join("gen");
    generate_bound(&gen);
    let integrator = text(&gen, "integrator", "h");
    assert!(
        !integrator.contains("get_drive_map_map_data") && !integrator.contains("_set_drive_map"),
        "a struct it only reads"
    );
    let inproc = text(&gen, "inproc", "h");
    assert!(
        !inproc.contains("get_drive_command_drive("),
        "a key it may only write"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn without_a_binding_there_is_no_sdk_and_a_binding_holds_templates_only() {
    let dir = unique_dir("sdk_binding_rules");
    let gen = dir.join("plain");
    generate_ok("v1_1", &gen, &[]);
    assert!(!gen.join("sdk").exists(), "no SDK without a binding");
    let binding = dir.join("binding");
    fs::create_dir_all(binding.join("nested")).unwrap();
    let contract = model("v1_1").join("contract.toml");
    let args = ["--sdk-binding", binding.to_str().unwrap()];
    let (ok, stderr) = generate(&contract, &dir.join("a"), &args);
    assert!(
        !ok && stderr.contains("a binding holds files only"),
        "{stderr}"
    );
    fs::remove_dir_all(binding.join("nested")).unwrap();
    let (ok, stderr) = generate(&contract, &dir.join("b"), &args);
    assert!(
        !ok && stderr.contains("the binding has no templates"),
        "{stderr}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_binding_file_renders_once_per_principal_under_its_name() {
    let dir = unique_dir("sdk_binding_files");
    let binding = dir.join("binding");
    fs::create_dir_all(&binding).unwrap();
    let body = "{{ principal }} {{ kind }} {{ uid }} {{ token }}";
    fs::write(binding.join("PRINCIPAL.txt"), body).unwrap();
    let out = dir.join("out");
    let args = ["--sdk-binding", binding.to_str().unwrap()];
    let (ok, stderr) = generate(&model("v1_1").join("contract.toml"), &out, &args);
    assert!(ok, "{stderr}");
    let text = fs::read_to_string(out.join("sdk/app_cloud/app_cloud.txt")).unwrap();
    assert_eq!(text, "app.cloud unix 2002 1\n");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn each_struct_key_a_principal_reads_gets_one_event_view() {
    let dir = unique_dir("sdk_views");
    let gen = dir.join("gen");
    generate_bound(&gen);
    let views = |p: &str| -> Vec<String> {
        text(&gen, p, "h")
            .lines()
            .filter_map(|l| l.split(&format!("sdk_{p}_view_")).nth(1))
            .map(|l| l.split('(').next().unwrap().to_string())
            .collect()
    };
    assert_eq!(views("integrator"), ["drive_map_map_data"], "a reader");
    assert_eq!(
        views("app_map"),
        ["drive_map_map_data", "drive_command_map_edit"],
        "a writer that reads a struct command too, in key ID order"
    );
    assert_eq!(
        views("app_cloud"),
        ["drive_command_map_edit"],
        "a submitter"
    );
    for p in ["app", "app_net", "app_ota", "tool", "mcu", "inproc"] {
        assert!(views(p).is_empty(), "{p}: no struct it may read");
    }
    let _ = fs::remove_dir_all(&dir);
}

/// The line the generic model's command class starts with, before which a key is added.
const COMMAND_CLASS: &str = "[[classes]]\nid = \"command\"\n";

/// The app.net grant line, after which a write-only struct right is added.
const NET_GRANT: &str = "{ namespace = \"net\", class = \"credentials\", access = \"w\" },\n";

/// @brief Generate the 1.1 model with a struct key drive.map.extra on sku_b only and a
/// write-only right of app.net on drive.map.map_data into `dir/<variant>`, through a binding
/// listing each principal's views; returns the output.
/// @version 1
fn with_variant_struct(dir: &Path, variant: &str) -> PathBuf {
    let key = format!(
        "[[classes.keys]]\nid = \"extra\"\nkey_index = 1\ntype = \"struct\"\nmax_size = 64\n\
         introduced_in = \"1.0\"\nvariants = [\"sku_b\"]\n\n{COMMAND_CLASS}"
    );
    let grant = format!("{NET_GRANT}  {{ key = \"drive.map.map_data\", access = \"w\" }},\n");
    let model_dir = dir.join("model");
    if !model_dir.exists() {
        let edits = [
            ("ns/drive.toml", COMMAND_CLASS, key.as_str()),
            ("contract.toml", NET_GRANT, grant.as_str()),
        ];
        edited_copy("v1_1", &model_dir, &edits);
    }
    let binding = dir.join("binding");
    fs::create_dir_all(&binding).unwrap();
    let body = "{% for v in views %}{{ v.name }} {{ v.path }} {{ v.key }};{% endfor %}";
    fs::write(binding.join("PRINCIPAL.txt"), body).unwrap();
    let out = dir.join(variant);
    let args = [
        "--variant",
        variant,
        "--sdk-binding",
        binding.to_str().unwrap(),
    ];
    let (ok, stderr) = generate(&model_dir.join("contract.toml"), &out, &args);
    assert!(ok, "{variant}: {stderr}");
    out
}

#[test]
fn a_struct_key_of_one_variant_has_a_view_on_that_variant_only() {
    let dir = unique_dir("sdk_view_variant");
    let id =
        |gen: &Path, path: &str| format!("{:#010X}U", key_json(gen, path)["id"].as_u64().unwrap());
    let read =
        |gen: &Path, p: &str| fs::read_to_string(gen.join(format!("sdk/{p}/{p}.txt"))).unwrap();
    let on_b = with_variant_struct(&dir, "sku_b");
    let want = format!(
        "drive_map_map_data drive.map.map_data {};drive_map_extra drive.map.extra {};\n",
        id(&on_b, "drive.map.map_data"),
        id(&on_b, "drive.map.extra")
    );
    assert_eq!(read(&on_b, "integrator"), want, "sku_b");
    let on_a = with_variant_struct(&dir, "sku_a");
    let want = format!(
        "drive_map_map_data drive.map.map_data {};\n",
        id(&on_a, "drive.map.map_data")
    );
    assert_eq!(read(&on_a, "integrator"), want, "sku_a has no such key");
    assert_eq!(read(&on_a, "tool"), "\n", "no struct right, no view");
    assert_eq!(read(&on_a, "app_net"), "\n", "a struct it may only write");
    let _ = fs::remove_dir_all(&dir);
}

/// @brief The class a key has in a contract.json: `event`, its command part, or `state`.
/// @version 1
fn class_of(key: &serde_json::Value) -> &'static str {
    let path = key["path"].as_str().unwrap();
    match (key["event"] == true, key["command"].as_str()) {
        (true, _) => "event",
        (false, Some(c)) if c == path => "command",
        (false, Some(_)) if path.ends_with("_result") => "result",
        (false, Some(_)) => "dedupe",
        (false, None) => "state",
    }
}

/// @brief (class, key ID as `0x%08XU`) of every key principal `name` may read, in key ID
/// order, from the contract.json in `gen`.
/// @version 1
fn read_keys(gen: &Path, name: &str) -> Vec<(&'static str, String)> {
    let json = contract_json(gen);
    let reads = |k: &&serde_json::Value| {
        let cell = json["rights"][name][k["path"].as_str().unwrap()].as_str();
        cell.unwrap_or("").contains('r')
    };
    let mut keys: Vec<(u64, &'static str)> = json["keys"]
        .as_array()
        .unwrap()
        .iter()
        .filter(reads)
        .map(|k| (k["id"].as_u64().unwrap(), class_of(k)))
        .collect();
    keys.sort();
    keys.into_iter()
        .map(|(id, class)| (class, format!("{id:#010X}U")))
        .collect()
}

/// @brief The key IDs principal `name` may read, by class in name order, every class present.
/// @version 1
fn expected_classes(gen: &Path, name: &str) -> Vec<(String, Vec<String>)> {
    let keys = read_keys(gen, name);
    ["command", "dedupe", "event", "result", "state"]
        .iter()
        .map(|c| {
            let ids = keys
                .iter()
                .filter(|(k, _)| k == c)
                .map(|(_, id)| id.clone());
            (c.to_string(), ids.collect())
        })
        .collect()
}

/// @brief The per-class read lists of an SDK header rendered by the test binding.
/// @version 1
fn rendered_classes(h: &str, guard: &str) -> Vec<(String, Vec<String>)> {
    let prefix = format!("#define SDK_{guard}_READ_");
    h.lines()
        .filter_map(|l| l.strip_prefix(prefix.as_str()))
        .filter_map(|l| l.split_once("_KEYS"))
        .map(|(class, ids)| {
            let ids = ids.split(", ").map(str::trim).filter(|s| !s.is_empty());
            (class.to_lowercase(), ids.map(String::from).collect())
        })
        .collect()
}

/// @brief Generate the 1.1 model with the event key `drive.state.bump` and the test binding
/// into `<dir>/gen`; returns the output directory.
/// @version 1
fn generate_with_event_key(dir: &Path) -> PathBuf {
    let (model, gen) = (dir.join("model"), dir.join("gen"));
    with_event_key("v1_1", &model, BUMP, &[]);
    let binding = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sdk_binding");
    let args = ["--sdk-binding", binding.to_str().unwrap()];
    let (ok, stderr) = generate(&model.join("contract.toml"), &gen, &args);
    assert!(ok, "{stderr}");
    gen
}

/// @brief Principal `name`'s SDK header lists its read keys by class as contract.json gives
/// them, and its SDK compiles as strict C11.
/// @version 1
fn check_class_lists(dir: &Path, gen: &Path, name: &str) {
    let ident = name.replace('.', "_");
    let h = text(gen, &ident, "h");
    let want = expected_classes(gen, name);
    assert_eq!(rendered_classes(&h, &ident.to_uppercase()), want, "{name}");
    let obj = dir.join(format!("{ident}.o"));
    let tail = vec!["-c".into(), "-o".into(), obj.display().to_string()];
    cc(&[includes(gen), sdk(gen, &ident).to_vec(), tail].concat());
}

#[test]
fn each_principal_s_read_keys_are_listed_by_class() {
    let dir = unique_dir("sdk_classes");
    let gen = generate_with_event_key(&dir);
    for p in contract_json(&gen)["principals"].as_array().unwrap() {
        check_class_lists(&dir, &gen, p["name"].as_str().unwrap());
    }
    let events = |name: &str| {
        read_keys(&gen, name)
            .iter()
            .filter(|(c, _)| *c == "event")
            .count()
    };
    assert_eq!(
        (events("app"), events("tool")),
        (1, 0),
        "app reads bump, tool none"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_event_key_has_a_setter_and_no_getter() {
    let dir = unique_dir("sdk_event_accessor");
    let gen = generate_with_event_key(&dir);
    let writer = text(&gen, "integrator", "h");
    let has = |h: &str, s: &str| h.contains(s);
    assert!(
        has(&writer, "sdk_integrator_set_drive_state_bump("),
        "{writer}"
    );
    assert!(
        has(&writer, "/* drive.state.bump: an event key"),
        "{writer}"
    );
    assert!(
        !has(&writer, "sdk_integrator_get_drive_state_bump("),
        "{writer}"
    );
    let reader = text(&gen, "app", "h");
    assert!(
        !has(&reader, "_drive_state_bump("),
        "a reader has no accessor:\n{reader}"
    );
    assert!(
        has(&reader, "#define SDK_APP_KEY_DRIVE_STATE_BUMP "),
        "{reader}"
    );
    let _ = fs::remove_dir_all(&dir);
}
