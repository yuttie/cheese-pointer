//! Settings from the command line and the configuration file.

use anyhow::{Context, Result, ensure};
use cheese_pointer::pet::{Role, Settings};
use cheese_pointer::render::Coat;
use clap::Parser;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Turns your mouse pointer into an actual mouse.
///
/// Options given here override ~/.config/cheese-pointer/config.toml, which accepts
/// the same names: size, fur, sleep_after and follow.
#[derive(Parser, Debug, Default)]
#[command(version)]
pub struct Args {
    /// Size of the mouse; 1.0 is about 38 logical pixels without the tail
    #[arg(long, value_name = "FACTOR")]
    size: Option<f32>,

    /// gray, white, brown, black, cream or a colour such as "#c08040"
    #[arg(long, value_name = "COLOUR")]
    fur: Option<String>,

    /// Seconds without any movement until the mouse falls asleep
    #[arg(long, value_name = "SECONDS")]
    sleep_after: Option<f32>,

    /// Keep the normal cursor and let the mouse run after it
    #[arg(long)]
    follow: bool,

    /// Read this configuration file instead of the default one
    #[arg(long, value_name = "FILE")]
    config: Option<PathBuf>,
}

#[derive(Deserialize, Debug, Default, PartialEq)]
#[serde(deny_unknown_fields)]
struct File {
    size: Option<f32>,
    fur: Option<String>,
    sleep_after: Option<f32>,
    follow: Option<bool>,
}

#[derive(Debug, Default)]
pub struct Config {
    pub settings: Settings,
    pub coat: Coat,
}

impl Config {
    pub fn load(args: Args) -> Result<Self> {
        let file = match &args.config {
            Some(path) => read(path)?,
            None => match default_path() {
                Some(path) if path.exists() => read(&path)?,
                _ => File::default(),
            },
        };
        merge(args, file)
    }
}

fn default_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(std::env::home_dir()?.join(".config")))?;
    Some(base.join("cheese-pointer/config.toml"))
}

fn read(path: &Path) -> Result<File> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    toml::from_str(&text).with_context(|| format!("cannot use {}", path.display()))
}

fn merge(args: Args, file: File) -> Result<Config> {
    let mut config = Config::default();
    if let Some(size) = args.size.or(file.size) {
        ensure!(
            (0.5..=6.0).contains(&size),
            "size must be between 0.5 and 6, not {size}"
        );
        config.settings.size = size;
    }
    if let Some(seconds) = args.sleep_after.or(file.sleep_after) {
        ensure!(
            (1.0..=86400.0).contains(&seconds),
            "sleep_after must be between 1 and 86400 seconds, not {seconds}"
        );
        config.settings.sleep_after = Duration::from_secs_f32(seconds);
    }
    if let Some(fur) = args.fur.or(file.fur) {
        config.coat = fur.parse().map_err(anyhow::Error::msg)?;
    }
    if args.follow || file.follow == Some(true) {
        config.settings.role = Role::Companion;
    }
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line_wins_over_the_file() {
        let file = toml::from_str("size = 2\nfur = \"white\"\nfollow = true").unwrap();
        let args = Args {
            size: Some(1.5),
            ..Args::default()
        };
        let config = merge(args, file).unwrap();
        assert_eq!(config.settings.size, 1.5);
        assert_eq!(config.coat, "white".parse().unwrap());
        assert_eq!(config.settings.role, Role::Companion);
    }

    #[test]
    fn nonsense_is_rejected() {
        assert!(toml::from_str::<File>("colour = \"white\"").is_err());
        for (size, sleep_after) in [
            (0.0, 20.0),
            (f32::NAN, 20.0),
            (1.0, 0.0),
            (1.0, f32::INFINITY),
        ] {
            let args = Args {
                size: Some(size),
                sleep_after: Some(sleep_after),
                ..Args::default()
            };
            assert!(merge(args, File::default()).is_err());
        }
    }
}
