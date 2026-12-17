//! The notification area icon with its menu holding a status line, the update once one is
//! found, and Quit.
//!
//! [`Tray`] decides what Windows should show and runs on any [`Shell`], so tests drive it
//! with a fake. The real shell and its window live in `win32::shell`.

use std::cell::Cell;
use std::time::Duration;

use crate::connect::State;
use crate::texts::Texts;

/// The largest side an ICO file can declare in one byte.
const ICON_SIZE_LIMIT: u32 = 255;
/// The smallest side the glyphs stay apart at.
const ICON_SIZE_MINIMUM: u32 = 16;
/// The longest wait between two attempts to add the icon.
const RETRY_LIMIT: Duration = Duration::from_secs(60);
const CONTEXT_MENU: u32 = 0x007b;
const ICON_SELECTED: u32 = 0x0400;
const ICON_KEY_SELECTED: u32 = 0x0401;
/// The bytes of an ICO file before its image.
pub const ICO_HEADER_BYTES: usize = 6 + 16;
const BITMAP_HEADER_BYTES: u32 = 40;

/// What happened to the tray window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The window is new, or Explorer restarted and forgot the icon.
    IconMissing,
    /// The state may have changed.
    Refresh,
    /// The wait asked with [`Shell::retry_after`] is over.
    Retry,
    /// The user opened Dongleless while this one is running.
    SecondLaunch,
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

/// What the menu shows: a disabled status line, the update line when there is one, and Quit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Menu<'a> {
    pub status: &'a str,
    pub update: Option<UpdateItem<'a>>,
    pub quit: &'a str,
}

/// The menu entry the user picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Update,
    Quit,
}

/// What the user asked the program to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// Download the update, install it and restart.
    Update,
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
    /// The side of a small icon at the current DPI, in pixels.
    fn icon_size(&mut self) -> u32;
    /// Shows `image`, the bitmap of an icon file, and `tooltip`; `false` when Windows refuses.
    fn show(&mut self, action: Action, image: &[u8], tooltip: &str) -> bool;
    /// Sends [`Event::Retry`] after `delay`, replacing an earlier wait; `None` cancels it.
    fn retry_after(&mut self, delay: Option<Duration>);
    /// Shows a notification from the icon; `false` when Windows refuses.
    fn notify(&mut self, title: &str, body: &str) -> bool;
    fn remove(&mut self);
    /// Opens `menu` and returns the entry picked, if any.
    fn pick(&mut self, menu: &Menu<'_>) -> Option<Choice>;
}

/// What a notification from the icon, as version 4 sends them, asks for.
pub fn icon_event(notification: u32) -> Option<Event> {
    matches!(
        notification,
        CONTEXT_MENU | ICON_SELECTED | ICON_KEY_SELECTED
    )
    .then_some(Event::MenuRequested)
}

/// Methods take `&self` because the open menu keeps delivering events.
pub struct Tray {
    texts: Texts,
    state: Cell<State>,
    update: Cell<Update>,
    added: Cell<bool>,
    failed_adds: Cell<u32>,
}

