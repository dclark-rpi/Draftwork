# Available commands

Commands can be typed anywhere (there is no need to click on the command line) and are
confirmed with **Enter** or **Space**. The English name (also with the `_` prefix, e.g.
`_LINE`), the translated name of the selected language and the aliases are accepted.
The Italian names are listed in `crates/draftwork-i18n/locales/it.tsv`.

| Command | Alias | Notes |
|---|---|---|
| LINE | L | Close / Undo |
| PLINE | PL | Arc, Close, Undo, Width |
| CIRCLE | C | center-radius, Diameter, 2P, 3P |
| ARC | A | 3 points, Center |
| RECTANG | REC | Center, Dimensions |
| POLYGON | POL | inscribed / circumscribed |
| ELLIPSE | EL | axis, Center |
| POINT | PO | multiple points |
| TEXT | DT | single line, several lines |
| MTEXT | T, MT | `\P` for a new line |
| XLINE / RAY | XL | Hor, Ver |
| SPLINE | SPL | control vertices (CV method, degree 3), Close, Undo |
| DONUT | DO | inside and outside diameter, then centers |
| REVCLOUD | | Rectangular, Polygonal, Object, Arc length |
| ERASE | E, Del | |
| MOVE | M | Displacement |
| COPY | CO, CP | multiple copies, Undo |
| ROTATE | RO | Copy |
| SCALE | SC | Copy |
| MIRROR | MI | erase source Yes/No |
| OFFSET | O | distance or Through; lines, arcs, circles, polylines |
| TRIM | TR | quick mode (every object is an edge), Fence |
| EXTEND | EX | lines, arcs, open polylines |
| FILLET | F | lines, Radius (0 = sharp corner), Polyline |
| EXPLODE | X | polylines, blocks, dimensions, multiline texts |
| CHAMFER | CHA | lines, Distance, Polyline |
| BREAK / BREAKATPOINT | BR, BP | First point |
| ARRAYRECT / ARRAYPOLAR | AR | rows, columns, spacing / center, count |
| STRETCH | S | crossing window from right to left |
| MATCHPROP | MA | |
| HATCH | H | closed boundaries; Select objects, Pattern, Scale, Angle |
| LAYOFF, LAYFRZ, LAYLCK, LAYULK, LAYMCUR, LAYON, LAYTHW | | layer tools |
| JOIN | J | contiguous lines, arcs, polylines |
| LENGTHEN | LEN | DElta, Percent, Total |
| ALIGN | AL | 1 or 2 pairs of points, optional scaling |
| ARRAYPATH | ARP | evenly spaced copies along a path |
| DIMLINEAR | DLI | automatic horizontal/vertical, Enter = select object |
| DIMALIGNED | DAL | |
| DIMRADIUS / DIMDIAMETER | DRA / DDI | |
| DIMANGULAR | DAN | two lines or an arc |
| DIMCONTINUE / DIMBASELINE | DCO / DBA | from the last linear dimension |
| DIMSTYLE | D | dimension style manager |
| MLEADER | MLD, LEADER, LE | arrowhead, landing, text; grips move the landing with the text; saved as LEADER + MTEXT |
| TABLE | TB | columns, data rows, insertion point; cells in the Table Editor (Properties → Edit cells...) |
| DIMSCALE / DIMTXT / DIMASZ | | overall scale, text height, arrow size of the current dimension style |
| CANNOSCALE | ANNOSCALE | annotation scale (e.g. `1:50`), also in the status bar |
| BLOCK | B | turns the selection into a block (attributes get their default values) |
| INSERT | I | dialog with thumbnails; INSERTCMD from the command line; asks the attribute values |
| ATTDEF | ATT | attribute definition: modes (Invisible/Constant/Preset), tag, prompt, default value |
| ATTEDIT | ATE, EATTEDIT | edits the attribute values of a block reference in a dialog |
| ATTSYNC | | updates the attributes of the references of a block to its definitions |
| BEDIT | BE | block editor: the block contents become the drawing, base point at the origin |
| BSAVE | | saves the block in the block editor (the references are updated) |
| BCLOSE | | closes the block editor, asking whether to save |
| WBLOCK | W | writes objects to a new DXF |
| PURGE | PU | unused blocks and layers |
| MVIEW | MV | viewport in the active layout: two corners or Fit; scale in the Properties palette |
| MSPACE | MS | edits the model through a viewport of the layout (also: double click inside it, or MODEL in the status bar) |
| PSPACE | PS | back to the paper space (also: double click outside the viewport) |
| PLOT | Ctrl+P | plot dialog (see below) |
| -PLOT | | plot area on the command line: Extents, Display, Window |
| COPYCLIP / CUTCLIP / PASTECLIP | Ctrl+C / X / V | across drawings too |
| COPYBASE / PASTEORIG | | copy with a base point, paste at the original coordinates |
| GRADIENT | GD | gradient fill of closed boundaries: Type, Colors, Angle, Centered (kept in DXF and DWG; also changed in Properties) |
| MEASUREGEOM | MEA | distance, radius, angle (of an arc, between two lines, of three points), area |
| UNITS | UN | drawing units: lengths, angles, insertion units |
| LIMITS | | drawing limits; ON / OFF checks them |
| UCS | | user coordinate system: origin and point on the X axis, World, Previous, Object, Z (rotation), 3point; kept in DXF and DWG |
| DDPTYPE | PTYPE | point style: the 20 symbols and their size (also PDMODE, PDSIZE) |
| PASTEBLOCK | Ctrl+Shift+V | pastes the clipboard as a block (named `A$C…` as in AutoCAD) |
| SCALETEXT | | new height or Scale factor of the selected texts |
| QSELECT | | quick select dialog: type, property, operator, value, include/exclude |
| CAL | | calculator: + - * / ^, ( ), sqrt, sin/cos/tan (degrees), pi... |
| ZOOM | Z | All, Center, Extents, Previous, Window, nX |
| DIST | DI | |
| ID | | |
| LIST | LI | |
| LTSCALE | LTS | |
| REGEN | RE | |
| LAYER | LA | layer properties manager: click a row, Ctrl+click for several, Shift+click for a block; a change on a selected row is made on all of them |
| -LAYER | -LA | layers from the command line: ?, Make, Set, New, Rename, On, Off, Color, Linetype, Lineweight, Plot, Freeze, Thaw, Lock, Unlock (lists with commas and wildcards `*` `?`) |
| SCRIPT / -SCRIPT | SCR | runs a script (.scr): what it contains is typed as on the command line, a space or the end of a line is Enter (only the end of a line for texts), `;` starts a comment, `_X` is the English option; Esc stops it |
| DELAY | | pause in a script, in milliseconds |
| PROPERTIES | PR, Ctrl+1 | |
| OSNAP | OS | |
| OPTIONS | OP | theme, interface, language, crosshairs, DWG |
| ABOUT | | version, license, links, update check |
| NEW / OPEN / QSAVE / SAVEAS / QUIT | Ctrl+N/O/S | |
| U, UNDO / REDO | Ctrl+Z / Ctrl+Y | |

