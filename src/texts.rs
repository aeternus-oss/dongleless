//! The words the tray shows, in the chosen or else the Windows display language, from the
//! Fluent files in `locales/`, which `build.rs` compiles into the program.

use crate::connect::State;

include!(concat!(env!("OUT_DIR"), "/locales.rs"));

const FALLBACK: &str = "en";

/// Where the language of the tray comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LanguageSource {
    /// The Language choice.
    Chosen,
    /// The Windows display language.
    Windows,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Texts {
    messages: &'static [(&'static str, &'static str)],
}

impl Texts {
    /// The texts for a language tag such as `es-MX`, or English when it has no locale.
    pub fn load(language: &str) -> Self {
        Self::for_tag(choose(&[language]))
    }

    /// The texts of the locale with exactly this tag, or English when there is none.
    pub fn for_tag(tag: &str) -> Self {
        let tag = locale_tags().find(|name| *name == tag).unwrap_or(FALLBACK);
        let messages = LOCALES
            .iter()
            .find(|(name, _)| *name == tag)
            .map_or(&[][..], |(_, messages)| messages);
        Self { messages }
    }

    /// The message of a `tray.ftl` key, or the key itself when there is none.
    pub fn get(&self, key: &'static str) -> &'static str {
        self.messages
            .iter()
            .find(|(name, _)| *name == key)
            .map_or_else(
                || {
                    log::error!("The tray texts have no message {key}");
                    key
                },
                |(_, value)| value,
            )
    }

    /// The texts for `choice`, or for the Windows display language when it is `None`.
    pub fn for_choice(choice: Option<&str>) -> Self {
        let languages = preferred_languages();
        let languages: Vec<&str> = languages.iter().map(String::as_str).collect();
        Self::for_tag(resolve(choice, &languages).0)
    }

    /// The texts for the user's Language choice, else their Windows display language.
    pub fn for_user() -> Self {
        Self::for_tag(user_language().0)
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

/// The tags of the shipped locales.
pub fn locale_tags() -> impl Iterator<Item = &'static str> {
    LOCALES.iter().map(|&(tag, _)| tag)
}

/// Picks the locale of the saved Language choice, else the one for the user's languages.
/// The choice may separate its parts with `_`, as Setup does.
pub fn resolve(saved: Option<&str>, preferred: &[&str]) -> (&'static str, LanguageSource) {
    if let Some(saved) = saved {
        let wanted = saved.replace('_', "-");
        if let Some(tag) = locale_tags().find(|tag| tag.eq_ignore_ascii_case(&wanted)) {
            return (tag, LanguageSource::Chosen);
        }
        log::warn!("Ignoring the unknown Language choice {saved:?}");
    }
    (choose(preferred), LanguageSource::Windows)
}

/// [`resolve`] for what is saved and what Windows prefers.
pub(crate) fn user_language() -> (&'static str, LanguageSource) {
    let languages = preferred_languages();
    let languages: Vec<&str> = languages.iter().map(String::as_str).collect();
    resolve(saved_language().as_deref(), &languages)
}

/// Picks the locale for the user's languages, most preferred first.
pub fn choose(preferred: &[&str]) -> &'static str {
    preferred
        .iter()
        .find_map(|language| locale_for(&language.to_ascii_lowercase()))
        .unwrap_or(FALLBACK)
}

fn locale_for(language: &str) -> Option<&'static str> {
    let exact = |wanted: &str| locale_tags().find(|tag| tag.eq_ignore_ascii_case(wanted));
    let base = base_of(language);
    // Simplified Chinese is the only Chinese shipped, and it must not stand in for Traditional.
    if base == "zh" {
        let simplified = ["zh-cn", "zh-sg"].contains(&language) || language.starts_with("zh-hans");
        return exact("zh-hans").filter(|_| simplified);
    }
    exact(language)
        .or_else(|| exact(base))
        .or_else(|| locale_tags().find(|tag| base_of(tag).eq_ignore_ascii_case(base)))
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

#[cfg(windows)]
fn saved_language() -> Option<String> {
    crate::win32::shell::saved_language()
}

#[cfg(not(windows))]
fn saved_language() -> Option<String> {
    None
}
