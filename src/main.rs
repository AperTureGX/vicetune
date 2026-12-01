//! ViceTune desktop command.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(target_os = "ios"))]
mod entrypoint;
#[cfg(target_os = "ios")]
mod ios_entry;

fn main() -> eframe::Result<()> {
    #[cfg(not(target_os = "ios"))]
    return entrypoint::run();
    #[cfg(target_os = "ios")]
    return ios_entry::run();
}
