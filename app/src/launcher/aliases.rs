//! An alias selects a real launcher action. Never evaluate shell text, recurse,
//! or turn a missing target into a fuzzy match or web search.
use super::{Action, Item, quick, widget_commands};
use crate::config::LauncherConfig;

pub(super) fn lookup<'a>(config: &'a LauncherConfig, query: &str) -> Option<&'a str> {
    if config.aliases.is_empty() { return None; }
    config.aliases.get(&query.trim().to_ascii_lowercase()).map(String::as_str)
}

pub(super) fn resolve(target: &str, commands: &[Item]) -> Option<Item> {
    let target = target.trim();
    if let Some(item) = quick::parse(target) {
        return Some(item);
    }
    if widget_commands::explicit(target) {
        let mut words = target.split_whitespace().skip(1);
        let (id, verb) = (words.next()?, words.next()?);
        let hit = widget_commands::matching(commands, target).into_iter().next()?;
        return matches!(&hit.action, Action::Widget { id: name, command, .. }
            if name.eq_ignore_ascii_case(id) && command.eq_ignore_ascii_case(verb)).then_some(hit);
    }
    // Keep the original item and its confirmation prompt for session commands.
    let id = if target.contains(':') { target.to_owned() } else { format!("cmd:{target}") };
    commands.iter().find(|i| i.id == id && !matches!(i.action, Action::Widget { .. })).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_are_exact_and_preserve_confirmations() {
        let cfg = crate::config::validate("[launcher.aliases]\nfocus = 'timer 25'\nbye = 'shutdown'").unwrap();
        let mut commands = super::super::commands("", &Default::default());
        commands.extend(widget_commands::catalog());
        let target = lookup(&cfg.launcher, " FOCUS ").unwrap();
        assert_eq!(resolve(target, &commands), quick::parse("timer 25"));
        assert!(lookup(&cfg.launcher, "focus more").is_none());
        let shutdown = resolve("shutdown", &commands).unwrap();
        assert_eq!(shutdown.action, Action::System("shutdown"));
        assert!(shutdown.confirm.is_some());
        assert!(resolve("widget stopwatch timer start 5", &commands).is_some());
        for bad in ["shutdown now", "widget stopwatch res", "widget stopwatch", "focus", "cmd.exe /c test", "volume 120"] {
            assert!(resolve(bad, &commands).is_none(), "{bad}");
        }
        for bad in ["widget='timer 5'", "Focus='timer 5'", "empty=' '", "'two words'='timer 5'"] {
            assert!(crate::config::validate(&format!("[launcher.aliases]\n{bad}")).is_err());
        }
    }
}
