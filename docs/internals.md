# How it is built

| Part | What it does |
| --- | --- |
| `src/project` | The scene source: one string, read in place and edited by replacing pieces of it |
| `src/catalog` | Everything Manim has, as static tables |
| `src/engine.rs` | The link to the Python process; its type says whether it is ready |
| `src/sound.rs` | Plays the scene's sound |
| `src/agent.rs` | The MCP server: `find`, `read`, `edit`, `look`, `export` |
| `src/studio` | The window |
| `python/manim_gui.py` | The timeline runtime a project imports, and the preview's worker |
| `python/catalog.py` | Writes `src/catalog/data.rs` from an installed ManimGX |

`MANIM_GUI_PYTHON` names a Python to use in place of uv; it needs `manimgx==0.1.1`.

After a ManimGX release, change the version in `src/config.rs` and write the tables again:

```sh
uv run --no-project --python ">=3.13" --with manimgx==0.1.1 python python/catalog.py > src/catalog/data.rs
cargo fmt
```

To release, set the version in `Cargo.toml` and push a tag like `v0.1.0`. The workflow builds every
platform and drafts the release.