## Plot dialog
- **Page setup**: `<None>` or `<Previous plot>` (the last used settings).
- **Printer/plotter**: `Draftwork PDF.pc3` (vector PDF writer, the file is chosen with
  *Browse for Plot File*) or any installed Windows printer: vector output through the
  printer driver, paper size and orientation passed to the driver, number of copies,
  optional *Plot to file*. A sheet larger than the printer paper is scaled to fit.
- **Paper size**: ISO A4–A0, B4–B3, ANSI A–E, Legal, ARCH C–E.
- **Plot area**: Display, Extents, Window< (pick two corners), Layout.
- **Plot offset**: X/Y from the printable area or *Center the plot*.
- **Plot scale**: *Fit to paper* or a standard scale (1:1 … 1:1000, 2:1 … 10:1) or a
  custom `mm = units` ratio; *Scale lineweights*.
- **Plot style table**: None, `monochrome.ctb`, `Grayscale.ctb`.
- **Plot options**: object lineweights, plot stamp, open in the PDF viewer when done.
- **Drawing orientation**: Portrait, Landscape, Plot upside-down.
- **Preview...**: full-screen preview (Esc or Enter closes it, *Plot* plots directly).

## Coordinates
- `100,50` absolute · `@20,0` relative to the last point · `@50<30` relative polar
- a single number = direct distance in the cursor direction
- with a UCS (UCS command) coordinates and polar angles are along its axes; `*100,50` and `@*20,0` are world coordinates
- ORTHO, POLAR, snap, grid, crosshairs, the status bar, ID and DIST follow the current UCS
- simple expressions: `100/3`, `25+12.5`

