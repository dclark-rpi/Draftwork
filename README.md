<p align="center">
  <img src="docs/screenshots/icon.png" width="96" height="96" alt="Draftwork" />
</p>

<h1 align="center">Draftwork</h1>

<p align="center">
  <strong>A fast 2D CAD written in pure Rust, with the commands and the workflow of AutoCAD.</strong><br />
  Opens and saves <b>DWG</b> and <b>DXF</b> natively, with no external tools and no Autodesk code.
  Draw, dimension and plot with the commands you already know, typed in English or in Italian.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-2024-B7410E?logo=rust&logoColor=white" alt="Rust 2024" />
  <img src="https://img.shields.io/badge/DWG-2000%E2%80%932018-1C70D0" alt="DWG 2000 to 2018" />
  <img src="https://img.shields.io/badge/DXF-R12%E2%80%932018-1C70D0" alt="DXF R12 to 2018 (read)" />
  <img src="https://img.shields.io/badge/GPU-wgpu-5E4AE3" alt="GPU drawing with wgpu" />
  <img src="https://img.shields.io/badge/platform-Windows%20%C2%B7%20Linux%20%C2%B7%20macOS%20(planned)-555" alt="Platforms" />
  <img src="https://img.shields.io/badge/UI-English%20%C2%B7%20Italiano-2EA44F" alt="English and Italian" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-Apache--2.0%20%2B%20Commons%20Clause-blue" alt="Apache-2.0 with Commons Clause" /></a>
</p>

![Draftwork: a floor plan with walls, hatches, doors, windows, dimensions, room names and a table, the ribbon with the Home tab and the Properties palette](docs/screenshots/main.png)

*A small apartment plan made in Draftwork: walls hatched with ANSI31, doors, windows, linear
dimensions, texts and an editable table, with the ribbon, the Properties palette and the command
line. The drawing is in [docs/screenshots/demo.dxf](docs/screenshots/demo.dxf).*

