//! Settings from the command line and the configuration file.

use anyhow::{Context, Result, ensure};
use cheese_pointer::pet::{Role, Settings};
use cheese_pointer::render::{Look, WheelColors};
use clap::Parser;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Turns your mouse pointer into an actual mouse.
///
/// Options given here override the configuration file, which accepts the same names:
/// size, head, plumpness, fur, wheel, stand, sleep_after, follow and cheese.
#[derive(Parser, Debug, Default)]
#[command(version)]
pub struct Args {
    /// Size of the mouse; 1.0 is about 40 logical pixels without the tail
    #[arg(long, value_name = "FACTOR")]
    size: Option<f32>,

    /// The head's share of the length without the tail, from 0.28 like a grown
    /// mouse to 0.45 like a cartoon; the bigger, the shorter the mouse
    #[arg(long, value_name = "SHARE")]
    head: Option<f32>,

    /// From 0, slim, to 1, as round as a hamster
    #[arg(long, value_name = "AMOUNT")]
    plumpness: Option<f32>,

    /// gray, white, brown, black, cream or a colour such as "#c08040"
    #[arg(long, value_name = "COLOUR")]
    fur: Option<String>,

    /// The wheel to scroll with: orange, blue, yellow, mint, pink, purple, red, teal,
    /// cream, white or a colour such as "#c08040"
    #[arg(long, value_name = "COLOUR")]
    wheel: Option<String>,

    /// The stand of the wheel, in the same colours; one that goes with the wheel if
    /// not given
    #[arg(long, value_name = "COLOUR")]
    stand: Option<String>,

    /// Seconds without any movement until the mouse falls asleep
    #[arg(long, value_name = "SECONDS")]
    sleep_after: Option<f32>,

    /// Keep the normal cursor and let the mouse run after it
    #[arg(long)]
    follow: bool,

    /// Turn the cursor into a piece of cheese and let the mouse run after it
    #[arg(long)]
    cheese: bool,

    #[arg(long, value_name = "FILE", help = CONFIG_HELP)]
    config: Option<PathBuf>,
}

const CONFIG_HELP: &str = if cfg!(windows) {
    r"Read this configuration file instead of %APPDATA%\cheese-pointer\config.toml"
} else {
    "Read this configuration file instead of ~/.config/cheese-pointer/config.toml"
};

#[derive(Deserialize, Debug, Default, PartialEq)]
#[serde(deny_unknown_fields)]
struct File {
    size: Option<f32>,
    head: Option<f32>,
    plumpness: Option<f32>,
    fur: Option<String>,
    wheel: Option<String>,
    stand: Option<String>,
    sleep_after: Option<f32>,
    follow: Option<bool>,
    cheese: Option<bool>,
}

#[derive(Debug, Default)]
pub struct Config {
    pub settings: Settings,
    pub look: Look,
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
    let absolute = |name| {
        let path = PathBuf::from(std::env::var_os(name)?);
        path.is_absolute().then_some(path)
    };
    let base = if cfg!(windows) {
        absolute("APPDATA")?
    } else {
        absolute("XDG_CONFIG_HOME").or_else(|| Some(std::env::home_dir()?.join(".config")))?
    };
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
    if let Some(head) = args.head.or(file.head) {
        ensure!(
            (0.28..=0.45).contains(&head),
            "head must be between 0.28 and 0.45, not {head}"
        );
        config.settings.head = head;
    }
    if let Some(plumpness) = args.plumpness.or(file.plumpness) {
        ensure!(
            (0.0..=1.0).contains(&plumpness),
            "plumpness must be between 0 and 1, not {plumpness}"
        );
        config.settings.plumpness = plumpness;
    }
    if let Some(seconds) = args.sleep_after.or(file.sleep_after) {
        ensure!(
            (1.0..=86400.0).contains(&seconds),
            "sleep_after must be between 1 and 86400 seconds, not {seconds}"
        );
        config.settings.sleep_after = Duration::from_secs_f32(seconds);
    }
    if let Some(fur) = args.fur.or(file.fur) {
        config.look.coat = fur.parse().map_err(anyhow::Error::msg)?;
    }
    let (wheel, stand) = (args.wheel.or(file.wheel), args.stand.or(file.stand));
    config.look.wheel =
        WheelColors::new(wheel.as_deref(), stand.as_deref()).map_err(anyhow::Error::msg)?;
    if args.cheese || (file.cheese == Some(true) && !args.follow) {
        config.settings.role = Role::CheeseHunter;
    } else if args.follow || file.follow == Some(true) {
        config.settings.role = Role::Companion;
    }
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line_wins_over_the_file() {
        let file = toml::from_str(
            "size = 2\nhead = 0.4\nplumpness = 1\nfur = \"white\"\nwheel = \"mint\"\n\
             stand = \"cream\"\nfollow = true",
        )
        .unwrap();
        let args = Args {
            size: Some(1.5),
            plumpness: Some(0.0),
            wheel: Some("#ff8000".into()),
            ..Args::default()
        };
        let config = merge(args, file).unwrap();
        assert_eq!(config.settings.size, 1.5);
        assert_eq!(config.settings.head, 0.4);
        assert_eq!(config.settings.plumpness, 0.0);
        assert_eq!(config.look.coat, "white".parse().unwrap());
        let wheel = WheelColors::new(Some("#ff8000"), Some("cream"));
        assert_eq!(config.look.wheel, wheel.unwrap());
        assert_eq!(config.settings.role, Role::Companion);
    }

    #[test]
    fn cheese_includes_following() {
        let role = |line: &str, cheese: bool| {
            let args = Args {
                cheese,
                ..Args::default()
            };
            let file = toml::from_str(line).unwrap();
            merge(args, file).unwrap().settings.role
        };
        assert_eq!(role("", false), Role::Pointer);
        assert_eq!(role("", true), Role::CheeseHunter);
        assert_eq!(role("follow = true", true), Role::CheeseHunter);
        assert_eq!(role("cheese = true", false), Role::CheeseHunter);
    }

    #[test]
    fn following_on_the_command_line_wins_over_cheese_in_the_file() {
        let role = |cheese: bool| {
            let args = Args {
                follow: true,
                cheese,
                ..Args::default()
            };
            let file = toml::from_str("cheese = true").unwrap();
            merge(args, file).unwrap().settings.role
        };
        assert_eq!(role(false), Role::Companion);
        assert_eq!(role(true), Role::CheeseHunter);
    }

    #[test]
    fn nonsense_is_rejected() {
        assert!(toml::from_str::<File>("colour = \"white\"").is_err());
        for line in [
            "size = 0",
            "size = nan",
            "head = 0.2",
            "head = 0.5",
            "plumpness = -0.1",
            "plumpness = 1.1",
            "sleep_after = 0",
            "sleep_after = inf",
            "wheel = \"beige\"",
            "stand = \"#12345\"",
        ] {
            let file = toml::from_str(line).unwrap();
            assert!(merge(Args::default(), file).is_err(), "{line} was accepted");
        }
    }
}