## Customization
- **Options → Shortcut keys**: every shortcut can be changed (click the combination,
  then press the new keys); saved in `%APPDATA%\Draftwork\keys.ini`.
- **Options → Command aliases**: personal `acad.pgp`-style aliases, saved in
  `%APPDATA%\Draftwork\aliases.pgp`.
- "Space = Enter / repeat last command" and "right click = Enter" are set in
  **Options → Selection and input**.
- **Options → Display → Language**: System, English or Italian.

## Dimension sizes
- **Dimension style** (DIMSTYLE), with the tabs Lines and arrows, Text, Fit, Units, Tolerances and a live preview: line color, baseline spacing, extension lines (offset, extension, suppression of the 1st/2nd), arrowheads and size, text style, color, height and placement (above the line or centered in the line), overall scale or annotative, precision, decimal separator, suffix, tolerances (± when equal, otherwise stacked). Changes update the dimensions using the style.
- **Annotative** styles: sizes are paper sizes, multiplied by the **annotation scale** chosen in the status bar (or with CANNOSCALE): at 1:50 a 2.5 text is 125 drawing units.
- **Overrides** of a single dimension: Properties palette → Dimension (overall scale, text height, arrow size; ↺ goes back to the style value). Saved in DXF as AutoCAD does (DSTYLE xdata).

## ORTHO and snaps
With ORTHO on, an object snap or a tracking alignment gives the coordinate along the ortho direction: the segment stays horizontal or vertical and a dotted line shows the alignment. A snap chosen with Shift + right click uses the exact point.

With ORTHO and POLAR off, a segment close to horizontal or vertical (about 8 pixels) locks to it, with a dotted alignment line; move a little further to release it. It can be turned off in **Options → Drafting** (horizontal/vertical magnet).

## Layouts
- Click a layout tab to edit its paper space: every command works on the sheet (title blocks, notes, dimensions).
- **MVIEW** creates a viewport showing the model; select it to set its standard or custom scale and view center in the Properties palette.
- Right click on a layout tab: New layout, Rename, Delete, Paper size (A4–A0, landscape or portrait); the **+** button adds a layout.
- Layouts are saved in DXF/DWG with their viewports and sheet size, and plotted 1:1 from the plot dialog.

## Properties palette
- Title band buttons: options menu (≡: dock on the left, dock on the right, floating window that can be moved and resized anywhere), collapse («: a thin strip with the vertical title, click it to open the palette again) and close (✕; Ctrl+1 shows it again). The floating palette is moved by dragging its title band.
- The position is remembered between sessions.

## Mouse
- wheel: zoom at the cursor · dragged middle button: pan · middle double click: zoom extents
- right click: context menu (repeat, recent, edit, command options); Shift+right click: temporary snap
- selection: click on an object, window from the left (blue) or crossing from the right (green), Shift to remove
- grips: click a blue grip of a selected object to stretch/move it

## Function keys
F1 command list · F2 history · F3 OSNAP · F7 grid · F8 ORTHO · F9 SNAP · F10 POLAR · F11 OTRACK ·
F12 dynamic input · Ctrl+9 command line · Ctrl+0 clean screen · Del erases the selection · ESC cancels
