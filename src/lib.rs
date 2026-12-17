//! Dongleless: keeps Lovense Connect usable over Bluetooth without its USB adapter.

#![deny(unsafe_code)]

pub mod app;
pub mod cdp;
pub mod connect;
pub mod inspect;
pub mod texts;
pub mod tray;
pub mod update;
#[allow(unsafe_code)]
pub mod win32;
