#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod config;
#[cfg(target_os = "windows")]
mod windows_app;

fn main() {
    #[cfg(target_os = "windows")]
    windows_app::run();

    #[cfg(not(target_os = "windows"))]
    eprintln!("AsrSleep desktop binary is intended for Windows.");
}
