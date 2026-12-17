//! The notification area icon with its menu holding a status line, the update once one is
//! found, and Quit.
//!
//! [`Tray`] decides what Windows should show and runs on any [`Shell`], so tests drive it
//! with a fake. The real shell and its window live in `win32::shell`.

use std::cell::Cell;

use crate::connect::State;
use crate::texts::Texts;

pub const ICON_SIZE: u32 = 32;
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
    /// Shows `image`, the bitmap of an icon file, and `tooltip`; `false` when Windows refuses.
    fn notify(&mut self, action: Action, image: &[u8], tooltip: &str) -> bool;
    fn remove(&mut self);
    /// Opens `menu` and returns the entry picked, if any.
    fn pick(&mut self, menu: &Menu<'_>) -> Option<Choice>;
}

/// Methods take `&self` because the open menu keeps delivering events.
pub struct Tray {
    texts: Texts,
    state: Cell<State>,
    update: Cell<Update>,
}

impl Tray {
    pub fn new(texts: Texts) -> Self {
        Self {
            texts,
            state: Cell::new(State::Waiting),
            update: Cell::new(Update::None),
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
            Event::IconMissing => self.show(Action::Add, shell),
            Event::Refresh => self.show(Action::Modify, shell),
            Event::MenuRequested => return self.open_menu(shell),
            Event::CloseRequested => return Some(Request::Quit),
            Event::Destroyed => shell.remove(),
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

    fn show(&self, action: Action, shell: &mut dyn Shell) {
        let state = self.state.get();
        let icon = circle_icon(color(state), ICON_SIZE);
        let tooltip = self.texts.state_text(state);
        if !shell.notify(action, &icon[ICO_HEADER_BYTES..], tooltip) {
            // Explorer may not be running yet; it announces itself and the icon is added then.
            log::warn!("Cannot show the tray icon");
        }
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

/// An ICO file holding a filled circle on a transparent square of `size` pixels, at most 255.
pub fn circle_icon([red, green, blue]: [u8; 3], size: u32) -> Vec<u8> {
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

    let radius = f64::from(size) / 2.0 - f64::from(size) / 16.0;
    let center = f64::from(size) / 2.0;
    for y in 0..size {
        for x in 0..size {
            let dx = f64::from(x) + 0.5 - center;
            let dy = f64::from(y) + 0.5 - center;
            let inside = dx * dx + dy * dy <= radius * radius;
            icon.extend(if inside {
                [blue, green, red, 255]
            } else {
                [0; 4]
            });
        }
    }
    icon.resize(icon.len() + mask_bytes as usize, 0);
    icon
}
