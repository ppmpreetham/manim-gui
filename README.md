# Manim GUI

A motion editor for [ManimGX](https://github.com/academa-labs/manimgx): layers, clips, keyframes
and easings over a timeline, with everything ManimGX has in a library to drag from.

A project is an ordinary ManimGX scene in Python. The editor keeps no other format and no copy of
its own, so a saved project also renders without it:

```sh
manimgx render scene.py
```

## Run it

You need Rust and [uv](https://docs.astral.sh/uv/). On its first start `uv` downloads ManimGX, and Python 3.13 or later if there is none.
On Linux, building also needs the ALSA headers (`libasound2-dev`).

```sh
cargo run --release              # a new project
cargo run --release -- scene.py  # one that was saved
```

To use a Python that already has `manimgx==0.1.1`, name it in `MANIM_GUI_PYTHON`.

## Let an agent use it

`manim-gui --mcp` is the editor without its window: a server of the
[Model Context Protocol](https://modelcontextprotocol.io) for Claude Code, Codex, Cursor and others.

```sh
cargo build --release
claude mcp add manim-gui -- /full/path/to/target/release/manim-gui --mcp
```

| Tool | Does |
| --- | --- |
| `find` | Looks up shapes, animations and methods of ManimGX, with their parameters |
| `read` | Reads a project, its records numbered |
| `edit` | Adds, sets, keys and removes, all of it or nothing |
| `look` | Shows the picture at a time, or what is wrong and at which line |
| `export` | Writes the video |

Open the same file in the window to watch: what an agent, or a text editor, writes to it shows at
once, and Ctrl+Z takes it back.

## Use it

- **See**: rest the pointer on a shape or an animation in the library to see what it looks like.
- **Add**: drag from the library onto the picture, a layer or the timeline, or double-click.
- **Import**: drop an SVG, a picture or a sound on the window, or press Ctrl+I.
- **Change**: drag a number sideways (Shift is faster, Alt is finer) or click it to type. Right-click
  a parameter to edit it as Python, key it or reset it. Drop a color, easing or function on it.
- **Animate**: the diamond beside a parameter adds a key at the playhead. From then on, changing the
  value adds or changes a key. Right-click a key for its easing.
- **Transform**: drag a layer to move it, a corner to scale it, the knob to turn it. Shift keeps to
  one axis, or to steps of 15°.
- **Select several**: Ctrl or Shift with a click, a frame drawn around them in the picture, or
  Ctrl+A. They move, trim, hide, copy and go together, and a value given to one is given to all.
- **Change your mind**: Esc during any drag puts back what it was.
- **Color**: click a color to pick it on a wheel, a ring or the CIE chart, to type it as HEX, RGB,
  HSL or OKLCH, or to take one of ManimGX's.
- **Hear**: play, and the scene's sound plays along; the speaker beside the clock mutes it.
- **Time**: drag bars and keys; they snap to each other and to frames unless Alt is held. Ctrl with
  the wheel zooms.

| Key | Does | Key | Does |
| --- | --- | --- | --- |
| Space | Play or pause | Ctrl+Z, Ctrl+Y | Undo, redo |
| ← → | One frame | Ctrl+D, Delete | Duplicate, delete |
| J K | Previous or next key | Ctrl+[ Ctrl+] | Send backward, bring forward |
| Home End | Start or end | [ ] | Trim the start or end to the playhead |
| = - \ | Zoom in, out, all | H | Show or hide |
| Ctrl+A, Esc | Select all layers, or nothing | Esc in a drag | Put it back |
| U | Only the selected layer's rows | Ctrl+F | Search the library |
| Ctrl+N O S | New, open, save | Ctrl+M | Export a video |

On macOS, Ctrl is ⌘.

## How it is made

| Part | What it does |
| --- | --- |
| `src/project` | The scene source: one string, read in place and edited by replacing pieces of it |
| `src/catalog` | Everything ManimGX has, as static tables |
| `src/sound.rs` | Plays the mix ManimGX made of the scene's sound |
| `src/engine.rs` | The link to the ManimGX process; its type says whether it is ready |
| `src/studio` | The window |
| `src/agent.rs` | The tools for agents |
| `python/manim_gui.py` | The timeline runtime a project imports, and the preview's worker |
| `python/catalog.py` | Writes `src/catalog/data.rs` from an installed ManimGX |

After a ManimGX release, change the version in `src/config.rs` and write the tables again:

```sh
uv run --no-project --python ">=3.13" --with manimgx==0.1.1 python python/catalog.py > src/catalog/data.rs
cargo fmt
```

## Limits

- Handles in the picture are for flat scenes; they do not follow a tilted 3D camera.
- Opening works for scenes this editor made, not for any ManimGX file.
