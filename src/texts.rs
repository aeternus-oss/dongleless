//! The words the tray shows, in the Windows display language, from the Fluent files
//! in `locales/`.

use fluent_bundle::{FluentBundle, FluentResource};
use unic_langid::LanguageIdentifier;

use crate::connect::State;

include!(concat!(env!("OUT_DIR"), "/locales.rs"));

const FALLBACK: &str = "en";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texts {
    ready: String,
    waiting: String,
    not_installed: String,
    error: String,
    quit: String,
    update_available: String,
    update_restart: String,
    welcome_title: String,
    welcome: String,
}

impl Texts {
    /// The texts for a language tag such as `es-MX`, or English when it has no locale.
    pub fn load(language: &str) -> Self {
        let tag = choose(&[language]);
        Self::from_ftl(source(FALLBACK), source(tag))
    }

    /// The texts of `translation`, with `english` for whatever it lacks.
    pub fn from_ftl(english: &str, translation: &str) -> Self {
        let mut bundle = FluentBundle::new(vec![LanguageIdentifier::default()]);
        bundle.set_use_isolating(false);
        for text in [english, translation] {
            // A message Fluent cannot read is left out, so the others are still shown.
            let resource =
                FluentResource::try_new(text.to_owned()).unwrap_or_else(|(read, errors)| {
                    log::error!("Cannot read the tray texts: {errors:?}");
                    read
                });
            bundle.add_resource_overriding(resource);
        }
        let message = |key: &str| {
            let Some(pattern) = bundle.get_message(key).and_then(|message| message.value()) else {
                log::error!("The tray texts have no message {key}");
                return key.to_owned();
            };
            let mut errors = Vec::new();
            let value = bundle.format_pattern(pattern, None, &mut errors);
            if !errors.is_empty() {
                log::error!("Cannot format the message {key}: {errors:?}");
            }
            value.into_owned()
        };
        Self {
            ready: message("ready"),
            waiting: message("waiting"),
            not_installed: message("not_installed"),
            error: message("error"),
            quit: message("quit"),
            update_available: message("update_available"),
            update_restart: message("update_restart"),
            welcome_title: message("welcome_title"),
            welcome: message("welcome"),
        }
    }

    /// The texts for the user's Windows display language.
    pub fn for_user() -> Self {
        let languages = preferred_languages();
        let languages: Vec<&str> = languages.iter().map(String::as_str).collect();
        Self::load(choose(&languages))
    }

    pub fn state_text(&self, state: State) -> &str {
        match state {
            State::Ready => &self.ready,
            State::Waiting => &self.waiting,
            State::NotInstalled => &self.not_installed,
            State::Error => &self.error,
        }
    }

    pub fn quit(&self) -> &str {
        &self.quit
    }

    /// The menu entry that downloads the update and restarts.
    pub fn update_available(&self) -> &str {
        &self.update_available
    }

    /// The menu line shown while the update downloads and installs.
    pub fn update_restart(&self) -> &str {
        &self.update_restart
    }

    /// The title of the message shown once after an interactive install.
    pub fn welcome_title(&self) -> &str {
        &self.welcome_title
    }

    /// Says where Dongleless runs and that Lovense Connect is next.
    pub fn welcome(&self) -> &str {
        &self.welcome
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

fn source(tag: &str) -> &'static str {
    LOCALES
        .iter()
        .find(|(name, _)| *name == tag)
        .map_or("", |(_, text)| text)
}

#[cfg(windows)]
fn preferred_languages() -> Vec<String> {
    crate::win32::shell::preferred_ui_languages()
}

#[cfg(not(windows))]
fn preferred_languages() -> Vec<String> {
    Vec::new()
}
