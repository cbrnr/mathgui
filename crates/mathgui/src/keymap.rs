//! The one table of key bindings.
//!
//! Bindings are written platform-neutrally: ⌘ is Cmd on macOS and Ctrl elsewhere, ⌥ is
//! Alt. With the native menu bar on macOS the system hands a menu item's shortcut to the
//! menu before the window sees it; [`Keymap::egui_action`] leaves those keys alone, so no
//! key acts twice.

use eframe::egui::{Key, Modifiers};

use crate::action::Action;
use crate::menu;

/// Which platform's conventions apply.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Platform {
    Mac,
    Windows,
    Linux,
}

impl Platform {
    pub fn current() -> Platform {
        if cfg!(target_os = "macos") {
            Platform::Mac
        } else if cfg!(windows) {
            Platform::Windows
        } else {
            Platform::Linux
        }
    }

    /// Whether menus are native (macOS, Windows) or drawn by egui (Linux).
    pub fn native_menu(self) -> bool {
        self != Platform::Linux
    }

    /// Whether the native menu takes its items' shortcuts before the window sees them: on
    /// macOS only. On Windows that needs a Win32 message hook in the event loop, so the menu
    /// shows the shortcuts and egui handles them, as on Linux.
    pub fn menu_takes_shortcuts(self) -> bool {
        self == Platform::Mac
    }
}

/// A key with modifiers. `command` is ⌘ on macOS and Ctrl elsewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Chord {
    pub key: Key,
    pub command: bool,
    pub alt: bool,
    pub shift: bool,
}

impl Chord {
    pub const fn key(key: Key) -> Chord {
        Chord {
            key,
            command: false,
            alt: false,
            shift: false,
        }
    }

    pub const fn cmd(key: Key) -> Chord {
        Chord {
            command: true,
            ..Chord::key(key)
        }
    }

    pub const fn shift_cmd(key: Key) -> Chord {
        Chord {
            shift: true,
            ..Chord::cmd(key)
        }
    }

    pub const fn alt_cmd(key: Key) -> Chord {
        Chord {
            alt: true,
            ..Chord::cmd(key)
        }
    }

    /// The chord pressed, from egui's key and modifiers; `None` with a modifier no binding
    /// uses (Ctrl on macOS).
    pub fn from_input(platform: Platform, key: Key, modifiers: Modifiers) -> Option<Chord> {
        let (command, other) = match platform {
            Platform::Mac => (modifiers.mac_cmd, modifiers.ctrl),
            Platform::Windows | Platform::Linux => (modifiers.ctrl, modifiers.mac_cmd),
        };
        (!other).then_some(Chord {
            key,
            command,
            alt: modifiers.alt,
            shift: modifiers.shift,
        })
    }

    /// As shown in menus: `⌥⌘←` on macOS, `Ctrl+Alt+Left` elsewhere.
    pub fn display(self, platform: Platform) -> String {
        let mut text = String::new();
        if platform == Platform::Mac {
            for (on, symbol) in [(self.alt, "⌥"), (self.shift, "⇧"), (self.command, "⌘")] {
                if on {
                    text.push_str(symbol);
                }
            }
            text.push_str(match self.key {
                Key::ArrowLeft => "←",
                Key::ArrowRight => "→",
                Key::ArrowUp => "↑",
                Key::ArrowDown => "↓",
                Key::PageUp => "⇞",
                Key::PageDown => "⇟",
                Key::Home => "↖",
                Key::End => "↘",
                Key::Backspace => "⌫",
                Key::Delete => "⌦",
                Key::Escape => "⎋",
                Key::Enter => "↩",
                key => key.symbol_or_name(),
            });
        } else {
            for (on, name) in [
                (self.command, "Ctrl+"),
                (self.alt, "Alt+"),
                (self.shift, "Shift+"),
            ] {
                if on {
                    text.push_str(name);
                }
            }
            text.push_str(match self.key {
                Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown => self.key.name(),
                key => key.symbol_or_name(),
            });
        }
        text
    }

    /// Keys whose character needs Shift on some layouts (+ on a US keyboard, / on a German
    /// one); a binding without Shift also takes them with it.
    fn shift_is_layout(self) -> bool {
        matches!(
            self.key,
            Key::Plus | Key::Equals | Key::Minus | Key::Slash | Key::Comma
        )
    }
}

