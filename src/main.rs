// Windows opens a console for every program that does not say it needs none.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

#[cfg(any(target_os = "linux", windows))]
mod config;
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
fn main() -> anyhow::Result<()> {
    let args = <config::Args as clap::Parser>::parse();
    wayland::run(config::Config::load(args)?)
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    windows::main()
}

#[cfg(not(any(target_os = "linux", windows)))]
fn main() {
    eprintln!("cheese-pointer only runs on Linux and Windows so far.");
    std::process::exit(1);
}
