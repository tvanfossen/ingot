//! The tinyfsm event renderables model mode and contract mode share: one entry per event key,
//! the (namespace, class) groups of the event-struct header, and the names a (key id, event)
//! type list is declared under.

use serde::Serialize;

/// One event key, as the event templates take it.
#[derive(Debug, Serialize)]
pub(crate) struct EventKey {
    /// What a list row and a switch case name the key by: the key #define in model mode
    /// (e.g. "DM_KEY_APPLIANCE_STATUS_MODE"), the literal key ID in contract mode.
    pub(crate) define_name: String,
    /// The tinyfsm event struct (e.g. "FSM_EVENT_APPLIANCE_STATUS_MODE").
    pub(crate) fsm_event_name: String,
    /// The key's namespace and class, which group the event-struct header.
    pub(crate) namespace: String,
    pub(crate) class: String,
    /// Contract mode: whether the key is an event key (an edge) rather than a state key; the
    /// struct states it. `None` in model mode, whose structs stay empty.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) edge: Option<bool>,
}

/// One event struct of the event-struct header: its name and, in contract mode, its edge marker.
#[derive(Debug, Serialize, PartialEq)]
pub(crate) struct EventStruct {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    edge: Option<bool>,
}

/// Event structs grouped by (namespace, class) for the event-struct header.
#[derive(Debug, Serialize)]
pub(crate) struct EventGroup {
    namespace: String,
    class: String,
    /// FSM event structs in this namespace/class, in the order the keys come.
    events: Vec<EventStruct>,
}

/// Group consecutive event keys by their upper-cased (namespace, class), in the order given
/// (taken out of collect_event_keys, so contract mode groups its keys the same way).
///
/// v2: each struct with its edge marker.
/// @version 2
/// @req REQ-ING-EVT-001
/// @req REQ-ING-EVT-004
/// @req REQ-ING-EVK-004
/// @return one group per run of keys sharing a namespace and class
pub(crate) fn groups(keys: &[EventKey]) -> Vec<EventGroup> {
    let mut groups: Vec<EventGroup> = Vec::new();
    for key in keys {
        let namespace = key.namespace.to_uppercase();
        let class = key.class.to_uppercase();
        let event = EventStruct {
            name: key.fsm_event_name.clone(),
            edge: key.edge,
        };
        match groups.last_mut() {
            Some(g) if g.namespace == namespace && g.class == class => g.events.push(event),
            _ => groups.push(EventGroup {
                namespace,
                class,
                events: vec![event],
            }),
        }
    }
    groups
}

/// The names a (key id, event) type list header declares, and what its comment says it holds.
#[derive(Debug, Serialize)]
pub(crate) struct EventListNames {
    /// Include guard.
    guard: String,
    /// The alias template `NAME<KE, L>`.
    name: String,
    /// The entry count constant.
    count: String,
    /// The header defining the keys a row names, when the rows name defines.
    key_header: Option<&'static str>,
    /// The comment's first line: which keys, in which order.
    summary: String,
    /// The comment's last line: which structs.
    holds: String,
}

impl EventListNames {
    /// Model mode's names: `dm_event_list` and `dm_event_count` over the model's event keys.
    ///
    /// @version 1
    /// @req REQ-ING-EVT-003
    /// @return the names model mode's `dm_key_event_list.hpp` has always declared
    pub(crate) fn model() -> Self {
        EventListNames {
            guard: "INGOT_DM_KEY_EVENT_LIST_HPP".into(),
            name: "dm_event_list".into(),
            count: "dm_event_count".into(),
            key_header: Some("key_definitions.h"),
            summary: "Every event key paired with its generated event struct, as a type list, in model order.".into(),
            holds: "Holds exactly the keys dm_key_events.hpp emits an FSM_EVENT_ struct for.".into(),
        }
    }

    /// Contract mode's names for principal `principal` (`ident`: its C identifier part):
    /// `dm_event_list_<ident>` and `dm_event_count_<ident>` over the keys it may read.
    ///
    /// @version 1
    /// @req REQ-ING-EVT-004
    /// @return the names of that principal's list header
    pub(crate) fn principal(principal: &str, ident: &str) -> Self {
        EventListNames {
            guard: format!("INGOT_DM_KEY_EVENT_LIST_{}_HPP", ident.to_uppercase()),
            name: format!("dm_event_list_{ident}"),
            count: format!("dm_event_count_{ident}"),
            key_header: None,
            summary: format!(
                "The keys principal {principal} may read, each with its event struct, in key ID order."
            ),
            holds: "Its read grants are its event filter; each row names the key by its ID.".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// @brief An event key of `ns`.`class` with struct `ev`.
    /// v2: no edge marker.
    /// @version 2
    fn key(ns: &str, class: &str, ev: &str) -> EventKey {
        EventKey {
            define_name: format!("DM_KEY_{ev}"),
            fsm_event_name: ev.into(),
            namespace: ns.into(),
            class: class.into(),
            edge: None,
        }
    }

    #[test]
    fn each_struct_keeps_its_key_s_edge_marker() {
        let mut keys = [
            key("a", "x", "E1"),
            key("a", "x", "E2"),
            key("a", "x", "E3"),
        ];
        keys[0].edge = Some(true);
        keys[1].edge = Some(false);
        let got = groups(&keys);
        let edges: Vec<Option<bool>> = got[0].events.iter().map(|e| e.edge).collect();
        assert_eq!(edges, [Some(true), Some(false), None]);
    }

    #[test]
    fn groups_split_on_namespace_or_class_change() {
        let keys = [
            key("a", "x", "E1"),
            key("A", "X", "E2"),
            key("a", "y", "E3"),
            key("b", "y", "E4"),
            key("a", "x", "E5"),
        ];
        let got: Vec<(String, String, Vec<String>)> = groups(&keys)
            .into_iter()
            .map(|g| {
                let names = g.events.into_iter().map(|e| e.name).collect();
                (g.namespace, g.class, names)
            })
            .collect();
        let want = [
            ("A", "X", vec!["E1", "E2"]),
            ("A", "Y", vec!["E3"]),
            ("B", "Y", vec!["E4"]),
            ("A", "X", vec!["E5"]),
        ];
        let want: Vec<(String, String, Vec<String>)> = want
            .into_iter()
            .map(|(n, c, e)| {
                (
                    n.into(),
                    c.into(),
                    e.into_iter().map(String::from).collect(),
                )
            })
            .collect();
        assert_eq!(got, want);
    }
}
