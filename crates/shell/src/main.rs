#![cfg_attr(not(test), windows_subsystem = "windows")]

#[cfg(windows)]
mod gfx;
#[cfg(windows)]
mod model;
#[cfg(windows)]
mod paint;
#[cfg(windows)]
mod preview;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod views;

#[cfg(windows)]
fn main() {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--preview")
        && let Err(e) = preview::run(&args[1..])
    {
        eprintln!("oedess: {e}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("oedess only runs on Windows 11.");
}
