//! The window: the worksheet and its evaluation on a worker thread, its files, the key
//! bindings, the menu bar as data, the settings, the command line, and the window built
//! from them. The binary (`main.rs`) only dispatches the command.

pub mod action;
pub mod app;
pub mod app_mode;
pub mod calc;
pub mod cli;
mod dead_keys;
pub mod document;
mod export_fonts;
pub mod keymap;
pub mod menu;
#[cfg(any(target_os = "macos", windows))]
pub mod native_menu;
#[cfg(not(any(target_os = "macos", windows)))]
#[path = "no_native_menu.rs"]
pub mod native_menu;
pub mod opened;
pub mod pdf;
pub mod recent;
pub mod recovery;
mod save;
pub mod settings;
pub mod shortcuts;
pub mod svg;
pub mod ui;
pub mod update;
pub mod window_chrome;
