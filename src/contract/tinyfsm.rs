//! `--emit-tinyfsm` in contract mode: `tinyfsm/dm_key_events.hpp`, one tinyfsm event struct
//! per key some principal may read, marked `edge` true for an event key and false for a state
//! key, and per principal
//! `tinyfsm/dm_key_event_list_<principal>.hpp`, the (key ID, event) type list of exactly the keys
//! it may read. A principal's read grants are its event filter.

use super::emit::id;
use super::keys::Key;
use super::model::Tables;
use super::rights::READ;
use super::sdk::ident;
use crate::codegen::events::{groups, EventKey, EventListNames};
use crate::codegen::{version_context, write_generated};
use std::path::Path;
use tera::{Context, Tera};

/// The output subdirectory of the event headers.
pub const DIR: &str = "tinyfsm";

/// The event key of `key`: its literal ID, `FSM_EVENT_<PATH>`, its namespace and class, and
/// whether it is an edge (an event key) or a state change.
///
/// v2: the edge marker.
/// @version 2
/// @req REQ-ING-EVT-004
/// @req REQ-ING-EVK-004
/// @return the event key the templates render for `key`
fn event_key(key: &Key) -> EventKey {
    let mut parts = key.path.splitn(3, '.');
    let namespace = parts.next().unwrap_or_default().to_string();
    let class = parts.next().unwrap_or_default().to_string();
    EventKey {
        define_name: id(key.id),
        fsm_event_name: format!("FSM_EVENT_{}", ident(&key.path).to_uppercase()),
        namespace,
        class,
        edge: Some(key.event),
    }
}

/// The event keys of the keys `reads` accepts by index, in key ID order.
///
/// @version 1
/// @req REQ-ING-EVT-004
/// @return one event key per accepted key
fn event_keys(tables: &Tables, reads: impl Fn(usize) -> bool) -> Vec<EventKey> {
    let keys = tables.keys.iter().enumerate();
    keys.filter(|(i, _)| reads(*i))
        .map(|(_, k)| event_key(k))
        .collect()
}

/// A context with the ingot version and commit every event header is stamped with.
///
/// @version 1
/// @req REQ-ING-EVT-004
/// @return the stamped context
fn stamped(commit: &str) -> Context {
    let mut ctx = version_context(env!("CARGO_PKG_VERSION"));
    ctx.insert("commit", commit);
    ctx
}

/// Whether principal `p` may read the key at index `i`.
///
/// @version 1
/// @req REQ-ING-EVT-004
/// @return true when its rights on the key include read
fn reads(tables: &Tables, p: usize, i: usize) -> bool {
    tables.rights[p][i] & READ != 0
}

/// Render `template` with `ctx` into `path`.
///
/// @version 1
/// @req REQ-ING-EVT-004
/// @return Ok once written, else the render or write error
fn render(
    tera: &Tera,
    template: &str,
    ctx: &Context,
    path: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    write_generated(path, tera.render(template, ctx)?)?;
    Ok(())
}

/// Write `dm_key_events.hpp` into `dir`: a struct for every key some principal may read.
///
/// @version 1
/// @req REQ-ING-EVT-004
/// @return Ok once written, else the render or write error
fn write_structs(
    tera: &Tera,
    tables: &Tables,
    commit: &str,
    dir: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let principals = 0..tables.principals.len();
    let read_by_any = |i: usize| principals.clone().any(|p| reads(tables, p, i));
    let mut ctx = stamped(commit);
    ctx.insert("groups", &groups(&event_keys(tables, read_by_any)));
    render(
        tera,
        "dm_key_events.hpp",
        &ctx,
        &dir.join("dm_key_events.hpp"),
    )
}

/// Write principal `p`'s `dm_key_event_list_<principal>.hpp` into `dir`.
///
/// @version 1
/// @req REQ-ING-EVT-004
/// @return Ok once written, else the render or write error
fn write_list(
    tera: &Tera,
    tables: &Tables,
    commit: &str,
    (dir, p): (&Path, usize),
) -> Result<(), Box<dyn std::error::Error>> {
    let principal = &tables.principals[p].name;
    let name = ident(principal);
    let mut ctx = stamped(commit);
    ctx.insert("events", &event_keys(tables, |i| reads(tables, p, i)));
    ctx.insert("list", &EventListNames::principal(principal, &name));
    let path = dir.join(format!("dm_key_event_list_{name}.hpp"));
    render(tera, "dm_key_event_list.hpp", &ctx, &path)
}

/// Write the event struct header and every principal's event list into `out/tinyfsm/`.
///
/// @version 1
/// @req REQ-ING-EVT-004
/// @return Ok once every header is written, else the first render or write error
pub fn write(
    tera: &Tera,
    tables: &Tables,
    commit: &str,
    out: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = out.join(DIR);
    std::fs::create_dir_all(&dir)?;
    write_structs(tera, tables, commit, &dir)?;
    for p in 0..tables.principals.len() {
        write_list(tera, tables, commit, (&dir, p))?;
    }
    log::info!(
        "Generated {DIR}/dm_key_events.hpp + {} principal event lists",
        tables.principals.len()
    );
    Ok(())
}
