<h1 align="center">manim-gui</h1>
<p align="center">A motion editor for <a href="https://www.manim.community">Manim</a>.</p>

![Orbiting the camera around a 3D surface, with its keyframes on the timeline](docs/camera-3d.gif)
<p align="center"><b>3D camera</b>: keyframe tilt, orbit and zoom around surfaces</p>

| Keyframes and easing                                                                      | Live LaTeX                                                                    |
| ----------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------- |
| ![Four circles moving between the same keyframes with different easings](docs/easing.gif) | ![Typing LaTeX and seeing it typeset in the scene](docs/latex.gif)            |
| **Multi-select editing**                                                                  | **Color wheel, ring and CIE picker**                                          |
| ![Selecting four shapes with a marquee and moving them](docs/multi-select.gif)            | ![Changing a fill color on the wheel while the scene updates](docs/color.gif) |
| **Animation previews on hover**                                                           | **MCP server for AI agents**                                                  |
| ![An animation playing in a tooltip in the library](docs/hover.gif)                       | ![An agent building a scene in the open editor](docs/agent.gif)               |

Also: sound in the preview, picture, SVG and audio import, undo and redo, and video export.

## Get it

1. Install [uv](https://docs.astral.sh/uv/getting-started/installation/).
2. Download manim-gui from [Releases](https://github.com/ppmpreetham/manim-gui/releases/latest), unpack it and open it.

The first start takes a little longer, while uv downloads Manim. Then see the
[keyboard and mouse shortcuts](docs/SHORTCUTS.md).

<details>
<summary>The system blocks it, or you want to build it yourself</summary>

The downloads are not signed. On Windows choose _More info_, then _Run anyway_; on macOS run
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
editor: `manimgx render scene.py`.

- Scenes run on [ManimGX](https://github.com/academa-labs/manimgx), Manim's API on a Rust engine.
  It opens scenes made here, not any Manim file.
- Handles in the picture do not follow a tilted 3D camera.

[Shortcuts](docs/SHORTCUTS.md) · [How it is built](docs/internals.md) · [MIT](LICENSE)
