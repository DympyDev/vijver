//! Application strings are selected once at startup. CLI verbs, file formats,
//! widget IDs and exported diagnostics always keep their stable names.
use std::sync::OnceLock;
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, PartialEq, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Nl,
    System,
}

impl Language {
    pub fn id(self) -> &'static str {
        match self { Self::En => "en", Self::Nl => "nl", Self::System => "system" }
    }

    fn resolve(self, windows_language: u16) -> Self {
        match self {
            // PRIMARYLANGID, including Dutch (Belgium) and Dutch (Netherlands).
            Self::System if windows_language & 0x03ff == 0x13 => Self::Nl,
            Self::System => Self::En,
            explicit => explicit,
        }
    }
}

static LANGUAGE: OnceLock<Language> = OnceLock::new();

pub fn init(language: Language) {
    let windows = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
    let _ = LANGUAGE.set(language.resolve(windows));
}

// Keep the translations together. Incomplete rows fail to compile and adding
// a language requires an explicit selection or English fallback.
macro_rules! catalog {
    ($($key:ident => ($en:literal, $nl:literal)),+ $(,)?) => {
        #[derive(Clone, Copy, Debug)]
        pub enum Msg { $($key),+ }

        impl Msg {
            pub fn text(self) -> &'static str {
                self.translate(*LANGUAGE.get().unwrap_or(&Language::En))
            }

            fn translate(self, language: Language) -> &'static str {
                match self { $(Self::$key => if language == Language::Nl { $nl } else { $en }),+ }
            }
        }

        #[cfg(test)]
        const MESSAGES: &[Msg] = &[$(Msg::$key),+];
    };
}

