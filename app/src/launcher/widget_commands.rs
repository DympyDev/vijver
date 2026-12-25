//! Discover commands once per launcher opening. IPC rechecks declarations on use.
use super::{Action, Item, Kind, score_all};
use crate::{ipc, widgets};

pub(super) fn catalog() -> Vec<Item> {
    let mut items = Vec::new();
    for id in ["stopwatch", "toggles"] {
        items.extend(entries(id, ipc::builtin_commands(id).unwrap_or_default()));
    }
    for id in widgets::command_targets() {
        if let Some(manifest) = widgets::manifest_of(&id)
            && let Ok(commands) = widgets::commands_of(&manifest)
        {
            items.extend(entries(&id, commands));
        }
    }
    items
}

fn entries(id: &str, commands: Vec<(String, String)>) -> Vec<Item> {
    commands.into_iter().map(|(command, description)| {
        let args = if id == "stopwatch" && command == "timer" { vec!["start".into()] } else { Vec::new() };
        let suffix = match (id, command.as_str()) {
            ("stopwatch", "timer") => " start",
            ("stopwatch", "label") => " (clear)",
            _ => "",
        };
        Item {
            id: format!("widget:{id}:{command}"),
            title: format!("{id} {command}{suffix}"),
            subtitle: Some(description),
            kind: Kind::Widget,
            icon_key: None,
            glyph: Some("session-sidebar"),
            keywords: "widget",
            confirm: None,
            action: Action::Widget { id: id.into(), command, args },
        }
    }).collect()
}

pub(super) fn explicit(query: &str) -> bool {
    query.split_whitespace().next().is_some_and(|s| s.eq_ignore_ascii_case("widget"))
}

/// Only attach arguments after an exact widget and command name. Never pass a
/// fuzzy search phrase, or any part of an unrelated query, to a widget.
pub(super) fn matching(items: &[Item], query: &str) -> Vec<Item> {
    let words: Vec<_> = query.split_whitespace().skip(1).collect();
    let filter = words.join(" ");
    let mut hits = Vec::new();
    for item in items {
        let Action::Widget { id, command, .. } = &item.action else { continue };
        if let [target, verb, args @ ..] = words.as_slice()
            && target.eq_ignore_ascii_case(id) && verb.eq_ignore_ascii_case(command)
        {
            if args.is_empty() {
                return vec![item.clone()];
            }
            if !ipc::valid_widget_args(id, command, args) {
                return Vec::new();
            }
            let mut hit = item.clone();
            hit.title = format!("{id} {command} {}", args.join(" "));
            hit.action = Action::Widget { id: id.clone(), command: command.clone(), args: args.iter().map(|s| s.to_string()).collect() };
            return vec![hit];
        }
        if words.len() <= 2 && score_all(&filter, &[id, command, &item.title]) >= 0.0 {
            hits.push(item.clone());
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_scoped_and_preserve_explicit_arguments() {
        let mut items = catalog();
        let manifest = serde_json::json!({"commands":{"open":"Open a ticket"}});
        items.extend(entries("tickets", widgets::commands_of(&manifest).unwrap()));
        assert_eq!(matching(&items, "widget tickets").len(), 1);
        assert_eq!(matching(&items, "widget tickets open Project A")[0].action,
            Action::Widget { id: "tickets".into(), command: "open".into(), args: vec!["Project".into(), "A".into()] });
        assert!(matching(&items, "widget tickets unknown secret").is_empty());
        assert!(matching(&items, "widget stopwatch reset now").is_empty());
        assert!(matching(&items, "widget toggles dnd maybe").is_empty());
        assert_eq!(matching(&items, "widget stopwatch timer start 15").len(), 1);
        assert_eq!(super::super::file_query("widget tickets open private"), None);
    }
}
