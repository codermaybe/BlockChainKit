// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![forbid(unsafe_code)]

fn main() {
    if let Err(failure) = foundation_shell_lib::run() {
        eprintln!("prototype shell failed to start: {failure}");
        std::process::exit(1);
    }
}
