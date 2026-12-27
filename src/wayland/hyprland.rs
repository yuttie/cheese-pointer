//! What Wayland itself does not offer to an ordinary client, obtained from
//! Hyprland over its IPC sockets: where the cursor is, when a button is
//! pressed over someone else's window, and hiding the cursor.

use super::NAMESPACE;
use anyhow::{Context, Result, bail};
use cheese_pointer::pet::{Button, Event};
use glam::Vec2;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

/// The global Lua variable that holds our setup. Unlike [`NAMESPACE`] it has to
/// be an identifier, which rules out the hyphen.
const TABLE: &str = "cheese_pointer";

pub struct Hyprland {
    directory: PathBuf,
}

impl Hyprland {
    pub fn from_env() -> Result<Self> {
        let get = |name| {
            std::env::var_os(name).with_context(|| {
                format!("{name} is not set; cheese-pointer needs a running Hyprland session")
            })
        };
        let directory = PathBuf::from(get("XDG_RUNTIME_DIR")?)
            .join("hypr")
            .join(get("HYPRLAND_INSTANCE_SIGNATURE")?);
        Ok(Self { directory })
    }

    fn request(&self, command: &str) -> Result<String> {
        let mut socket = UnixStream::connect(self.directory.join(".socket.sock"))
            .context("cannot reach Hyprland")?;
        let patience = Some(Duration::from_secs(1));
        socket.set_read_timeout(patience)?;
        socket.set_write_timeout(patience)?;
        socket.write_all(command.as_bytes())?;
        let mut reply = String::new();
        socket.read_to_string(&mut reply)?;
        Ok(reply)
    }

    /// The cursor's position in the global logical space of all outputs.
    pub fn cursor(&self) -> Result<Vec2> {
        let reply = self.request("cursorpos")?;
        parse_position(&reply)
            .with_context(|| format!("Hyprland gave `{}` as cursor position", reply.trim()))
    }

    /// Makes Hyprland report buttons and scrolling, and hides its cursor if
    /// asked to. Replaces whatever an earlier call has set up.
    pub fn install(&self, hide_cursor: bool) -> Result<()> {
        self.eval(&install_script(hide_cursor))
    }

    pub fn uninstall(&self) -> Result<()> {
        self.eval(&format!("if {TABLE} then {TABLE}.stop() end"))
    }

    fn eval(&self, script: &str) -> Result<()> {
        let reply = self.request(&format!("eval {script}"))?;
        if reply.trim() != "ok" {
            bail!("Hyprland did not accept a script: {}", reply.trim());
        }
        Ok(())
    }

    pub fn notices(&self) -> Result<Notices> {
        let socket = UnixStream::connect(self.directory.join(".socket2.sock"))
            .context("cannot listen to Hyprland's events")?;
        socket.set_nonblocking(true)?;
        Ok(Notices {
            socket,
            pending: Vec::new(),
        })
    }
}

/// The setup lives in one global Lua table, whose `stop` undoes all of it.
///
/// It also stops by itself once the last of our layers is gone. That way the
/// cursor comes back even if this process is killed with no chance to clean up.
fn install_script(hide_cursor: bool) -> String {
    let lines = [
        &format!("if {TABLE} then {TABLE}.stop() end"),
        &format!("{TABLE} = {{}}"),
        &format!("local me, name, hide = {TABLE}, '{NAMESPACE}', {hide_cursor}"),
        "local binds, watch = {}, nil",
        "local function report(key, what, release)",
        "  binds[#binds + 1] = hl.bind(key, hl.dsp.event(name .. ':' .. what),",
        "    { non_consuming = true, ignore_mods = true, submap_universal = true, release = release })",
        "end",
        "for key, what in pairs({ ['mouse:272'] = 'left', ['mouse:273'] = 'right', ['mouse:274'] = 'middle' }) do",
        "  report(key, what .. '-down', false)",
        "  report(key, what .. '-up', true)",
        "end",
        "report('mouse_up', 'scroll-up', false)",
        "report('mouse_down', 'scroll-down', false)",
        "local before = hl.get_config('cursor.invisible')",
        "if hide then hl.config({ cursor = { invisible = true } }) end",
        "function me.stop()",
        "  for _, bind in ipairs(binds) do bind:remove() end",
        "  if hide then hl.config({ cursor = { invisible = before } }) end",
        "  if watch then watch:remove() end",
        &format!("  {TABLE} = nil"),
        "end",
        "watch = hl.on('layer.closed', function(closed)",
        "  if closed.namespace ~= name then return end",
        "  for _, layer in ipairs(hl.get_layers()) do",
        "    if layer.namespace == name and layer.address ~= closed.address then return end",
        "  end",
        "  me.stop()",
        "end)",
    ];
    lines.join("\n")
}