impl Tray {
    pub fn new(texts: Texts) -> Self {
        Self {
            texts,
            state: Cell::new(State::Waiting),
            update: Cell::new(Update::None),
            added: Cell::new(false),
            failed_adds: Cell::new(0),
        }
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
                self.added.set(false);
                self.failed_adds.set(0);
                self.add(shell);
            }
            Event::Refresh => self.refresh(shell),
            Event::Retry if !self.added.get() => self.add(shell),
            Event::Retry | Event::SecondLaunch => {}
            Event::MenuRequested => return self.open_menu(shell),
            Event::CloseRequested => return Some(Request::Quit),
            Event::Destroyed => {
                shell.retry_after(None);
                shell.remove();
            }
        }
        None
    }

    fn open_menu(&self, shell: &mut dyn Shell) -> Option<Request> {
        let update = match self.update.get() {
            Update::None => None,
            Update::Offered => Some(UpdateItem::Offered(self.texts.update_available())),
            Update::Running => Some(UpdateItem::Running(self.texts.update_restart())),
        };
        let menu = Menu {
            status: self.texts.state_text(self.state.get()),
            update,
            quit: self.texts.quit(),
        };
        match shell.pick(&menu)? {
            Choice::Quit => Some(Request::Quit),
            Choice::Update if self.update.get() == Update::Offered => {
                self.update.set(Update::Running);
                Some(Request::Update)
            }
            Choice::Update => None,
        }
    }

    fn refresh(&self, shell: &mut dyn Shell) {
        if !self.added.get() || !self.draw(Action::Modify, shell) {
            self.add(shell);
        }
    }

    /// Adds the icon, or asks to try again later: Explorer may not be ready yet.
    fn add(&self, shell: &mut dyn Shell) {
        let failed = self.failed_adds.get();
        let added = self.draw(Action::Add, shell);
        self.added.set(added);
        if added {
            if failed > 0 {
                log::info!("The tray icon is shown after {failed} failed attempts");
                shell.retry_after(None);
            }
            self.failed_adds.set(0);
            return;
        }
        if failed == 0 {
            log::warn!("Cannot show the tray icon, trying again");
        }
        self.failed_adds.set(failed.saturating_add(1));
        let delay = Duration::from_secs(1 << failed.min(6)).min(RETRY_LIMIT);
        shell.retry_after(Some(delay));
    }

    fn draw(&self, action: Action, shell: &mut dyn Shell) -> bool {
        let state = self.state.get();
        let icon = state_icon(state, shell.icon_size());
        let tooltip = self.texts.state_text(state);
        shell.show(action, &icon[ICO_HEADER_BYTES..], tooltip)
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

/// A stroke of a glyph from one point to another, as fractions of the icon's side. Equal
/// points make a dot.
type Stroke = [(f64, f64); 2];

/// The mark that tells a state apart without its colour: a check mark, three dots, a dash
/// and an exclamation mark.
const fn glyph(state: State) -> &'static [Stroke] {
    match state {
        State::Ready => &[[(0.28, 0.52), (0.43, 0.67)], [(0.43, 0.67), (0.72, 0.36)]],
        State::Waiting => &[
            [(0.28, 0.5), (0.28, 0.5)],
            [(0.5, 0.5), (0.5, 0.5)],
            [(0.72, 0.5), (0.72, 0.5)],
        ],
        State::NotInstalled => &[[(0.28, 0.5), (0.72, 0.5)]],
        State::Error => &[[(0.5, 0.26), (0.5, 0.54)], [(0.5, 0.74), (0.5, 0.74)]],
    }
}

/// Half the thickness of a glyph, as a fraction of the icon's side.
const STROKE_RADIUS: f64 = 0.085;

fn distance_to((x, y): (f64, f64), [(ax, ay), (bx, by)]: Stroke) -> f64 {
    let (dx, dy) = (bx - ax, by - ay);
    let length = dx * dx + dy * dy;
    let along = if length > 0.0 {
        (((x - ax) * dx + (y - ay) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (x - ax - along * dx).hypot(y - ay - along * dy)
}

/// An ICO file holding the state's circle and white glyph on a transparent square of `size`
/// pixels, kept between 16 and 255.
pub fn state_icon(state: State, size: u32) -> Vec<u8> {
    let size = size.clamp(ICON_SIZE_MINIMUM, ICON_SIZE_LIMIT);
    let [red, green, blue] = color(state);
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

    let side = f64::from(size);
    let radius = side / 2.0 - side / 16.0;
    let center = side / 2.0;
    // Rows are stored from the bottom up.
    for y in (0..size).rev() {
        for x in 0..size {
            let (px, py) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
            let marked = glyph(state)
                .iter()
                .any(|&stroke| distance_to((px / side, py / side), stroke) <= STROKE_RADIUS);
            icon.extend(if marked {
                [255; 4]
            } else if (px - center).hypot(py - center) <= radius {
                [blue, green, red, 255]
            } else {
                [0; 4]
            });
        }
    }
    icon.resize(icon.len() + mask_bytes as usize, 0);
    icon
}
