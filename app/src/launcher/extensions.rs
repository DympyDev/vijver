//! Cards publish data, never callbacks that can inspect a user's launcher query.
//! The host supplies the owner and mount key. Only that mount can receive a pick.
use super::{Action, Item, Kind, score_all};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;

#[derive(Clone, PartialEq, Debug)]
struct Entry {
    id: String,
    title: String,
    keywords: String,
}

fn parse(data: &Value) -> Option<Vec<Entry>> {
    let rows = data.as_array()?;
    if rows.len() > 32 { return None; }
    let mut ids = HashSet::new();
    let mut entries = Vec::new();
    for row in rows {
        let id = row.get("id")?.as_str()?;
        let title = row.get("title")?.as_str()?.trim();
        let keywords = row.get("keywords").unwrap_or(&Value::Null);
        let keywords = if keywords.is_null() { "" } else { keywords.as_str()? };
        if id.is_empty() || id.len() > 64 || !ids.insert(id)
            || !id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            || title.is_empty() || title.len() > 160 || keywords.len() > 256
            || title.contains(char::is_control) || keywords.contains(char::is_control) {
            return None;
        }
        entries.push(Entry { id: id.into(), title: title.into(), keywords: keywords.into() });
    }
    Some(entries)
}

struct Card {
    name: String,
    sidebar: isize,
    entries: Vec<Entry>,
}

type Cards = BTreeMap<String, Card>;
static CARDS: Mutex<Cards> = Mutex::new(BTreeMap::new());

fn changed() {
    use std::sync::atomic::{AtomicU64, Ordering};
    static REVISION: AtomicU64 = AtomicU64::new(0);
    crate::hub::publish("launcher-results", &(REVISION.fetch_add(1, Ordering::Relaxed) + 1));
}

pub(crate) fn mount(key: &str, name: &str, sidebar: isize) {
    CARDS.lock().unwrap().insert(key.into(), Card { name: name.into(), sidebar, entries: Vec::new() });
}

pub(crate) fn unmount(key: &str) {
    if CARDS.lock().unwrap().remove(key).is_some_and(|c| !c.entries.is_empty()) {
        changed();
    }
}

pub(crate) fn replace(key: &str, data: &Value) {
    let Some(entries) = parse(data) else { return };
    let mut cards = CARDS.lock().unwrap();
    let Some(card) = cards.get_mut(key) else { return };
    if card.entries != entries {
        card.entries = entries;
        drop(cards);
        changed();
    }
}

pub(super) fn current(key: &str, id: &str) -> bool {
    CARDS.lock().unwrap().get(key).is_some_and(|c| c.entries.iter().any(|e| e.id == id))
}

fn search(cards: &Cards, query: &str, sidebar: Option<isize>) -> Vec<Item> {
    let mut seen = HashSet::new();
    let mut hits = Vec::new();
    // One result per widget and id, preferring the card on the launcher's screen.
    let mut ordered: Vec<_> = cards.iter().collect();
    ordered.sort_by_key(|(_, c)| Some(c.sidebar) != sidebar);
    for (key, card) in ordered {
        for entry in &card.entries {
            if !seen.insert((&card.name, &entry.id)) { continue; }
            let score = score_all(query, &[&entry.title, &entry.keywords, &card.name]);
            if score < 0.0 { continue; }
            hits.push((score, Item {
                id: format!("extension:{}:{}", card.name, entry.id),
                title: format!("{} · {}", card.name, entry.title),
                subtitle: None, kind: Kind::Extension, icon_key: None, glyph: Some("session-sidebar"),
                keywords: "", confirm: None,
                action: Action::Extension { key: key.clone(), id: entry.id.clone() },
            }));
        }
    }
    hits.sort_by(|a, b| b.0.total_cmp(&a.0));
    hits.into_iter().take(50).map(|(_, item)| item).collect()
}

pub(super) fn results(query: &str, sidebar: Option<isize>) -> Vec<Item> {
    search(&CARDS.lock().unwrap(), query, sidebar)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn bounded_lists_reject_duplicates_and_malformed_results() {
        let row = json!({"title":"Build","id":"build"});
        assert!(parse(&json!([row, row])).is_none());
        assert!(parse(&json!(vec![row; 33])).is_none());
        for bad in [json!({"id":"x"}), json!({"id":"a:b","title":"a"}), json!({"id":"ok","title":"a\nb"}),
            json!({"id":"ok","title":"a","keywords":["b"]}), json!({"id":"ok","title":"x".repeat(161)})] {
            assert!(parse(&json!([bad])).is_none());
        }
    }

    #[test]
    fn results_are_scoped_to_the_publishing_card_and_expire_on_unmount() {
        let rows = json!([{"id":"one","title":"Run tests","keywords":"ci","action":"shutdown"}]);
        let keys = ["test-provider@1#old", "test-provider@2#new"];
        for (i, key) in keys.iter().enumerate() {
            mount(key, "test-provider", i as isize + 1);
            replace(key, &rows);
        }
        let hits = results("ci", Some(2));
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].action, Action::Extension { key: keys[1].into(), id: "one".into() });
        assert!(results("unrelated", None).is_empty());
        unmount(keys[1]);
        replace(keys[1], &rows);
        assert!(!current(keys[1], "one"));
        assert!(current(keys[0], "one"));
        replace(keys[0], &json!([]));
        assert!(results("", None).is_empty());
        unmount(keys[0]);
    }
}
