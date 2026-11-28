# SmartCAD

Lightweight 2D CAD written in Rust, with an AutoCAD-style interface and commands.
Reads and writes **DXF** and **DWG** natively, with no external tools: DWG files are
read from AutoCAD 2000 to 2018+ and written as AutoCAD 2000 (opened by every
AutoCAD release and by the other CAD programs).
The user interface is available in English and Italian.

## Requirements
- Stable Rust (installed with `rustup`).
- Optional: [ODA File Converter](https://www.opendesign.com/guestfiles/oda_file_converter),
  LibreDWG (`dwg2dxf` / `dxf2dwg` on the `PATH`) or an AutoCAD installation (Core Console),
  only to save DWG versions newer than AutoCAD 2000 or to open DWG files the native
  reader does not support (R14 and older).

## Running
```sh
cargo run --release              # starts the application
cargo run --release -- file.dxf  # opens a drawing directly
cargo test --workspace           # runs all the tests
```

## Structure
| Crate | Role |
|---|---|
| `smartcad-geom` | 2D math: vectors, transforms, arcs, intersections, NURBS, triangulation |
| `smartcad-i18n` | Localization: English source strings, translation tables (`locales/*.tsv`) |
| `smartcad-core` | Document model: entities, layers, blocks, layouts, undo/redo, snaps |
| `smartcad-dxf` | DXF import/export |
| `smartcad-dwg` | Native DWG reader and writer (AutoCAD 2000); optional external converters |
| `smartcad-commands` | Command engine, coordinate parser, drawing, editing, dimension and block commands |
| `smartcad-plot` | Vector PDF plotting (model and layouts) |
| `smartcad-app` | Graphical interface (egui): ribbon, drawing area, command line, dialogs |

See [docs/ROADMAP.md](docs/ROADMAP.md) for the development plan,
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the architecture and
[docs/COMMANDS.md](docs/COMMANDS.md) for the command list.

## Language
The language follows the operating system by default and can be changed in
**Options → Display → Language**. Commands, aliases and options can always be typed
in English (e.g. `_LINE`) and in the translated form.

## License
MIT or Apache-2.0.

> AutoCAD is a trademark of Autodesk, Inc. SmartCAD is an independent project and
> contains no Autodesk code, icons or assets.
