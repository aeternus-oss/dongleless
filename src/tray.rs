//! The notification area icon with its menu holding a status line and Quit.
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

/// The notification area operations of one window.
pub trait Shell {
    /// Shows `image`, the bitmap of an icon file, and `tooltip`; `false` when Windows refuses.
    fn notify(&mut self, action: Action, image: &[u8], tooltip: &str) -> bool;
    fn remove(&mut self);
    /// Opens the menu with a disabled `status` line and `quit`; `true` when Quit is picked.
    fn pick_quit(&mut self, status: &str, quit: &str) -> bool;
}

/// Methods take `&self` because the open menu keeps delivering events.
pub struct Tray {
    texts: Texts,
    state: Cell<State>,
}

impl Tray {
    pub fn new(texts: Texts) -> Self {
        Self {
            texts,
            state: Cell::new(State::Waiting),
        }
    }

    /// Remembers the state; [`Event::Refresh`] shows it.
    pub fn set_state(&self, state: State) {
        self.state.set(state);
    }

    /// Reacts to `event` and returns `true` when the user asked to quit.
    pub fn handle(&self, event: Event, shell: &mut dyn Shell) -> bool {
        match event {
            Event::IconMissing => self.show(Action::Add, shell),
            Event::Refresh => self.show(Action::Modify, shell),
            Event::MenuRequested => {
                let status = self.texts.state_text(self.state.get());
                return shell.pick_quit(status, self.texts.quit());
            }
            Event::CloseRequested => return true,
            Event::Destroyed => shell.remove(),
        }
        false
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
