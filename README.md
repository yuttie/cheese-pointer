# cheese-pointer

Turns your mouse pointer into an actual mouse.

![The mouse in various moods](docs/moods.png)

You look down on it at an angle, and the tip of its nose is the point you click
with. The rest of the animal is dragged along behind it: it turns, swings around
corners and trails its tail.

| You | The mouse |
|---|---|
| move | walks, trots or bounds, depending on the speed |
| click | draws back and pokes at it with its nose |
| drag | carries a piece of cheese until you let go |
| click the right button | squeaks |
| click the wheel | hops there, lands on its bottom with its tail between its legs, and hops back |
| scroll | gallops on the spot, down the page or up, and turns round when you scroll back |
| do nothing | stands up on its hind legs and sniffs at the air or washes its face, at random, then curls up and sleeps |

## Requirements

### Linux

[Hyprland](https://hypr.land) with a **Lua** configuration (developed against
0.57). Wayland does not tell ordinary programs where the cursor is or when a
button is pressed over another window, so cheese-pointer asks Hyprland, over its
IPC sockets. It needs no root, no `input` group and no Hyprland permission rule.

Versions of Hyprland that are configured with `hyprland.conf` are untested, and
other compositors are not supported.

### Windows

Windows 10, version 1703 or later, or Windows 11, on a 64-bit PC. It has been
tried on one such PC with an ordinary mouse, and under Wine.

## Use

### Linux

Download the `linux-x86_64` archive from the
[latest release](https://github.com/yuttie/cheese-pointer/releases/latest), unpack it
and put `cheese-pointer` into a directory on your `PATH`, such as `~/.local/bin`. It
needs no libraries. Or build it yourself, with `cargo install --path .`

Then start it:

```sh
cheese-pointer
```

To start it with Hyprland, add this to `hyprland.lua`:

```lua
hl.on("hyprland.start", function() hl.exec_cmd("cheese-pointer") end)
```

`pkill -USR1 cheese-pointer` pauses it, giving you the normal cursor back, and
resumes it. `pkill cheese-pointer` ends it.

### Windows

Download the `windows-x86_64` archive from the
[latest release](https://github.com/yuttie/cheese-pointer/releases/latest), unpack it
and start `cheese-pointer.exe`; there is nothing to install. The program is not signed,
so Windows may warn you about it: choose "More info", then "Run anyway".

The icon of a mouse next to the clock has a menu to pause and to quit. Windows may hide
it behind the arrow there.

To start it with Windows, put a shortcut to it into the folder that opens when you
press Win+R and enter `shell:startup`.

## Settings

On the command line (see `cheese-pointer --help`) or in
`~/.config/cheese-pointer/config.toml`, which is
`%APPDATA%\cheese-pointer\config.toml` on Windows:

```toml
size = 1.0         # 0.5 to 6
head = 0.32        # its share of the length, 0.28 (grown up) to 0.45 (cartoon)
plumpness = 0.5    # 0 (slim) to 1 (as round as a hamster)
fur = "gray"       # gray, white, brown, black, cream or "#rrggbb"
sleep_after = 20   # seconds
follow = false     # true: keep the normal cursor, the mouse runs after it
cheese = false     # true: the cursor is a piece of cheese, the mouse runs after it
```

## What it does to your session

### Hyprland

While it runs, cheese-pointer sets `cursor.invisible` and adds binds for the
mouse buttons and the wheel that only report them and let them through to the
windows. All of it is undone on exit. Should cheese-pointer be killed, Hyprland
notices that its overlay has gone and undoes it by itself.

### Windows

While it runs without `follow`, cheese-pointer hides the cursor with the Magnification
API, which is made for screen magnifiers. That ends along with the program, even if it
is killed. It changes no settings of Windows.

## Limitations

- The mouse always looks like a mouse, and the cheese like cheese: the pointer
  shapes that programs ask for, such as the text beam or resize arrows, are not
  shown. Use `follow` without `cheese` if you need them.
- Being drawn by a program, it lags the hardware cursor by a frame or two.
- It cannot turn round within its own length. When it has to do so to run where you
  scroll, its nose is beside the point you click with for less than a second, usually by
  up to 20 pixels (at size 1), and by up to 35 if you change your mind halfway.
- It appears in screenshots and recordings.
- There is no sound.
- Scrolling with a touchpad is untested, on Linux as well as on Windows.

On Windows also:

- No ordinary program can show anything above the start menu and some other parts of
  Windows. The normal cursor comes back while you point at them.
- Windows may not tell cheese-pointer about clicks in programs that run as
  administrator.
- The mouse is not shown above games that have the screen to themselves. Pause it if
  you miss the cursor there.

## Code

`src/pet` (movement) and `src/render` (a small 3D model with its own renderer)
are free of any windowing system; `src/wayland` and `src/windows` drive them. A
macOS port would add a sibling of those. `cargo run --example contact_sheet` draws
all moods into a PNG.

The program for Windows can be built on Linux, with [Zig](https://ziglang.org) as
the linker:

```sh
rustup target add x86_64-pc-windows-gnu
cargo install cargo-zigbuild
cargo zigbuild --release --target x86_64-pc-windows-gnu
```

It is `target/x86_64-pc-windows-gnu/release/cheese-pointer.exe` then.

### Releases

Set the version in `Cargo.toml`, let `cargo check` copy it into `Cargo.lock`, commit
both, then push a tag of the same version:

```sh
git tag v0.1.0
git push origin v0.1.0
```

GitHub Actions then tests and builds the programs for Linux and Windows and publishes
them as a release (`.github/workflows/release.yml`). Started by hand from the Actions
tab, the same workflow only builds the archives and attaches them to the run.
