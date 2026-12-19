// No console window on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]
// The program is called LoFloccus.
#![allow(non_snake_case)]

mod app;
mod tray;

fn main() {
    if let Err(message) = app::run() {
        app::alert(&message);
        std::process::exit(1);
    }
}
