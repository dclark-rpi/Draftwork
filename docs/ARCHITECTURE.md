# Draftwork architecture

```
draftwork-app  (egui/eframe GUI)
   │   app bar · ribbon · canvas · command line · status bar · dialogs · options · plot dialog
   ▼
draftwork-commands  (command engine, prompts, coordinates, commands)
   │
   ├──► draftwork-plot (vector PDF output)
   ├──► draftwork-dwg  (native DWG reader and writer; optional external converters)
   │        │
   ├──► draftwork-dxf  (native DXF reader/writer)
   │        │
   ▼        ▼
draftwork-core  (Document, entities, layers, blocks, layouts, undo/redo, snaps, display list)
   │
   ▼
draftwork-geom  (vectors, transforms, arcs, curves, intersections, NURBS)

draftwork-i18n  (translations, used by every crate that shows text to the user)
```

Dependencies only point downwards: `core` knows nothing about file formats or the GUI,
and the GUI can be replaced (for example with a `wgpu` renderer) without touching the rest.

## Conventions
- Everything in the source code is in **English**: identifiers, comments, user-facing
  strings, documentation and commit messages.
- Translations live only in `crates/draftwork-i18n/locales/<lang>.tsv`.
- Every new command has at least one test that simulates typing on the command line.

## draftwork-i18n
- Source strings are English. `t!("text")` returns the translation for the current
  language (or the text itself); `tf!("{} objects", n)` translates a template and fills
  its `{}` placeholders in order.
- The table file has four kinds of rows (tab separated):
  `str` (string), `cmd` (local command name and aliases), `kw` (prompt option label and
  shortcut) and `word` (words accepted as input, e.g. `ALL`).
- Prompt messages, keywords, ribbon buttons, menu items and dialog buttons are
  translated where they are displayed, so most code just uses English literals.
- Commands always receive the English keyword key; the translated label and shortcut
  are accepted too, whatever the current language.

## draftwork-geom
Pure `f64` math. `Curve` (segment, arc, circle) is the common base for snaps,
intersections, TRIM/EXTEND and hit testing: every complex entity is split into curves.

## draftwork-core
- **`Document`**: tables (layers, linetypes, text and dimension styles), blocks, model
  space entities in drawing order, layouts and a `Header` with the system variables.
- **Transactions**: every change (`add`, `erase`, `replace`, `set_layer`) records a
  reversible `Change` in the open transaction; `undo`/`redo` apply them again.
  The command engine opens a transaction when a command starts, so a whole command is
  undone with a single `U`, as in AutoCAD.
- **Display list** (`render.rs`): every entity becomes `DrawItem`s (polylines, fills,
  texts, points) with colors and linetypes already resolved (ByLayer, ByBlock, layer 0
  inside blocks). It is GUI independent: the screen and the PDF plotter share it.
- **Spatial index** (`spatial.rs`): a lazy uniform grid for picking, snaps and culling,
  updated with the changed entities after an edit (rebuilt when an entity is inserted
  in the middle of the drawing order or many were removed).
- **Change log**: every revision of the document records the model space entities it
  changed (`None` for changes of layers, blocks or styles); `changes_since` gives them
  to the renderer and the spatial index. Each document instance has its own `uid`.
- **Snaps** (`snap.rs`): OSNAP search on the nearby entities, inside blocks too.

## draftwork-dxf
Code/value pair parser (ASCII and binary) → records → entities. Writing in R2000 with
handles, tables and the minimal dictionaries; the written files are validated by
opening them with AutoCAD 2022 (`accoreconsole`).

## draftwork-dwg
Native reader (`native` module), layered like the format:
- `bits`: bit-level reader for the DWG data types (BS, BL, BD, DD, MC, handles, CMC...);
- `container` / `container2007`: file containers (decryption of the R2004 header,
  page and section maps, Reed-Solomon de-interleaving, the two LZ77 variants) that
  produce the named sections;
- `objects`: object map, classes and object decoding (data, string and handle
  streams); each object becomes a list of DXF group codes, its extended data
  included. A MULTILEADER becomes the DXF CONTEXT_DATA groups (leaders and text)
  that the DXF reader draws; an ACAD_TABLE is read as the INSERT of its "*T" block,
  which the DXF reader turns into an editable table (`Table::from_grid`);
- `emit`: writes those objects as an in-memory DXF, read by `draftwork-dxf`, so all
  entity conversion logic is shared with DXF import.

- `write`: the native writer of AutoCAD 2000 (AC1015) files. The document is written
  as DXF by `draftwork-dxf`, the DXF records are parsed back (`dxfin`) and each one is
  encoded as the DWG object with the same handle: `bitw` (bit writer and CRC), `enc`
  (common object data and entities), `tables` (table controls and entries, block
  headers, dictionaries, layouts), `hdr` (header variables); `mod` builds the
  name/link context, adds the objects AutoCAD expects (VX table, ACAD_MLINESTYLE with
  the Standard style, ACAD_PLOTSETTINGS) and lays out the file: header with the
  section locators, header variables, classes, thumbnail, objects sorted by handle,
  object map, free space and template. R2000 files have no container, so the reader
  takes the sections from the same locator records (`r2000_sections`).
  AutoCAD 2004 (AC1018) files use the same objects with the R2004 encoding (a
  thread-local switch in `bitw`) and go into the paged container of `r2004`
  (LZ77 compression, masked data pages, section and page maps, CRC32 header), with
  the AuxHeader, ObjFreeSpace and RevHistory sections AutoCAD requires.
  AutoCAD 2010, 2013 and 2018 files go into the same container; their objects
  start with the handle stream size and an OT type, and a `BitW` made by
  `with_strings` sends its texts (UTF-16) to a string stream that `finish` (objects)
  or `with_bitsize` (header variables, classes) appends after the data. The
  version being encoded is a thread-local set by `write_version`.

