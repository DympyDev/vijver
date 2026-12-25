//! Exact shortcuts only. Parsing a query never starts a timer or changes a device.
use super::{Action, Item, Kind};

pub(super) fn parse(query: &str) -> Option<Item> {
    let mut parts = query.split_whitespace();
    let name = parts.next()?.to_ascii_lowercase();
    let value = parts.next()?.to_ascii_lowercase();
    if parts.next().is_some() {
        return None;
    }
    let widget = |id: &str, command: &str, args: &[&str]| Action::Widget {
        id: id.into(), command: command.into(), args: args.iter().map(|s| s.to_string()).collect(),
    };
    let (title, glyph, action) = match name.as_str() {
        "timer" if value == "cancel" => ("Cancel timer".into(), "stopwatch-cancel", widget("stopwatch", "timer", &["cancel"])),
        "timer" => {
            let minutes = value.parse::<f64>().ok()?;
            // Match the stopwatch's supported range instead of silently clamping.
            if !(0.1..=1440.0).contains(&minutes) {
                return None;
            }
            (format!("Start timer for {minutes} min"), "stopwatch-start", widget("stopwatch", "timer", &["start", &value]))
        }
        "dnd" if matches!(value.as_str(), "on" | "off") =>
            (format!("Turn Do not disturb {value}"), "qt-dnd", widget("toggles", "dnd", &[&value])),
        "volume" => {
            let percent = value.strip_suffix('%').unwrap_or(&value).parse::<u8>().ok().filter(|n| *n <= 100)?;
            (format!("Set output volume to {percent}%"), "sound", Action::Volume(percent))
        }
        _ => return None,
    };
    Some(Item {
        id: format!("quick:{name}:{value}"), title, subtitle: None, kind: Kind::Quick, icon_key: None,
        glyph: Some(glyph), keywords: "", confirm: None, action,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_commands_require_complete_in_range_values() {
        assert_eq!(parse(" TiMer  15 ").unwrap().action, Action::Widget {
            id: "stopwatch".into(), command: "timer".into(), args: vec!["start".into(), "15".into()],
        });
        assert_eq!(parse("DND ON").unwrap().action, Action::Widget {
            id: "toggles".into(), command: "dnd".into(), args: vec!["on".into()],
        });
        for valid in ["timer 0.1", "timer 1440", "timer cancel", "dnd off", "volume 100%", "volume 0"] {
            assert!(parse(valid).is_some(), "{valid}");
            assert_eq!(super::super::file_query(valid), None);
        }
        assert_eq!(parse("volume 50").unwrap().action, Action::Volume(50));
        for bad in ["timer", "timer 0", "timer NaN", "timer inf", "timer 1441", "volume 101", "volume -1", "volume 20 more", "dnd maybe", "/timer 5"] {
            assert!(parse(bad).is_none(), "{bad}");
        }
    }
}
