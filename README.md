<h1 align="center">manim-gui</h1>
<p align="center">A motion editor for <a href="https://www.manim.community">Manim</a>. Drag, keyframe, export.</p>

![Orbiting the camera around a 3D surface, with its keyframes on the timeline](docs/camera-3d.gif)
<p align="center"><b>3D camera</b>: keyframe tilt, orbit and zoom around real surfaces</p>

| Keyframes and easing | Live LaTeX |
| --- | --- |
| ![Four circles moving between the same keyframes with different easings](docs/easing.gif) | ![Typing LaTeX and seeing it typeset in the scene](docs/latex.gif) |
| **Multi-select editing** | **Color wheel, ring and CIE picker** |
| ![Selecting four shapes with a marquee and moving them](docs/multi-select.gif) | ![Changing a fill color on the wheel while the scene updates](docs/color.gif) |
| **Animation previews on hover** | **MCP server for AI agents** |
| ![An animation playing in a tooltip in the library](docs/hover.gif) | ![An agent building a scene in the open editor](docs/agent.gif) |

Also: motion paths by dragging in the picture, audio in the preview, SVG and image import, undo for
everything, and MP4 export.

## Get it

1. Install [uv](https://docs.astral.sh/uv/getting-started/installation/).
2. Download manim-gui from [Releases](https://github.com/ppmpreetham/manim-gui/releases/latest), unpack it and open it.

The first start takes a little longer, while uv downloads Manim.

<details>
<summary>The system blocks it, or you want to build it yourself</summary>

The downloads are not signed. On Windows choose *More info*, then *Run anyway*; on macOS run
`xattr -d com.apple.quarantine manim-gui`.

With [Rust](https://rustup.rs), and on Linux the packages listed in
[release.yml](.github/workflows/release.yml):

```sh
cargo install --locked --git https://github.com/ppmpreetham/manim-gui
```

</details>

## Give it to your agent

The same program is an MCP server. Use the full path of where you unpacked it:

```sh
claude mcp add manim-gui -- /path/to/manim-gui --mcp
```

<details>
<summary>Cursor, Claude Desktop and others</summary>

```json
{ "mcpServers": { "manim-gui": { "command": "/path/to/manim-gui", "args": ["--mcp"] } } }
```

</details>

Then ask for an animation. Open its file in the window to watch it being made; Ctrl+Z takes back
what you do not like.

## Keys

| | | | |
| --- | --- | --- | --- |
| <kbd>Space</kbd> | Play | <kbd>Ctrl</kbd> <kbd>Z</kbd> / <kbd>Y</kbd> | Undo, redo |
| <kbd>←</kbd> <kbd>→</kbd> | One frame | <kbd>Ctrl</kbd> <kbd>D</kbd> | Duplicate |
| <kbd>J</kbd> <kbd>K</kbd> | Previous, next key | <kbd>Ctrl</kbd> <kbd>A</kbd> | Select all |
| <kbd>[</kbd> <kbd>]</kbd> | Trim to the playhead | <kbd>Esc</kbd> | Cancel a drag |

<details>
<summary>All of them</summary>

| Key | Does | Key | Does |
| --- | --- | --- | --- |
| Home End | Start or end | Ctrl+[ Ctrl+] | Send backward, bring forward |
| = - \ | Zoom in, out, all | H | Show or hide |
| U | Only the selected layer's rows | Ctrl+F | Search the library |
| Ctrl+N O S | New, open, save | Ctrl+M | Export a video |
| Ctrl+I | Import a picture, SVG or sound | Delete | Delete |
| Shift in a drag | Faster, or one axis, or 15° steps | Alt in a drag | Finer, or no snapping |
| Ctrl or Shift, click | Select several | Right-click | Easing, Python, reset |

On macOS, Ctrl is ⌘.

</details>

## Good to know

- A project is a plain Python scene, so you can always read it, change it and render it without the
  editor: `manimgx render scene.py`.
- Scenes run on [ManimGX](https://github.com/academa-labs/manimgx), Manim's API on a Rust engine.
  It opens scenes made here, not any Manim file.
- Handles in the picture do not follow a tilted 3D camera.

[How it is built](docs/internals.md) · [MIT](LICENSE)