catalog! {
    Settings => ("Settings", "Instellingen"),
    Updates => ("Updates", "Updates"),
    ThemeEditor => ("Theme editor", "Thema-editor"),
    Appearance => ("Appearance", "Uiterlijk"),
    Displays => ("Displays", "Beeldschermen"),
    Sidebar => ("Sidebar", "Zijbalk"),
    System => ("System", "Systeem"),
    Information => ("Information", "Informatie"),
    Diagnostics => ("Diagnostics", "Diagnose"),
    Welcome => ("Welcome to Vijver", "Welkom bij Vijver"),
    Recovery => ("Backups and transfer", "Back-ups en overdracht"),
    LanguageLabel => ("Interface language", "Taal van de interface"),
    RestartHint => ("After restart", "Na herstart"),
    Back => ("Back", "Terug"),
    ClosePage => ("Close page", "Pagina sluiten"),
    Intro => ("The sidebar reserves an edge of your screen. The gear opens Settings. Press Esc to go back.", "De zijbalk staat aan de rand op je scherm. Open de instellingen met het tandwiel. Druk op Esc om terug te gaan."),
    Desktop => ("Your desktop", "Je bureaublad"),
    Permissions => ("Permissions", "Machtigingen"),
    NotificationsHelp => ("Notifications need Windows package identity and your permission. Diagnostics shows the setup steps and any shortcut conflicts.", "Meldingen vereisen een Windows-pakketidentiteit en je toestemming. In Diagnose vind je de stappen en eventuele conflicten tussen sneltoetsen."),
    ChooseHelp => ("Choose widgets and screens in Sidebar. Review permissions before allowing a widget to run programs on your PC.", "Kies widgets en schermen in Zijbalk. Controleer de machtigingen voordat je een widget programma’s laat starten op je pc."),
    CheckConnections => ("Check connections", "Verbindingen controleren"),
    ChooseWidgets => ("Choose widgets", "Widgets kiezen"),
    Start => ("Get started", "Aan de slag"),
    Taskbar => ("Windows taskbar", "Windows-taakbalk"),
    AutoHide => ("Optional auto-hide", "Automatisch verbergen"),
    Launcher => ("Launcher", "Starter"),
    Overview => ("Workspace overview", "Werkruimteoverzicht"),
    Disabled => ("disabled", "uit"),
    Connected => ("connected", "verbonden"),
    Unavailable => ("unavailable", "niet beschikbaar"),
    Detecting => ("Detecting window manager…", "Vensterbeheer detecteren…"),
    SafeMode => ("Vijver safe mode", "Vijver veilige modus"),
    SafeIntro => ("This window uses the bundled theme. Widgets and shell services stay off. Your settings only change if you confirm a restore.", "Dit venster gebruikt het ingebouwde thema. Widgets en shellservices blijven uit. Je instellingen veranderen pas als je het herstel bevestigt."),
    SavedConfig => ("Saved configuration", "Opgeslagen instellingen"),
    SafeHelp => ("Fix any errors in config.toml. To isolate a theme or widget, move its file or folder out of the settings folder. Close this window and start Vijver normally to try again.", "Herstel fouten in config.toml. Verplaats een verdacht thema of een widget uit de instellingenmap. Sluit dit venster en start Vijver opnieuw."),
    CheckAgain => ("Check again", "Opnieuw controleren"),
    Close => ("Close", "Sluiten"),
    SettingsFolder => ("Settings folder", "Instellingenmap"),
    OpenLog => ("Open log", "Logboek openen"),
    ExportReport => ("Export diagnostic report", "Diagnoserapport exporteren"),
    ReportInfo => ("Includes version, status and counts. Excludes logs, file paths and personal settings.", "Bevat versie, status en aantallen. Logboeken, bestandspaden en persoonlijke instellingen blijven privé."),
    RestoreSettings => ("Restore settings", "Instellingen herstellen"),
    RestoreHelp => ("Vijver keeps the ten latest valid settings files, including the current one. Named snapshots stay until you remove them. Choose a previous version below.", "Vijver bewaart de laatste tien geldige versies, inclusief de huidige. Benoemde kopieën blijven bewaard tot je ze verwijdert. Kies hieronder een eerdere versie."),
    Refresh => ("Refresh list", "Lijst vernieuwen"),
    OpenBackups => ("Open backups", "Back-ups openen"),
    Empty => ("No earlier valid settings found.", "Geen eerdere geldige instellingen gevonden."),
    Restore => ("Restore", "Herstellen"),
    Cancel => ("Cancel", "Annuleren"),
    ConfirmRestore => ("Confirm restore", "Herstel bevestigen"),
    ConfirmHelp => ("Replace config.toml and keep a copy of the current file?", "config.toml vervangen en een kopie van het huidige bestand bewaren?"),
    Reading => ("Reading config.toml…", "config.toml lezen…"),
    Valid => ("Valid configuration", "Geldige instellingen"),
    SavedTheme => ("Saved theme", "Opgeslagen thema"),
    ExternalWidgets => ("External widgets", "Externe widgets"),
    NoWidgets => ("none", "geen"),
    Working => ("Working…", "Bezig…"),
    Saved => ("Saved", "Opgeslagen"),
    GettingStarted => ("Getting started", "Aan de slag"),
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolves_windows_language_and_explicit_overrides() {
        assert_eq!(Language::System.resolve(0x0413), Language::Nl);
        assert_eq!(Language::System.resolve(0x0813), Language::Nl);
        assert_eq!(Language::System.resolve(0x040c), Language::En);
        assert_eq!(Language::En.resolve(0x0413), Language::En);
        assert_eq!(Language::Nl.resolve(0x0409), Language::Nl);
        assert_eq!(crate::config::validate("").unwrap().language, Language::En);
        for lang in [Language::En, Language::Nl, Language::System] {
            assert_eq!(crate::config::validate(&format!("language='{}'", lang.id())).unwrap().language, lang);
        }
        assert!(crate::config::validate("language='typo'").is_err());
    }

    #[test]
    fn catalogs_have_nonempty_accessible_labels() {
        for msg in MESSAGES {
            for lang in [Language::En, Language::Nl] {
                assert!(!msg.translate(lang).trim().is_empty(), "{msg:?}");
            }
        }
        assert_eq!(Msg::ConfirmRestore.translate(Language::Nl), "Herstel bevestigen");
        assert_ne!(Msg::Restore.translate(Language::En), Msg::ConfirmRestore.translate(Language::En));
    }
}