> **Formerly SmartCAD.** Up to version 0.2.7 the program was called SmartCAD. Those versions
> cannot update themselves to Draftwork: download the new package once from the
> [releases](https://github.com/manufino/Draftwork/releases). Settings, shortcuts, aliases and
> fonts are copied from `%APPDATA%\SmartCAD` the first time Draftwork starts.

## Why Draftwork

- **Your files stay yours.** DWG files from AutoCAD 2000 to 2018 are read and written by
  Draftwork's own code. Saved in their own version, they keep even what Draftwork does not
  edit: 3D solids, dynamic blocks, constraints, fields, other programs' data.
- **Your habits stay too.** `L`, `C`, `TR`, `O`, `CO`, Space to repeat, grips, object snaps,
  polar tracking, dynamic input, the ribbon tabs, right-click menus and double clicks work as
  in AutoCAD.
- **It is fast.** The drawing is on the GPU: panning and zooming cost the same with 20,000 or
  with 20 objects. Drawings of a few megabytes open faster than in AutoCAD; very large ones
  (over 100 MB) take a little longer for now.

## What works

- **Drawing:** line, polyline, circle, arc, rectangle, polygon, ellipse, spline (fit points and
  control vertices), point, divide, measure, xline, ray, donut, revision cloud, sketch, hatch
  (predefined patterns, islands), boundary, wipeout.
- **Editing:** move, copy, rotate, scale, mirror, stretch, offset, trim and extend, fillet and
  chamfer, arrays (rectangular, polar, path), break, join, lengthen, align, explode, match
  properties, draw order, overkill, polyline, spline and hatch editing, groups, find and replace.
- **Annotation:** single line and multiline texts with SHX and TrueType fonts, dimensions
  (linear, aligned, angular, radius, diameter, ordinate, continue, baseline, quick dimension),
  associative dimensions, dimension styles with AutoCAD's units and tolerances, leaders and
  multileaders, tables, center marks and centerlines; geometric tolerances and multilines are read, drawn and written.
- **Blocks:** block and write block, insert with attributes, block editor, edit in place
  (REFEDIT), blocks palette with libraries from other drawings, dynamic blocks (visibility states,
  linear, flip and rotation parameters), external references.
- **Layers:** layer manager, isolate, merge, delete, freeze and lock from the ribbon, layers
  frozen per viewport.
- **Layouts:** paper space, viewports (also clipped), model space through a viewport.
- **Output:** plot to PDF or to Windows printers with an AutoCAD-style dialog, plot styles,
  scales, preview.
- **Clipboard:** copy and paste between drawings, copy with base point, paste as block, paste to
  the original coordinates.
- **Files:** DXF read (R12 to 2018) and written (AutoCAD 2000), DWG read (2000 to 2018) and written (2000, 2004,
  2010, 2013, 2018), raster images, automatic save with recovery.

The full list is in [docs/COMMANDS.md](docs/COMMANDS.md); the plan is in
[docs/ROADMAP.md](docs/ROADMAP.md).

## Screenshots

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/clipboard.png" alt="The Paste split button of the Clipboard panel open: Paste, Paste as Block, Paste to Original Coordinates" /></td>
    <td width="50%"><img src="docs/screenshots/annotate.png" alt="The light interface with the Annotate tab and every object of the drawing selected, with its grips" /></td>
  </tr>
  <tr>
    <td><em>The Clipboard panel: Paste, Paste as Block, Paste to Original Coordinates.</em></td>
    <td><em>The light interface, the Annotate tab and a selection with its grips.</em></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/italian.png" alt="The Italian interface with the dimension menu open" /></td>
    <td></td>
  </tr>
  <tr>
    <td><em>The same drawing in Italian, with the dimension menu open.</em></td>
    <td></td>
  </tr>
</table>

## DWG without loss

| | AutoCAD 2000 | 2004 | 2007 | 2010 | 2013 | 2018 |
|---|:-:|:-:|:-:|:-:|:-:|:-:|
| Read | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ |
| Written | ✔ | ✔ | via a converter ¹ | ✔ | ✔ | ✔ |
| What Draftwork does not read kept when saving in the same version | | ✔ | | ✔ | ✔ | ✔ |

¹ ODA File Converter, LibreDWG or AutoCAD Core Console when installed; otherwise the file is
saved as AutoCAD 2004.

Every file written is checked against AutoCAD 2022: the 96 drawings of its samples and real
project drawings open with no AUDIT errors. Before overwriting a drawing, Draftwork says what it
cannot keep.

## Build from source

Draftwork needs a recent stable [Rust](https://rustup.rs) (edition 2024).

```sh
cargo run --release                      # starts the application
cargo run --release -- drawing.dwg       # opens a drawing directly
cargo test --workspace                   # runs the tests
```

Ready-made builds are on the [releases page](https://github.com/manufino/Draftwork/releases): unzip
the portable package anywhere and start `Draftwork.exe`, nothing to install. Draftwork then tells
you in its title bar when a new release is out and updates itself in place (Options ▸ Open and
Save ▸ Updates turns the check off).

On Windows the executable gets its icon when `windres` (GNU toolchain) or `rc` (Microsoft
toolchain) is on the `PATH`; without it, it is built all the same.

## Using it

- Type commands anywhere, there is no need to click on the command line. **Enter** or
  **Space** confirms; **Space** on an empty line repeats the last command.
- English names (`LINE`, also `_LINE`), Italian names (`LINEA`) and aliases (`L`) are all
  accepted, whatever the language of the interface. Aliases and shortcut keys can be changed in
  **Manage → Shortcut Keys**.
- **F1** lists the commands; **F3** object snaps, **F8** ortho, **F10** polar, **F11** object
  tracking, **F12** dynamic input.
- The language follows the system and can be changed in **Options → Display → Language**.

## Project layout

| Crate | Role |
|---|---|
| `draftwork-geom` | 2D math: vectors, transforms, arcs, intersections, NURBS, triangulation |
| `draftwork-i18n` | Localization: English source strings, translation tables (`locales/*.tsv`) |
| `draftwork-core` | Document model: entities, layers, blocks, layouts, undo/redo, snaps |
| `draftwork-dxf` | DXF reader and writer |
| `draftwork-dwg` | Native DWG reader and writer, AutoCAD 2000 to 2018 |
| `draftwork-commands` | Command engine, coordinate parser, drawing, editing, dimension and block commands |
| `draftwork-plot` | Plotting to PDF and printers |
| `draftwork-app` | The interface (egui and wgpu): ribbon, drawing area, command line, palettes, dialogs |

More in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Roadmap

Next: grips for the dynamic block parameters, AutoCAD tables with merged cells and cell styles,
UCS, raster output, Linux and macOS builds, installers. The whole plan, with what is done and
what is missing, is in [docs/ROADMAP.md](docs/ROADMAP.md).

## Licence

Draftwork is free to use, also for work, in companies and for commercial projects: you may
use it, study it, change it and share it at no charge. **You may not sell it**: neither the
program nor a product or service whose value comes, entirely or substantially, from it
(hosting, support and consulting included).

The licence is the [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0) with the
[Commons Clause](https://commonsclause.com) condition: see [LICENSE](LICENSE). For any other use,
contact the author. Third-party libraries keep their own licences: see
[docs/THIRD_PARTY.md](docs/THIRD_PARTY.md).

## Trademarks

AutoCAD and DWG are trademarks of Autodesk, Inc. Draftwork is an independent project, not
affiliated with or endorsed by Autodesk, and contains no Autodesk code, icons or assets; the DWG
format is read and written from the public Open Design Alliance specification. AutoCAD is named
only to describe compatibility.
