#[cfg(target_os = "linux")]
mod config;
#[cfg(target_os = "linux")]
mod wayland;

#[cfg(target_os = "linux")]
fn main() -> anyhow::Result<()> {
    let args = <config::Args as clap::Parser>::parse();
    wayland::run(config::Config::load(args)?)
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("cheese-pointer only runs on Linux so far.");
    std::process::exit(1);
}