`read_file` uses the native reader first and falls back to the `DwgBackend`
implementations (ODA File Converter, LibreDWG, AutoCAD Core Console). `write_file`
writes AutoCAD 2000, 2004, 2010, 2013 and 2018 natively; AutoCAD 2007 goes through a
backend when one is installed, otherwise the file is written natively as AutoCAD 2004. The `dwgdump`,
`dwgtypes` and `dwgwrite` examples help diagnose files.

## draftwork-plot
Converts the display list into PDF path operators: strokes with native dash patterns,
even-odd fills, Helvetica texts with real metrics. `PlotSettings` holds paper,
orientation, plot area, scale (fit or ratio), offset or centering, upside-down plotting,
pen assignments (none, `monochrome.ctb`, `Grayscale.ctb`), lineweights and the plot stamp.
Layouts are plotted at 1:1 with the model clipped by each viewport.

## draftwork-commands
- `Command` is a state machine: `start` → `Prompt`, then `input(Input)` → `Step`.
- `Engine` parses the typed text according to the `Prompt` (point, value, angle,
  selection, object, text, keywords) and handles Enter/ESC/repeat and U/REDO.
- `Registry` maps the English name, the translated names and the aliases to a factory.
- Actions concerning the interface (zoom, dialogs, files, plotting) are `Request`s that
  the application executes.

### Adding a command
1. Create a struct implementing `Command` (see `draw.rs` for examples).
2. Register it in `default_registry()` with `cmd!("NAME", ["ALIAS"], "Description", Type::default())`.
3. Add its translated name and aliases to `locales/it.tsv` (`cmd` row) and its strings (`str` rows).
4. Add a test in `lib.rs` that simulates typing.

## draftwork-app
- `canvas.rs`: view, zoom/pan, OSNAP/ORTHO/POLAR/OTRACK, window/crossing selection, grips.
- `raster.rs`: the display list cache (built in parallel, one entry per entity) and its
  drawing with egui: texts, points, infinite lines, highlights of texts and fills, and
  everything when the GPU is not available. Edits update only the entities named by
  the document change log (`Document::changes_since`); a zoom needing another chord
  tolerance rebuilds the list in a background thread from `Document::render_snapshot`
  (the document without its undo history; entities and blocks are shared `Arc`s, so
  the copy costs one pointer each), adopted when ready with its index already built;
  the old list is freed in another thread.
- `gpu.rs`: GPU drawing (wgpu paint callback). The lines (instanced quads widened in
  the vertex shader, antialiased) and the fills of the display list are uploaded once,
  in coordinates relative to the drawing center; a frame writes only the view uniforms.
  The draw order is kept by alternating runs of lines and fills; the selection is the
  same lines drawn again with the highlight colour. Edited entities are hidden in the
  base scene (their bytes zeroed in the GPU buffers) and drawn by a delta scene. The
  cache records the generation of the last change of each entity, and the delta
  scene holds the entities changed after the generation its base was built from.
  The base is rebuilt at once for another document or other colours; after a zoom
  that rebuilt the cache, or when the edits exceed a quarter of the drawing, it is
  rebuilt in a background thread from the shared cache entries while the current
  base and delta stay on screen; that thread also creates its GPU buffers (the wgpu
  device is shared), so adopting it costs nothing in the frame. Each pass of a frame (drawing,
  highlights, layout viewports, plot preview) has its own uniform slot.
  Texts are glyph quads cut out of the atlas of `glyphs.rs`. SHX texts (`Prim::Shx`,
  one primitive per text line) are strokes: each glyph used is added once to a
  library of segments in font units shared by all the scenes, each character is a
  record with its placement and colour, and the vertex shader reads both from
  storage buffers (4 bytes per segment of a character instead of a 28 byte line).
  Without storage buffers in the vertex stage (or with `DRAFTWORK_NO_GPU_SHX=1`) the
  characters are expanded into lines.
- `glyphs.rs`: the glyph atlas of the GPU texts. Each glyph of the TrueType fonts
  (the text style font, Arial, the interface font as fallbacks; read with
  `ab_glyph`) is rasterized once at 64 px and stored as a signed distance field
  (exact two-pass distance transform, refined with the edge coverage); the fragment
  shader turns the distance into a one-pixel antialiased edge, with four samples and
  slightly bolder strokes when the text is small. Layout follows the egui drawing
  (capital height, alignments, fit) plus the width factor of the style.
  `DRAFTWORK_NO_GPU=1` forces the egui drawing; `DRAFTWORK_PROFILE=1` writes frame times
  to `%TEMP%\draftwork_profile.txt` (with `_SELECT`, `_LAYOUT`, `_NOZOOM` variants).
- `appbar.rs`: application bar used as the title bar (File menu, quick actions, drawing
  tabs, window buttons).
- `ribbon.rs`: ribbon described as data (groups of commands and a few fixed-width
  controls), fitted to the window width; command search in the tab row.
- `options.rs`: options window (pages, search, collapsible sections, Apply / Cancel).
- `cmdline.rs`, `statusbar.rs`, `dialogs.rs`: command line, status bar, palettes and dialogs.
- The look (application bar, ribbon, options window, palette, IBM Plex Sans) follows
  SolidCraft's design; see `docs/THIRD_PARTY.md`.
- `plotdlg.rs`: the plot dialog (page setup, plotter, paper, plot area, offset, scale,
  plot style table, options, orientation, partial and full preview).
- `settings.rs`: preferences saved in `%APPDATA%\Draftwork\settings.ini`.
