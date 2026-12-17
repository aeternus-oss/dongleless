//! The words the tray shows, in the Windows display language, from the Fluent files
//! in `locales/`.

use crate::connect::State;

include!(concat!(env!("OUT_DIR"), "/locales.rs"));

const FALLBACK: &str = "en";

/// The messages of one locale, compiled in by `build.rs` with English for what it lacks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texts {
    messages: &'static [(&'static str, &'static str)],
}

impl Texts {
    /// The texts for a language tag such as `es-MX`, or English when it has no locale.
    pub fn load(language: &str) -> Self {
        let tag = choose(&[language]);
        let messages = LOCALES
            .iter()
            .find(|(name, _)| *name == tag)
            .map_or(&[][..], |&(_, messages)| messages);
        Self { messages }
    }

    /// The message `key`, or the key itself when no locale has it.
    pub fn get(&self, key: &'static str) -> &'static str {
        let found = self.messages.iter().find(|(name, _)| *name == key);
        found.map_or_else(
            || {
                log::error!("The tray texts have no message {key}");
                key
            },
            |&(_, value)| value,
        )
    }

    /// The texts for the user's Windows display language.
    pub fn for_user() -> Self {
        let languages = preferred_languages();
        let languages: Vec<&str> = languages.iter().map(String::as_str).collect();
        Self::load(choose(&languages))
    }

    pub fn state_text(&self, state: State) -> &str {
        self.get(match state {
            State::Ready => "ready",
            State::Waiting => "waiting",
            State::NotInstalled => "not_installed",
            State::Error => "error",
        })
    }

    pub fn quit(&self) -> &str {
        self.get("quit")
    }

    /// The menu entry that downloads the update and restarts.
    pub fn update_available(&self) -> &str {
        self.get("update_available")
    }

    /// The menu line shown while the update downloads and installs.
    pub fn update_restart(&self) -> &str {
        self.get("update_restart")
    }

    /// The title of the message shown once after an interactive install.
    pub fn welcome_title(&self) -> &str {
        self.get("welcome_title")
    }

    /// Says where Dongleless runs and that Lovense Connect is next.
    pub fn welcome(&self) -> &str {
        self.get("welcome")
    }
}

/// Picks the locale for the user's languages, most preferred first.
pub fn choose(preferred: &[&str]) -> &'static str {
    preferred
        .iter()
        .find_map(|language| locale_for(&language.to_ascii_lowercase()))
        .unwrap_or(FALLBACK)
}

fn locale_for(language: &str) -> Option<&'static str> {
    let tags = || LOCALES.iter().map(|&(tag, _)| tag);
    let exact = |wanted: &str| tags().find(|tag| tag.eq_ignore_ascii_case(wanted));
    let base = base_of(language);
    // Simplified Chinese is the only Chinese shipped, and it must not stand in for Traditional.
    if base == "zh" {
        let simplified = ["zh-cn", "zh-sg"].contains(&language) || language.starts_with("zh-hans");
        return exact("zh-hans").filter(|_| simplified);
    }
    exact(language)
        .or_else(|| exact(base))
        .or_else(|| tags().find(|tag| base_of(tag).eq_ignore_ascii_case(base)))
}

fn base_of(tag: &str) -> &str {
    tag.split_once('-').map_or(tag, |(base, _)| base)
}

#[cfg(windows)]
fn preferred_languages() -> Vec<String> {
    crate::win32::shell::preferred_ui_languages()
}

#[cfg(not(windows))]
fn preferred_languages() -> Vec<String> {
    Vec::new()
}
