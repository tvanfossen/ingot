//! `dmt_constants.h`: the code of every value of every enum key and of every command's outcome
//! enum, `DMT_E_<KEY OR COMMAND PATH>_<VALUE>`, and of every enum the namespaces declare (those
//! topic vars name among them), `DMT_E_<NAMESPACE>_<ENUM>_<VALUE>`, as named C constants for the
//! variant the tables resolve, so a consumer never writes an enum code by hand. The header is per
//! model and outside the table interface.

use super::enums::ResolvedEnum;
use super::keys::Errors;
use super::model::Tables;
use crate::codegen::render_template;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;
use tera::{Context, Tera};

/// The longest constant name: C99's significant initial characters of an identifier.
pub const NAME_MAX: usize = 63;

/// One enum constant: its name, its code and the key, command or enum it is of.
#[derive(Serialize)]
pub struct EnumConstant {
    pub name: String,
    pub value: i64,
    pub key: String,
}

/// `DMT_E_<PATH>_<VALUE>` in upper case, each dot and each `::` an underscore (`path`: a key or
/// command path, or a `namespace::enum` reference).
///
/// v2: a `namespace::enum` reference.
/// @version 2
/// @req REQ-ING-TIV-017
/// @req REQ-ING-TOP-008
fn name_of(path: &str, value: &str) -> String {
    let path = path.replace("::", "_").replace('.', "_");
    format!("DMT_E_{path}_{value}").to_uppercase()
}

/// Every enum a var of the tables' topics names, as the variant resolves it, by its
/// `namespace::enum` reference (an undefined one is left out: the topic check refuses it).
///
/// @version 1
/// @req REQ-ING-TOP-008
pub fn var_enums(tables: &Tables) -> BTreeMap<&str, &ResolvedEnum> {
    let vars = tables.shadow.topics.iter().flat_map(|t| &t.vars);
    vars.filter_map(|v| v.enum_ref.as_deref())
        .filter_map(|r| tables.enums.get(r).map(|e| (r, e)))
        .collect()
}

/// Each enum key's enum and each command's outcome enum at its command key, with the path its
/// constants are named after, in key ID order.
///
/// v2: the enums topic vars name, after the keyed ones.
/// v3: the keyed enums only; every declared enum follows in `enum_constants`.
/// @version 3
/// @req REQ-ING-TIV-017
/// @req REQ-ING-TIV-018
fn keyed_sources(tables: &Tables) -> Vec<(&str, &ResolvedEnum)> {
    let keys = tables
        .keys
        .iter()
        .filter_map(|k| k.enum_values.as_ref().map(|e| (k.id, k.path.as_str(), e)));
    let commands = tables
        .commands
        .iter()
        .filter_map(|c| c.outcome.as_ref().map(|e| (c.keys[0], c.path.as_str(), e)));
    let mut keyed: Vec<_> = keys.chain(commands).collect();
    keyed.sort_by_key(|(id, _, _)| *id);
    keyed.into_iter().map(|(_, path, e)| (path, e)).collect()
}

/// The constants of one enum named after `path`, in code order.
///
/// @version 1
/// @req REQ-ING-TIV-017
/// @req REQ-ING-TIV-021
fn constants_of(path: &str, values: &ResolvedEnum) -> Vec<EnumConstant> {
    let mut mine: Vec<EnumConstant> = values
        .iter()
        .map(|(name, m)| EnumConstant {
            name: name_of(path, name),
            value: m.value,
            key: path.to_string(),
        })
        .collect();
    mine.sort_by_key(|c| c.value);
    mine
}

/// The constants of every enum key and command outcome, in key ID order, then of every enum the
/// namespaces declare (the enums topic vars name among them), in `namespace::enum` order, each
/// one's values in code order. A declared enum's constant equal in name and code to a keyed
/// constant of an equal enum is left out: it is already written, at the key's place.
///
/// v2: command outcomes, at their command key's ID.
/// v3: the enums topic vars name.
/// v4: every declared enum, used or not.
/// @version 4
/// @req REQ-ING-TIV-017
/// @req REQ-ING-TIV-018
/// @req REQ-ING-TOP-008
/// @req REQ-ING-TIV-021
pub fn enum_constants(tables: &Tables) -> Vec<EnumConstant> {
    let mut all = Vec::new();
    let mut keyed: BTreeMap<String, (i64, &ResolvedEnum)> = BTreeMap::new();
    for (path, values) in keyed_sources(tables) {
        let mine = constants_of(path, values);
        keyed.extend(mine.iter().map(|c| (c.name.clone(), (c.value, values))));
        all.extend(mine);
    }
    for (reference, values) in &tables.enums {
        let written = |c: &EnumConstant| {
            keyed
                .get(&c.name)
                .is_some_and(|(code, e)| *code == c.value && *e == values)
        };
        all.extend(
            constants_of(reference, values)
                .into_iter()
                .filter(|c| !written(c)),
        );
    }
    all
}

/// Whether `name` is a C identifier.
///
/// v2: shared with the internal row constants.
/// @version 2
/// @req REQ-ING-TIV-017
/// @req REQ-ING-DSH-008
pub(super) fn c_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Every constant is a C identifier of at most `NAME_MAX` characters, and no two (key, value)
/// pairs name one constant.
///
/// @version 1
/// @req REQ-ING-TIV-017
pub fn check(tables: &Tables, errors: &mut Errors) {
    let mut owner: BTreeMap<String, String> = BTreeMap::new();
    for c in enum_constants(tables) {
        let mut refuse =
            |why: String| errors.push(format!("{}: enum constant {} {why}", c.key, c.name));
        if !c_identifier(&c.name) {
            refuse("is not a C identifier".into());
        } else if c.name.len() > NAME_MAX {
            refuse(format!("is longer than {NAME_MAX} characters"));
        }
        match owner.get(&c.name) {
            Some(other) => refuse(format!("is also {other}'s")),
            None => {
                owner.insert(c.name.clone(), c.key.clone());
            }
        }
    }
}

/// Write `dmt_constants.h` into `output_dir`.
///
/// v2: and the struct value headers.
/// v3: whether a topic var names an enum.
/// v4: whether the namespaces declare any enum.
/// @version 4
/// @req REQ-ING-TIV-017
/// @req REQ-ING-HDR-002
/// @req REQ-ING-TOP-008
/// @req REQ-ING-TIV-021
pub fn write(
    tera: &Tera,
    tables: &Tables,
    commit: &str,
    output_dir: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let v = &tables.version;
    let mut ctx = Context::new();
    ctx.insert("ingot_version", env!("CARGO_PKG_VERSION"));
    ctx.insert("ingot_commit", commit);
    ctx.insert("name", &tables.name);
    ctx.insert(
        "version",
        &format!("{}.{}.{}", v.major, v.minor, tables.patch),
    );
    ctx.insert("variant", &tables.variant);
    ctx.insert("constants", &enum_constants(tables));
    ctx.insert("headers", &super::header::views(tables));
    ctx.insert("var_enums", &!var_enums(tables).is_empty());
    ctx.insert("declared_enums", &!tables.enums.is_empty());
    render_template(tera, "dmt_constants.h", &ctx, output_dir)?;
    Ok(())
}
