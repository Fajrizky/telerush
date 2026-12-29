#![deny(unsafe_code)]

mod demo;
mod login;
use telerush_tdlib::probe;
mod ui;

use crate::ui::theme::label;

// Default to login when launched directly (including macOS LaunchServices -psn_*).
// Keep probes, benchmark flags and Rune inspection tools out of the login process.
fn login_mode(args: impl Iterator<Item = impl AsRef<std::ffi::OsStr>>) -> Result<bool, ()> {
    let mut saw_login = false;
    let mut saw_other = false;
    for arg in args {
        let arg = arg.as_ref();
        if arg == "--login" {
            if saw_login || saw_other {
                return Err(());
            }
            saw_login = true;
        } else if arg.to_str().is_some_and(|s| s.starts_with("-psn_")) {
            continue;
        } else {
            if saw_login {
                return Err(());
            }
            saw_other = true;
        }
    }
    Ok(saw_login || !saw_other)
}

fn main() {
    match login_mode(std::env::args_os().skip(1)) {
        Ok(false) => {}
        Ok(true) => return login::run(),
        Err(()) => {
            eprintln!("Use --login without any other arguments.");
            std::process::exit(2);
        }
    }
    probe::before_gui();
    let empty = std::env::args().any(|arg| arg == "--empty");
    demo::run(empty);
}
