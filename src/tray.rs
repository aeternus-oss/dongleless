//! The notification area icon with its menu holding a status line, the update once one is
//! found, and Quit.
//!
//! [`Tray`] decides what Windows should show and runs on any [`Shell`], so tests drive it
//! with a fake. The real shell and its window live in `win32::shell`.

use std::cell::Cell;
use std::io;
use std::time::Duration;

use crate::connect::State;
use crate::texts::Texts;

/// The bytes of an ICO file before its image.
pub const ICO_HEADER_BYTES: usize = 6 + 16;
const BITMAP_HEADER_BYTES: u32 = 40;
const LONGEST_RETRY: Duration = Duration::from_secs(60);

/// The Locale tags in the order of the Language submenu, each with its own name, which is
/// never translated.
const LOCALE_NAMES: [(&str, &str); 12] = [
    ("en", "English"),
    ("es", "Español"),
    ("pt-BR", "Português (Brasil)"),
    ("ru", "Русский"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("ja", "日本語"),
    ("it", "Italiano"),
    ("pl", "Polski"),
    ("ko", "한국어"),
    ("zh-Hans", "简体中文"),
    ("ro", "Română"),
];

const WM_CONTEXTMENU: u32 = 0x007b;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONUP: u32 = 0x0205;
const NIN_SELECT: u32 = 0x0400;
const NIN_KEYSELECT: u32 = 0x0401;

/// Whether the icon's mouse or keyboard `message` asks for the menu. Notification version 4
/// also sends the button messages, so only its own ones count then.
pub const fn opens_menu(version_4: bool, message: u32) -> bool {
    if version_4 {
        matches!(message, WM_CONTEXTMENU | NIN_SELECT | NIN_KEYSELECT)
    } else {
        matches!(message, WM_LBUTTONUP | WM_RBUTTONUP)
    }
}

/// What happened to the tray window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The window is new, or Explorer restarted and forgot the icon.
    IconMissing,
    /// The state may have changed.
    Refresh,
    /// The delay asked with [`Shell::retry_after`] has passed.
    RetryDue,
    /// Dongleless was opened again while this instance runs.
    SecondInstance,
    MenuRequested,
    /// Something asked the window to close.
    CloseRequested,
    Destroyed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Add,
    Modify,
}

/// The update line of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateItem<'a> {
    /// An entry that installs the update when picked.
    Offered(&'a str),
    /// A disabled line while the update downloads and installs.
    Running(&'a str),
}

/// An entry of the Language submenu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LanguageItem<'a> {
    /// The Locale tag, or `None` to follow Windows.
    pub tag: Option<&'static str>,
    pub label: &'a str,
    pub checked: bool,
}

/// What the menu shows: a disabled status line, the update line when there is one, the
/// Language submenu and Quit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Menu<'a> {
    pub status: &'a str,
    pub update: Option<UpdateItem<'a>>,
    pub language_title: &'a str,
    pub languages: &'a [LanguageItem<'a>],
    pub quit: &'a str,
}

/// The menu entry the user picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Update,
    /// A Language submenu entry, `None` being "Same as Windows".
    Language(Option<&'static str>),
    Quit,
}

