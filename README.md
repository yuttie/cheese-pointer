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
| click the wheel | swings its hips around and slaps at it with its tail |
| scroll | runs in a wheel, down the page or up |
| do nothing | grooms itself, then curls up and sleeps |

## Requirements

[Hyprland](https://hypr.land) with a **Lua** configuration (developed against
0.57). Wayland does not tell ordinary programs where the cursor is or when a
button is pressed over another window, so cheese-pointer asks Hyprland, over its
IPC sockets. It needs no root, no `input` group and no Hyprland permission rule.

Versions of Hyprland that are configured with `hyprland.conf` are untested, and
other compositors are not supported.

## Use

```sh
cargo install --path .
cheese-pointer
```

To start it with Hyprland, add this to `hyprland.lua`:

```lua
hl.on("hyprland.start", function() hl.exec_cmd("cheese-pointer") end)
```

`pkill -USR1 cheese-pointer` pauses it, giving you the normal cursor back, and
resumes it. `pkill cheese-pointer` ends it.

## Settings

On the command line (see `cheese-pointer --help`) or in
`~/.config/cheese-pointer/config.toml`:

```toml
size = 1.0         # 0.5 to 6
head = 0.32        # its share of the length, 0.28 (grown up) to 0.45 (cartoon)
plumpness = 0.5    # 0 (slim) to 1 (as round as a hamster)
fur = "gray"       # gray, white, brown, black, cream or "#rrggbb"
wheel = "orange"   # orange, blue, yellow, mint, pink, purple, red, teal, cream,
                   # white or "#rrggbb"
stand = "teal"     # the same colours; if left out, one that goes with the wheel
sleep_after = 20   # seconds
follow = false     # true: keep the normal cursor, the mouse runs after it
cheese = false     # true: the cursor is a piece of cheese, the mouse runs after it
```

## What it does to your Hyprland session

While it runs, cheese-pointer sets `cursor.invisible` and adds binds for the
mouse buttons and the wheel that only report them and let them through to the
windows. All of it is undone on exit. Should cheese-pointer be killed, Hyprland
notices that its overlay has gone and undoes it by itself.

## Limitations

- The mouse always looks like a mouse, and the cheese like cheese: the pointer
  shapes that programs ask for, such as the text beam or resize arrows, are not
  shown. Use `follow` without `cheese` if you need them.
- Being drawn by a program, it lags the hardware cursor by a frame or two.
- It appears in screenshots and recordings.
- There is no sound.

## Code

`src/pet` (movement) and `src/render` (a small 3D model with its own renderer)
are free of any windowing system; `src/wayland` drives them. A macOS port would
add a sibling of `src/wayland`. `cargo run --example contact_sheet` draws all
moods into a PNG.