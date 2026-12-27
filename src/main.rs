#[cfg(target_os = "linux")]
mod config;
#[cfg(target_os = "linux")]
mod wayland;

#[cfg(target_os = "linux")]
fn main() -> anyhow::Result<()> {
    wayland::run(config::Config::default())
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("cheese-pointer only runs on Linux so far.");
    std::process::exit(1);
}
