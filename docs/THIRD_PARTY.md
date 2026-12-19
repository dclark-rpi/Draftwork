# Third-party material

| Material | Where | Source | Licence |
|---|---|---|---|
| IBM Plex Sans (variable, unmodified) | `crates/draftwork-app/assets/fonts/ibm-plex-sans/IBMPlexSans-Variable.ttf` | IBM Corp., https://github.com/IBM/plex; licence text next to the font (`OFL.txt`) | SIL Open Font License 1.1 |
| Ribbon fitting algorithm (`fit`) and interface design ideas (application bar, ribbon, preferences window, colour palette) | `crates/draftwork-app/src/ribbon.rs`, `appbar.rs`, `theme.rs`, `dialogs.rs` | SolidCraft, https://github.com/bherbruck/solidcraft (`crates/ui-kit`, `crates/theme`), adapted | MIT OR Apache-2.0 |
| How updates are found, offered and put in place (release check, title bar button, checksum, executable swap) | `crates/draftwork-app/src/update.rs` | SolidCraft (`crates/ui-egui/src/update.rs`, `update/install.rs`), approach followed, code written anew | MIT OR Apache-2.0 |

SolidCraft's name, logo and icon artwork are not used: Draftwork's icons are its own,
drawn in code (`crates/draftwork-app/src/icons.rs`).

## SolidCraft copyright notice (MIT)

Copyright (c) 2026 SolidCraft contributors

Permission is hereby granted, free of charge, to any person obtaining a copy of this software
and associated documentation files (the "Software"), to deal in the Software without
restriction, including without limitation the rights to use, copy, modify, merge, publish,
distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING
BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