/// Every binding. An action's first chord is the one menus show; the others are
/// alternatives (⌘= for ⌘+ on keyboards where + needs Shift, Ctrl+Y for Redo as Windows
/// has it). Keys without ⌘ (Ctrl) are the worksheet's editor's, except Esc and F10.
pub const BINDINGS: &[(Action, Chord)] = &[
    (Action::New, Chord::cmd(Key::N)),
    (Action::Open, Chord::cmd(Key::O)),
    (Action::Save, Chord::cmd(Key::S)),
    (Action::SaveAs, Chord::shift_cmd(Key::S)),
    (Action::ExportPdf, Chord::shift_cmd(Key::E)),
    (Action::Undo, Chord::cmd(Key::Z)),
    (Action::Redo, Chord::shift_cmd(Key::Z)),
    (Action::Redo, Chord::cmd(Key::Y)),
    (Action::Cut, Chord::cmd(Key::X)),
    (Action::Copy, Chord::cmd(Key::C)),
    (Action::Paste, Chord::cmd(Key::V)),
    (Action::Duplicate, Chord::cmd(Key::D)),
    (Action::SelectAll, Chord::cmd(Key::A)),
    (Action::InsertSpace, Chord::cmd(Key::Enter)),
    (Action::RemoveSpace, Chord::shift_cmd(Key::Enter)),
    (Action::InsertPageBreak, Chord::alt_cmd(Key::Enter)),
    (Action::ToggleTextMode, Chord::cmd(Key::E)),
    (Action::Close, Chord::cmd(Key::W)),
    (Action::Quit, Chord::cmd(Key::Q)),
    (Action::Settings, Chord::cmd(Key::Comma)),
    (Action::Shortcuts, Chord::cmd(Key::Slash)),
    (Action::ZoomIn, Chord::cmd(Key::Plus)),
    (Action::ZoomIn, Chord::cmd(Key::Equals)),
    (Action::ZoomOut, Chord::cmd(Key::Minus)),
    (Action::ActualSize, Chord::cmd(Key::Num0)),
    (Action::Deselect, Chord::key(Key::Escape)),
    (Action::ShowMenu, Chord::key(Key::F10)),
];

/// Key bindings for one platform.
#[derive(Clone, Debug)]
pub struct Keymap {
    platform: Platform,
    /// Chords a native menu takes before egui sees them.
    taken: Vec<Chord>,
}

impl Keymap {
    pub fn new(platform: Platform) -> Keymap {
        Keymap {
            platform,
            taken: menu::taken_chords(platform),
        }
    }

    pub fn platform(&self) -> Platform {
        self.platform
    }

    /// The chords of `action`, the one menus show first.
    pub fn chords(action: Action) -> impl Iterator<Item = Chord> {
        BINDINGS
            .iter()
            .filter(move |(a, _)| *a == action)
            .map(|(_, chord)| *chord)
    }

    /// The chord menus show for `action`.
    pub fn chord(action: Action) -> Option<Chord> {
        Keymap::chords(action).next()
    }

    /// The action bound to a key press, whatever delivers it.
    pub fn action(&self, key: Key, modifiers: Modifiers) -> Option<Action> {
        let chord = Chord::from_input(self.platform, key, modifiers)?;
        let lookup = |chord: Chord| BINDINGS.iter().find(|(_, c)| *c == chord).map(|(a, _)| *a);
        lookup(chord).or_else(|| {
            (chord.shift && chord.shift_is_layout())
                .then(|| {
                    lookup(Chord {
                        shift: false,
                        ..chord
                    })
                })
                .flatten()
        })
    }

    /// The action for a key press that egui receives: `None` for keys a native menu takes.
    pub fn egui_action(&self, key: Key, modifiers: Modifiers) -> Option<Action> {
        let chord = Chord::from_input(self.platform, key, modifiers)?;
        if self.taken.contains(&chord) {
            return None;
        }
        self.action(key, modifiers)
    }

    /// Whether ⌘ (Ctrl on Windows and Linux) is held.
    pub fn command(&self, modifiers: Modifiers) -> bool {
        match self.platform {
            Platform::Mac => modifiers.mac_cmd,
            Platform::Windows | Platform::Linux => modifiers.ctrl,
        }
    }
}