/// What the user asked the program to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// Download the update, install it and restart.
    Update,
    /// Save the Language choice, `None` to follow Windows, and switch to it.
    Language(Option<&'static str>),
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Update {
    None,
    Offered,
    Running,
}

/// The notification area operations of one window.
pub trait Shell {
    /// The side in pixels of a small icon at the current DPI.
    fn icon_size(&self) -> u32;
    /// Shows `image`, the bitmap of an icon file, and `tooltip`; `false` when Windows refuses.
    fn show_icon(&mut self, action: Action, image: &[u8], tooltip: &str) -> bool;
    /// Sends [`Event::RetryDue`] once `delay` has passed.
    fn retry_after(&mut self, delay: Duration);
    /// Shows a notification from the icon; `false` when Windows refuses.
    fn notify(&mut self, title: &str, body: &str) -> bool;
    fn remove(&mut self);
    /// Opens `menu` and returns the entry picked, if any.
    fn pick(&mut self, menu: &Menu<'_>) -> Option<Choice>;
}

/// Methods take `&self` because the open menu keeps delivering events.
pub struct Tray {
    texts: Cell<Texts>,
    /// The Language choice, `None` while Windows is followed.
    chosen: Cell<Option<&'static str>>,
    state: Cell<State>,
    update: Cell<Update>,
    added: Cell<bool>,
    refused_adds: Cell<u32>,
}

impl Tray {
    pub fn new(texts: Texts) -> Self {
        Self {
            texts: Cell::new(texts),
            chosen: Cell::new(None),
            state: Cell::new(State::Waiting),
            update: Cell::new(Update::None),
            added: Cell::new(false),
            refused_adds: Cell::new(0),
        }
    }

    /// Switches the texts and checks `chosen` in the Language submenu; [`Event::Refresh`]
    /// shows the new tooltip.
    pub fn use_texts(&self, texts: Texts, chosen: Option<&'static str>) {
        self.texts.set(texts);
        self.chosen.set(chosen);
    }

    /// Applies a Language submenu pick: saves `choice`, switches to `texts` and refreshes
    /// the tooltip. The pick applies to this run even when `save` fails.
    pub fn apply_language(
        &self,
        choice: Option<&'static str>,
        texts: Texts,
        save: impl FnOnce(Option<&str>) -> io::Result<()>,
        shell: &mut dyn Shell,
    ) -> io::Result<()> {
        let saved = save(choice);
        self.use_texts(texts, choice);
        self.refresh(shell);
        saved
    }

    /// The texts in use now.
    pub fn texts(&self) -> Texts {
        self.texts.get()
    }

    /// Remembers the state; [`Event::Refresh`] shows it.
    pub fn set_state(&self, state: State) {
        self.state.set(state);
    }

    /// Adds the update entry to the menu, unless the update is already running.
    pub fn offer_update(&self) {
        if self.update.get() != Update::Running {
            self.update.set(Update::Offered);
        }
    }

    /// Offers the update again after it could not run.
    pub fn update_failed(&self) {
        self.update.set(Update::Offered);
    }

    /// Reacts to `event` and returns what the user asked for, if anything.
    pub fn handle(&self, event: Event, shell: &mut dyn Shell) -> Option<Request> {
        match event {
            Event::IconMissing => {
                self.refused_adds.set(0);
                self.add(shell);
            }
            Event::Refresh => self.refresh(shell),
            Event::RetryDue if !self.added.get() => self.add(shell),
            Event::RetryDue | Event::SecondInstance => {}
            Event::MenuRequested => return self.open_menu(shell),
            Event::CloseRequested => return Some(Request::Quit),
            Event::Destroyed => shell.remove(),
        }
        None
    }

    fn open_menu(&self, shell: &mut dyn Shell) -> Option<Request> {
        let texts = self.texts.get();
        let update = match self.update.get() {
            Update::None => None,
            Update::Offered => Some(UpdateItem::Offered(texts.update_available())),
            Update::Running => Some(UpdateItem::Running(texts.update_restart())),
        };
        let chosen = self.chosen.get();
        let same_as_windows = (None, texts.get("language-windows"));
        let locales = LOCALE_NAMES.map(|(tag, name)| (Some(tag), name));
        let languages: Vec<LanguageItem<'_>> = std::iter::once(same_as_windows)
            .chain(locales)
            .map(|(tag, label)| LanguageItem {
                tag,
                label,
                checked: tag == chosen,
            })
            .collect();
        let menu = Menu {
            status: texts.state_text(self.state.get()),
            update,
            language_title: texts.get("language"),
            languages: &languages,
            quit: texts.quit(),
        };
        match shell.pick(&menu)? {
            Choice::Quit => Some(Request::Quit),
            Choice::Language(tag) => Some(Request::Language(tag)),
            Choice::Update if self.update.get() == Update::Offered => {
                self.update.set(Update::Running);
                Some(Request::Update)
            }
            Choice::Update => None,
        }
    }

    fn refresh(&self, shell: &mut dyn Shell) {
        if !self.added.get() || !self.show(Action::Modify, shell) {
            self.add(shell);
        }
    }

    /// Adds the icon, asking to be called again later when Windows refuses, as it does while
    /// Explorer is still starting.
    fn add(&self, shell: &mut dyn Shell) {
        let added = self.show(Action::Add, shell);
        self.added.set(added);
        if added {
            self.refused_adds.set(0);
            return;
        }
        let refused = self.refused_adds.get();
        if refused == 0 {
            log::warn!("Cannot show the tray icon; trying again");
        }
        self.refused_adds.set(refused.saturating_add(1));
        let delay = Duration::from_secs(1 << refused.min(6));
        shell.retry_after(delay.min(LONGEST_RETRY));
    }

    fn show(&self, action: Action, shell: &mut dyn Shell) -> bool {
        let state = self.state.get();
        let icon = state_icon(state, shell.icon_size());
        let texts = self.texts.get();
        let tooltip = texts.state_text(state);
        shell.show_icon(action, &icon[ICO_HEADER_BYTES..], tooltip)
    }
}

/// The red, green and blue of the icon for a state.
pub const fn color(state: State) -> [u8; 3] {
    match state {
        State::Ready => [0x2e, 0x9e, 0x44],
        State::Waiting => [0xe0, 0xa1, 0x00],
        State::NotInstalled => [0x8a, 0x8a, 0x8a],
        State::Error => [0xc6, 0x28, 0x28],
    }
}

// The mark of `assets/dongleless.svg`, in the units of its 256 square.
const CANVAS: f64 = 256.0;
const SQUARE_HALF: f64 = 120.0;
const SQUARE_CORNER: f64 = 56.0;
const GRADIENT_FROM: [u8; 3] = [0xff, 0x5f, 0xa8];
const GRADIENT_TO: [u8; 3] = [0xd0, 0x14, 0x6e];
const DOT_RADIUS: f64 = 24.0;
const WAVE_HALF_WIDTH: f64 = 11.0;
/// The radius of each wave and where it ends, from the centre.
const WAVES: [(f64, f64, f64); 2] = [(62.0, 43.68, 44.0), (104.0, 74.0, 72.0)];
const WHITE: [u8; 3] = [0xff; 3];

const BADGE_CENTER: f64 = 190.0;
const BADGE_RADIUS: f64 = 64.0;
const BADGE_RING: f64 = 2.0;
/// Samples per pixel along each axis, which smooths the edges.
const SAMPLES: u32 = 4;

/// An ICO file holding the mark with the badge of `state`, `size` pixels square, at most 255.
pub fn state_icon(state: State, size: u32) -> Vec<u8> {
    let pixel_bytes = size * size * 4;
    // The alpha channel decides transparency, so the 1-bit mask stays empty; its rows pad
    // to 4 bytes.
    let mask_bytes = size.div_ceil(32) * 4 * size;
    let image_bytes = BITMAP_HEADER_BYTES + pixel_bytes + mask_bytes;

    let mut icon = Vec::with_capacity(ICO_HEADER_BYTES + image_bytes as usize);
    for field in [0u16, 1, 1] {
        icon.extend(field.to_le_bytes());
    }
    let side = size as u8;
    icon.extend([side, side, 0, 0]);
    for field in [1u16, 32] {
        icon.extend(field.to_le_bytes());
    }
    for field in [image_bytes, ICO_HEADER_BYTES as u32] {
        icon.extend(field.to_le_bytes());
    }

    // The height covers the colour bitmap and the mask.
    for field in [BITMAP_HEADER_BYTES, size, size * 2] {
        icon.extend(field.to_le_bytes());
    }
    for field in [1u16, 32] {
        icon.extend(field.to_le_bytes());
    }
    icon.extend([0; 24]);

    for y in (0..size).rev() {
        for x in 0..size {
            icon.extend(sample_pixel(state, x, y, size));
        }
    }
    icon.resize(icon.len() + mask_bytes as usize, 0);
    icon
}

/// The blue, green, red and alpha of the pixel counted from the top left.
fn sample_pixel(state: State, x: u32, y: u32, size: u32) -> [u8; 4] {
    let unit = CANVAS / f64::from(size);
    let step = 1.0 / f64::from(SAMPLES);
    let mut sum = [0u32; 3];
    let mut covered = 0u32;
    for row in 0..SAMPLES {
        for column in 0..SAMPLES {
            let sample_x = (f64::from(x) + (f64::from(column) + 0.5) * step) * unit;
            let sample_y = (f64::from(y) + (f64::from(row) + 0.5) * step) * unit;
            if let Some(colour) = colour_at(state, sample_x, sample_y) {
                covered += 1;
                for (total, channel) in sum.iter_mut().zip(colour) {
                    *total += u32::from(channel);
                }
            }
        }
    }
    if covered == 0 {
        return [0; 4];
    }
    let [red, green, blue] = sum.map(|total| (total / covered) as u8);
    let alpha = (covered * 255 / (SAMPLES * SAMPLES)) as u8;
    [blue, green, red, alpha]
}

/// The colour of a point of the canvas, or `None` where it is transparent.
fn colour_at(state: State, x: f64, y: f64) -> Option<[u8; 3]> {
    let (badge_x, badge_y) = (x - BADGE_CENTER, y - BADGE_CENTER);
    let from_badge = badge_x.hypot(badge_y);
    if from_badge <= BADGE_RADIUS {
        let glyph = in_glyph(state, badge_x / BADGE_RADIUS, badge_y / BADGE_RADIUS);
        return Some(if glyph { WHITE } else { color(state) });
    }
    if from_badge <= BADGE_RADIUS + BADGE_RING {
        return Some(WHITE);
    }
    mark_at(x, y)
}

fn mark_at(x: f64, y: f64) -> Option<[u8; 3]> {
    let (from_x, from_y) = ((x - CANVAS / 2.0).abs(), (y - CANVAS / 2.0).abs());
    let inner = SQUARE_HALF - SQUARE_CORNER;
    if (from_x - inner).max(0.0).hypot((from_y - inner).max(0.0)) > SQUARE_CORNER {
        return None;
    }
    let from_center = from_x.hypot(from_y);
    let on_wave = WAVES.iter().any(|&(radius, end_x, end_y)| {
        // The waves mirror each other, so one quarter describes all four.
        let distance = if from_y * end_x <= from_x * end_y {
            (from_center - radius).abs()
        } else {
            (from_x - end_x).hypot(from_y - end_y)
        };
        distance <= WAVE_HALF_WIDTH
    });
    if on_wave || from_center <= DOT_RADIUS {
        return Some(WHITE);
    }
    let along = ((x + y - 16.0) / 480.0).clamp(0.0, 1.0);
    Some(std::array::from_fn(|channel| {
        let (from, to) = (
            f64::from(GRADIENT_FROM[channel]),
            f64::from(GRADIENT_TO[channel]),
        );
        (from + (to - from) * along).round() as u8
    }))
}

/// Whether a point, in badge radii from its centre, is on the glyph of `state`: a check,
/// an hourglass, a dash or a cross.
fn in_glyph(state: State, x: f64, y: f64) -> bool {
    const STROKE_HALF_WIDTH: f64 = 0.16;
    let near = |from, to| distance_to_segment((x, y), from, to) <= STROKE_HALF_WIDTH;
    match state {
        State::Ready => near((-0.5, 0.0), (-0.15, 0.36)) || near((-0.15, 0.36), (0.5, -0.32)),
        State::Waiting => y.abs() <= 0.56 && x.abs() <= (0.95 * y.abs()).max(0.12),
        State::NotInstalled => near((-0.5, 0.0), (0.5, 0.0)),
        State::Error => near((-0.38, -0.38), (0.38, 0.38)) || near((0.38, -0.38), (-0.38, 0.38)),
    }
}

fn distance_to_segment(point: (f64, f64), from: (f64, f64), to: (f64, f64)) -> f64 {
    let (along_x, along_y) = (to.0 - from.0, to.1 - from.1);
    let (x, y) = (point.0 - from.0, point.1 - from.1);
    let length = along_x * along_x + along_y * along_y;
    let part = ((x * along_x + y * along_y) / length).clamp(0.0, 1.0);
    (x - part * along_x).hypot(y - part * along_y)
}
