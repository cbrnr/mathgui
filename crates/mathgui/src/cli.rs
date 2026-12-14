//! Command-line arguments.

use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

pub const USAGE: &str = "\
Usage: mathgui [FILE]          open a window, with the worksheet FILE
       mathgui eval FILE       print each formula of the worksheet FILE with its value
       mathgui -h | --help     show this help
       mathgui -V | --version  show the version";

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    Version,
    /// Open a window, with the worksheet in a file.
    Window(Option<PathBuf>),
    /// Print the formulas of a worksheet with their values.
    Eval(PathBuf),
}

/// Arguments that don't form a valid command.
#[derive(Debug, PartialEq, Eq)]
pub struct UsageError(pub String);

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}\n\n{USAGE}", self.0)
    }
}

impl std::error::Error for UsageError {}

/// Parses the arguments after the program name.
pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Command, UsageError> {
    let mut command = Command::Window(None);
    let mut eval = false;
    for arg in args {
        match arg.to_string_lossy().as_ref() {
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => command = Command::Version,
            other if other.starts_with('-') => {
                return Err(UsageError(format!("unknown option {other}")));
            }
            "eval" if !eval && command == Command::Window(None) => eval = true,
            _ if eval && command == Command::Window(None) => command = Command::Eval(arg.into()),
            _ if command == Command::Window(None) => command = Command::Window(Some(arg.into())),
            other => return Err(UsageError(format!("unexpected argument {other}"))),
        }
    }
    if eval && command == Command::Window(None) {
        return Err(UsageError("eval needs a worksheet file".into()));
    }
    Ok(command)
}

/// Lets text printed by the command line reach a terminal. On Windows, MathGUI is a GUI
/// program, so that starting it from Explorer opens no console window; started from a
/// terminal, it attaches to the terminal's console, unless its output is redirected (to a
/// pipe or file, which works as is). The terminal doesn't wait for a GUI program, so what
/// it prints may come after the next prompt. Returns whether printed text reaches anyone;
/// elsewhere it always does.
pub fn attach_console() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_TYPE_DISK, FILE_TYPE_PIPE, GetFileType,
        };
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        // SAFETY: `GetFileType` only reads the handle, which std got from the process's
        // standard handles (null if there is none, which it reports as unknown);
        // `AttachConsole` takes no pointers and, without a parent console, fails and
        // changes nothing.
        #[allow(unsafe_code)]
        unsafe {
            let redirected = |handle: std::os::windows::io::RawHandle| {
                matches!(GetFileType(handle), FILE_TYPE_PIPE | FILE_TYPE_DISK)
            };
            if redirected(std::io::stdout().as_raw_handle())
                || redirected(std::io::stderr().as_raw_handle())
            {
                return true;
            }
            AttachConsole(ATTACH_PARENT_PROCESS) != 0
        }
    }
    #[cfg(not(windows))]
    true
}

/// Reports an error that ends the program: on standard error, and in a message box if
/// nobody would see that (Windows, started from Explorer; see [`attach_console`]).
pub fn report_error(text: &str, console: bool) {
    eprintln!("mathgui: {text}");
    if !console {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("MathGUI")
            .set_description(text)
            .show();
    }
}