fn parse_position(reply: &str) -> Option<Vec2> {
    let (x, y) = reply.trim().split_once(',')?;
    Some(Vec2::new(x.trim().parse().ok()?, y.trim().parse().ok()?))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    Input(Event),
    /// A reload of the configuration drops everything set by [`Hyprland::install`].
    ConfigReloaded,
}

impl Notice {
    fn parse(line: &str) -> Option<Self> {
        let (kind, data) = line.split_once(">>")?;
        if kind == "configreloaded" {
            return Some(Self::ConfigReloaded);
        }
        if kind != "custom" {
            return None;
        }
        Some(Self::Input(
            match data.strip_prefix(NAMESPACE)?.strip_prefix(':')? {
                "left-down" => Event::Press(Button::Left),
                "left-up" => Event::Release(Button::Left),
                "right-down" => Event::Press(Button::Right),
                "right-up" => Event::Release(Button::Right),
                "middle-down" => Event::Press(Button::Middle),
                "middle-up" => Event::Release(Button::Middle),
                "scroll-up" => Event::Scroll(-1),
                "scroll-down" => Event::Scroll(1),
                _ => return None,
            },
        ))
    }
}

/// The stream of everything that happens in Hyprland.
pub struct Notices {
    socket: UnixStream,
    pending: Vec<u8>,
}

impl Notices {
    pub fn socket(&self) -> std::io::Result<UnixStream> {
        self.socket.try_clone()
    }

    /// Returns what has arrived, without waiting for more.
    pub fn read(&mut self) -> Result<Vec<Notice>> {
        let mut chunk = [0; 4096];
        loop {
            match self.socket.read(&mut chunk) {
                Ok(0) => bail!("Hyprland closed the connection"),
                Ok(n) => self.pending.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {},
                Err(e) => return Err(e).context("cannot read Hyprland's events"),
            }
        }
        Ok(take_lines(&mut self.pending)
            .iter()
            .filter_map(|line| Notice::parse(line))
            .collect())
    }
}

/// Removes all complete lines from `pending` and leaves an unfinished one.
fn take_lines(pending: &mut Vec<u8>) -> Vec<String> {
    let Some(end) = pending.iter().rposition(|b| *b == b'\n') else {
        return Vec::new();
    };
    let complete: Vec<u8> = pending.drain(..=end).collect();
    String::from_utf8_lossy(&complete)
        .lines()
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_may_be_negative() {
        assert_eq!(
            parse_position("3818, 1531"),
            Some(Vec2::new(3818.0, 1531.0))
        );
        assert_eq!(parse_position("-5, 0\n"), Some(Vec2::new(-5.0, 0.0)));
        assert_eq!(parse_position("unknown request"), None);
    }

    #[test]
    fn only_our_own_notices_are_understood() {
        let left = Notice::Input(Event::Press(Button::Left));
        assert_eq!(
            Notice::parse("custom>>cheese-pointer:left-down"),
            Some(left)
        );
        assert_eq!(
            Notice::parse("configreloaded>>"),
            Some(Notice::ConfigReloaded)
        );
        for other in [
            "custom>>left-down",
            "custom>>cheese-pointer:x",
            "openwindow>>a,b",
            "junk",
        ] {
            assert_eq!(Notice::parse(other), None);
        }
    }

    #[test]
    fn a_line_split_between_two_reads_is_put_together() {
        let mut pending = b"a>>1\nb>".to_vec();
        assert_eq!(take_lines(&mut pending), ["a>>1"]);
        assert!(take_lines(&mut pending).is_empty());
        pending.extend_from_slice(b">2\n");
        assert_eq!(take_lines(&mut pending), ["b>>2"]);
        assert!(pending.is_empty());
    }
}
