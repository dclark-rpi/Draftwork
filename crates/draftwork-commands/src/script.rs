// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.

//! Scripts (.scr) and the command line versions of commands they use: -LAYER, DELAY.

use crate::engine::{Command, Ctx, Request};
use crate::prompt::{Input, InputMode, Prompt, Step};
use draftwork_core::color::{Color, Rgb};
use draftwork_core::{Layer, LineWeight};
use draftwork_i18n::tf;

// ------------------------------------------------------------------ script reader

/// A script being run: what is typed, one input at a time, as AutoCAD reads it. A space
/// or the end of a line confirms what precedes it (a space or a line alone is an Enter);
/// at a prompt for text only the end of the line does, so texts can have spaces.
/// Lines starting with `;` are comments; `"..."` keeps spaces in a name.
#[derive(Clone, Debug, Default)]
pub struct Script {
    text: Vec<char>,
    pos: usize,
    /// File name, for the messages.
    pub name: String,
}

impl Script {
    pub fn new(name: &str, text: &str) -> Self {
        Self { text: text.replace("\r\n", "\n").replace('\r', "\n").chars().collect(), pos: 0, name: name.to_string() }
    }

    pub fn is_done(&self) -> bool {
        self.skip_comments_at(self.pos) >= self.text.len()
    }

    /// Position after the comment lines starting at `pos` (only at the start of a line).
    fn skip_comments_at(&self, mut pos: usize) -> usize {
        while (pos == 0 || self.text.get(pos - 1) == Some(&'\n')) && self.text.get(pos) == Some(&';') {
            while pos < self.text.len() && self.text[pos] != '\n' {
                pos += 1;
            }
            pos += 1;
        }
        pos.min(self.text.len().max(pos))
    }

    /// The next input; `text_prompt` when the current prompt asks for a text.
    /// "" is an Enter. None at the end.
    pub fn next(&mut self, text_prompt: bool) -> Option<String> {
        self.pos = self.skip_comments_at(self.pos);
        if self.pos >= self.text.len() {
            return None;
        }
        let ends = |c: char| c == '\n' || (!text_prompt && (c == ' ' || c == '\t'));
        let mut out = String::new();
        if self.text[self.pos] == '"' {
            // A quoted name: up to the closing quote, then up to the separator.
            self.pos += 1;
            while self.pos < self.text.len() && self.text[self.pos] != '"' && self.text[self.pos] != '\n' {
                out.push(self.text[self.pos]);
                self.pos += 1;
            }
            if self.text.get(self.pos) == Some(&'"') {
                self.pos += 1;
            }
        }
        while self.pos < self.text.len() && !ends(self.text[self.pos]) {
            out.push(self.text[self.pos]);
            self.pos += 1;
        }
        // The separator confirms what precedes it.
        self.pos += 1;
        Some(out)
    }
}

// ------------------------------------------------------------------ names and values

/// True if `name` matches the pattern (`*` any text, `?` one character; case ignored).
pub fn wild_match(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.to_uppercase().chars().collect();
    let n: Vec<char> = name.to_uppercase().chars().collect();
    let (mut i, mut j, mut star, mut mark) = (0, 0, None, 0);
    while j < n.len() {
        if i < p.len() && (p[i] == '?' || p[i] == n[j]) {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == '*' {
            star = Some(i);
            mark = j;
            i += 1;
        } else if let Some(s) = star {
            i = s + 1;
            mark += 1;
            j = mark;
        } else {
            return false;
        }
    }
    p[i..].iter().all(|c| *c == '*')
}

/// The layers named by a list such as `WALLS,DOOR*` (wildcards allowed).
fn layers_named(doc: &draftwork_core::Document, list: &str) -> Vec<String> {
    let pats: Vec<&str> = list.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
    doc.layers.iter().filter(|l| pats.iter().any(|p| wild_match(p, &l.name))).map(|l| l.name.clone()).collect()
}

/// A colour typed as an index (1-255), a name (red, yellow...) or R,G,B.
pub fn parse_color(t: &str) -> Option<Color> {
    let t = t.trim();
    let names = ["RED", "YELLOW", "GREEN", "CYAN", "BLUE", "MAGENTA", "WHITE"];
    if let Some(k) = names.iter().position(|n| n.eq_ignore_ascii_case(t) || draftwork_i18n::tr(&format!("{}{}", &n[..1], n[1..].to_lowercase())).eq_ignore_ascii_case(t)) {
        return Some(Color::Aci(k as u8 + 1));
    }
    let parts: Vec<&str> = t.split(',').map(str::trim).collect();
    match parts.as_slice() {
        [i] => i.parse::<u8>().ok().filter(|i| *i >= 1).map(Color::Aci),
        [r, g, b] => Some(Color::True(Rgb(r.parse().ok()?, g.parse().ok()?, b.parse().ok()?))),
        _ => None,
    }
}

/// A lineweight typed in millimetres (0.25), or "Default".
fn parse_lineweight(t: &str) -> Option<LineWeight> {
    let t = t.trim().trim_end_matches("mm").trim();
    if t.eq_ignore_ascii_case("default") || t.eq_ignore_ascii_case(draftwork_i18n::tr("Default")) {
        return Some(LineWeight::Default);
    }
    let v = (t.replace(',', ".").parse::<f64>().ok()? * 100.0).round() as i16;
    LineWeight::STANDARD.contains(&v).then_some(LineWeight::Value(v))
}

// ------------------------------------------------------------------ -LAYER

/// -LAYER: the layers from the command line, as scripts use them.
#[derive(Default)]
pub struct LayerLineCmd {
    /// Option chosen (its keyword).
    option: String,
    /// Value given before the list of layers (colour, linetype, lineweight, plot), or the
    /// old name of RENAME.
    value: Option<String>,
}

const LAYER_OPTIONS: [(&str, &str); 15] = [
    ("?", "?"),
    ("Make", "M"),
    ("Set", "S"),
    ("New", "N"),
    ("Rename", "R"),
    ("On", "ON"),
    ("Off", "OFF"),
    ("Color", "C"),
    ("Linetype", "L"),
    ("Lineweight", "LW"),
    ("Plot", "P"),
    ("Freeze", "F"),
    ("Thaw", "T"),
    ("Lock", "LO"),
    ("Unlock", "U"),
];

impl LayerLineCmd {
    fn main(&mut self, ctx: &Ctx) -> Step {
        self.option.clear();
        self.value = None;
        let _ = ctx;
        Step::Prompt(Prompt::new("Enter an option", InputMode::Keyword).keywords(&LAYER_OPTIONS))
    }

    /// Prompt for the list of layers the option is applied to.
    fn list_prompt(&self, ctx: &Ctx) -> Step {
        let msg = match self.option.as_str() {
            "ON" => "Enter name list of layer(s) to turn On",
            "OFF" => "Enter name list of layer(s) to turn Off",
            "F" => "Enter name list of layer(s) to freeze",
            "T" => "Enter name list of layer(s) to thaw",
            "LO" => "Enter name list of layer(s) to lock",
            "U" => "Enter name list of layer(s) to unlock",
            "C" => "Enter name list of layer(s) for the color",
            "L" => "Enter name list of layer(s) for the linetype",
            "LW" => "Enter name list of layer(s) for the lineweight",
            _ => "Enter name list of layer(s) for this plot preference",
        };
        let p = Prompt::name(msg);
        // The current layer by default, except where it cannot be.
        Step::Prompt(if self.option == "F" { p } else { p.with_default(ctx.doc.header.current_layer.clone()) })
    }

    /// The option on the layers of the list.
    fn apply(&self, ctx: &mut Ctx, list: &str) {
        let names = layers_named(ctx.doc, list);
        if names.is_empty() {
            ctx.print(tf!("No matching layer for \"{}\".", list));
            return;
        }
        let v = self.value.clone().unwrap_or_default();
        for name in names {
            let Some(mut l) = ctx.doc.layers.get(&name).cloned() else { continue };
            let current = ctx.doc.header.current_layer.eq_ignore_ascii_case(&name);
            match self.option.as_str() {
                "ON" => l.on = true,
                "OFF" => l.on = false,
                "F" if current => {
                    ctx.print(tf!("Cannot freeze layer \"{}\": it is the current layer.", name));
                    continue;
                }
                "F" => l.frozen = true,
                "T" => l.frozen = false,
                "LO" => l.locked = true,
                "U" => l.locked = false,
                "C" => l.color = parse_color(&v).unwrap_or(l.color),
                "L" => l.linetype = v.clone(),
                "LW" => l.lineweight = parse_lineweight(&v).unwrap_or(l.lineweight),
                _ => l.plot = v == "P",
            }
            ctx.doc.set_layer(l);
        }
        ctx.requests.push(Request::Regen);
    }

    fn new_layers(ctx: &mut Ctx, list: &str) -> Option<String> {
        let mut last = None;
        for n in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            if !crate::everyday2::valid_name(n) {
                ctx.print(tf!("Invalid layer name \"{}\".", n));
                continue;
            }
            if !ctx.doc.layers.contains(n) {
                ctx.doc.set_layer(Layer::new(n));
            }
            last = Some(ctx.doc.layers.get(n).map(|l| l.name.clone()).unwrap_or_else(|| n.to_string()));
        }
        last
    }
}

impl Command for LayerLineCmd {
    fn start(&mut self, ctx: &mut Ctx) -> Step {
        ctx.print(tf!("Current layer: \"{}\"", ctx.doc.header.current_layer));
        self.main(ctx)
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match (self.option.as_str(), input) {
            ("", Input::Enter) => Step::Done,
            ("", Input::Keyword(k)) => {
                self.option = k.clone();
                let cur = ctx.doc.header.current_layer.clone();
                match k.as_str() {
                    "?" => {
                        let layers: Vec<Layer> = ctx.doc.layers.iter().cloned().collect();
                        for l in layers {
                            let state = format!(
                                "{} {} {}",
                                draftwork_i18n::tr(if l.on { "On" } else { "Off" }),
                                draftwork_i18n::tr(if l.frozen { "Frozen" } else { "Thawed" }),
                                draftwork_i18n::tr(if l.locked { "Locked" } else { "Unlocked" })
                            );
                            ctx.print(format!("{:<24} {:<28} {:<10} {}", l.name, state, l.color.display_name(), l.linetype));
                        }
                        self.main(ctx)
                    }
                    "M" => Step::Prompt(Prompt::name("Enter name for new layer (becomes the current layer)").with_default(cur)),
                    "S" => Step::Prompt(Prompt::name("Enter layer name to make current").with_default(cur)),
                    "N" => Step::Prompt(Prompt::name("Enter name list for new layer(s)")),
                    "R" => Step::Prompt(Prompt::name("Enter old layer name")),
                    "C" => Step::Prompt(Prompt::name("New color (index 1-255, name or R,G,B)")),
                    "L" => Step::Prompt(Prompt::name("Enter a loaded linetype name").with_default("Continuous")),
                    "LW" => Step::Prompt(Prompt::name("Enter lineweight (0.0mm - 2.11mm)")),
                    "P" => Step::Prompt(Prompt::new("Enter a plotting preference", InputMode::Keyword).keywords(&[("Plot", "P"), ("No plot", "N")]).with_default("Plot")),
                    _ => self.list_prompt(ctx),
                }
            }
            (_, Input::Enter) if self.value.is_none() && matches!(self.option.as_str(), "N" | "R" | "C" | "LW") => self.main(ctx),
            ("M" | "S", input) => {
                let name = match input {
                    Input::Text(t) => t.trim().to_string(),
                    _ => ctx.doc.header.current_layer.clone(),
                };
                if self.option == "M" {
                    if let Some(n) = Self::new_layers(ctx, &name) {
                        ctx.doc.header.current_layer = n;
                    }
                } else {
                    match ctx.doc.layers.get(&name).cloned() {
                        Some(l) if l.frozen => ctx.print(tf!("Cannot set frozen layer \"{}\" current.", l.name)),
                        Some(l) => ctx.doc.header.current_layer = l.name,
                        None => ctx.print(tf!("Cannot find layer \"{}\".", name)),
                    }
                }
                self.main(ctx)
            }
            ("N", Input::Text(t)) => {
                Self::new_layers(ctx, &t);
                self.main(ctx)
            }
            ("R", Input::Enter) => self.main(ctx),
            ("R", Input::Text(t)) if self.value.is_none() => match ctx.doc.layers.get(t.trim()) {
                Some(l) if l.name == "0" => {
                    ctx.print("Layer 0 cannot be renamed.");
                    self.main(ctx)
                }
                Some(l) => {
                    self.value = Some(l.name.clone());
                    Step::Prompt(Prompt::name("Enter new layer name"))
                }
                None => {
                    ctx.print(tf!("Cannot find layer \"{}\".", t.trim()));
                    self.main(ctx)
                }
            },
            ("R", Input::Text(t)) => {
                let (old, new) = (self.value.clone().unwrap_or_default(), t.trim().to_string());
                if !crate::everyday2::valid_name(&new) || !crate::everyday2::rename(ctx.doc, "L", &old, &new) {
                    ctx.print(tf!("Invalid or already existing layer name \"{}\".", new));
                }
                self.main(ctx)
            }
            ("C", Input::Text(t)) if self.value.is_none() => match parse_color(&t) {
                Some(_) => {
                    self.value = Some(t);
                    self.list_prompt(ctx)
                }
                None => {
                    ctx.print("Invalid color.");
                    Step::Prompt(Prompt::name("New color (index 1-255, name or R,G,B)"))
                }
            },
            ("L", input) if self.value.is_none() => {
                let t = match input {
                    Input::Text(t) => t.trim().to_string(),
                    _ => "Continuous".to_string(),
                };
                match ctx.doc.linetypes.get(&t) {
                    Some(lt) => {
                        self.value = Some(lt.name.clone());
                        self.list_prompt(ctx)
                    }
                    None => {
                        ctx.print(tf!("Linetype \"{}\" is not loaded.", t));
                        self.main(ctx)
                    }
                }
            }
            ("LW", Input::Text(t)) if self.value.is_none() => match parse_lineweight(&t) {
                Some(_) => {
                    self.value = Some(t);
                    self.list_prompt(ctx)
                }
                None => {
                    ctx.print("Invalid lineweight.");
                    Step::Prompt(Prompt::name("Enter lineweight (0.0mm - 2.11mm)"))
                }
            },
            ("P", input) if self.value.is_none() => {
                self.value = Some(if input == Input::Keyword("N".into()) { "N".into() } else { "P".into() });
                self.list_prompt(ctx)
            }
            (_, input) => {
                let list = match input {
                    Input::Text(t) => t,
                    _ if self.option == "F" => return self.main(ctx),
                    _ => ctx.doc.header.current_layer.clone(),
                };
                self.apply(ctx, &list);
                self.main(ctx)
            }
        }
    }
}

// ------------------------------------------------------------------ SCRIPT, DELAY

/// -SCRIPT: runs the script whose file name is typed (SCRIPT asks for it in a window).
#[derive(Default)]
pub struct ScriptLineCmd;

impl Command for ScriptLineCmd {
    fn start(&mut self, _ctx: &mut Ctx) -> Step {
        Step::Prompt(Prompt::name("Enter script file name"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        if let Input::Text(t) = input {
            let path = t.trim().trim_matches('"').to_string();
            if !path.is_empty() {
                ctx.requests.push(Request::RunScript(Some(path)));
            }
        }
        Step::Done
    }
}

/// DELAY: a pause in a script, in milliseconds.
#[derive(Default)]
pub struct DelayCmd;

impl Command for DelayCmd {
    fn start(&mut self, _ctx: &mut Ctx) -> Step {
        Step::Prompt(Prompt::value("Enter delay time (in milliseconds)"))
    }

    fn input(&mut self, ctx: &mut Ctx, input: Input) -> Step {
        match input {
            Input::Value(v) if v >= 0.0 => {
                ctx.requests.push(Request::Delay(v.min(32767.0) as u64));
                Step::Done
            }
            Input::Enter => Step::Done,
            _ => Step::Prompt(Prompt::value("Enter delay time (in milliseconds)")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Engine;
    use draftwork_core::Document;
    use draftwork_geom::Point2;

    /// Runs a script as the application does.
    fn run(doc: &mut Document, text: &str) -> Engine {
        let mut e = Engine::new(crate::default_registry());
        let mut sel = vec![];
        let mut s = Script::new("test.scr", text);
        while let Some(t) = s.next(e.prompt().is_some_and(|p| p.spaces_in_text())) {
            e.text(&t, Point2::new(0.0, 0.0), doc, &mut sel, 0.1);
        }
        e
    }

    #[test]
    fn spaces_and_line_ends_confirm_inputs() {
        let mut s = Script::new("a", "; a comment\r\nLINE 0,0 10,0  \n\nCIRCLE 5,5 2\n");
        let mut got = vec![];
        while let Some(t) = s.next(false) {
            got.push(t);
        }
        assert_eq!(got, ["LINE", "0,0", "10,0", "", "", "", "CIRCLE", "5,5", "2"]);
        assert!(s.is_done());
        // At a prompt for text, spaces are part of it; quotes keep them in names.
        let mut s = Script::new("a", "TEXT hello world\n\"my file.scr\" x");
        assert_eq!(s.next(false).unwrap(), "TEXT");
        assert_eq!(s.next(true).unwrap(), "hello world");
        assert_eq!(s.next(false).unwrap(), "my file.scr");
    }

    #[test]
    fn wildcards() {
        assert!(wild_match("DOOR*", "door-1"));
        assert!(wild_match("*", "x"));
        assert!(wild_match("W?LL", "WALL"));
        assert!(!wild_match("W?LL", "WALLS"));
        assert!(wild_match("*A*S", "WALLS"));
    }

    #[test]
    fn a_script_draws_and_sets_the_layers() {
        let mut d = Document::new();
        let script = "-LAYER M WALLS C 1 WALLS LW 0.5 WALLS N DOOR,WINDOW F DOOR\n\n\
                      LINE 0,0 100,0 100,50\n\n\
                      -LAYER S 0 LO W* OFF DOOR\n\n\
                      CIRCLE 50,25 10\n";
        let e = run(&mut d, script);
        assert!(!e.is_active());
        let w = d.layers.get("WALLS").unwrap();
        assert_eq!((w.color, w.lineweight, w.locked), (Color::Aci(1), LineWeight::Value(50), true));
        assert!(d.layers.get("WINDOW").unwrap().locked);
        let door = d.layers.get("DOOR").unwrap();
        assert!(door.frozen && !door.on);
        // Two lines on WALLS, the circle on 0.
        let on: Vec<&str> = d.entities().map(|e| e.layer.as_str()).collect();
        assert_eq!(on, ["WALLS", "WALLS", "0"]);
        assert_eq!(d.header.current_layer, "0");
    }

    #[test]
    fn layer_rename_and_errors() {
        let mut d = Document::new();
        run(&mut d, "-LAYER N A R A B S B F B C 999 7 B\n");
        assert!(d.layers.get("A").is_none());
        let b = d.layers.get("B").unwrap();
        // The current layer is not frozen; the bad colour was asked again.
        assert_eq!(d.header.current_layer, "B");
        assert!(!b.frozen);
        assert_eq!(b.color, Color::Aci(7));
    }

    #[test]
    fn ucs_command_and_points_typed_in_it() {
        let mut d = Document::new();
        // Origin 100,50 and X axis towards 100,60: X is the world Y.
        run(&mut d, "UCS 100,50 100,60\nLINE 0,0 10,0\n\n");
        let u = d.header.ucs;
        assert!(u.origin.distance(Point2::new(100.0, 50.0)) < 1e-9 && (u.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        let l = d.entities().find_map(|e| match &e.kind {
            draftwork_core::EntityKind::Line(l) => Some(*l),
            _ => None,
        });
        let l = l.unwrap();
        assert!(l.start.distance(Point2::new(100.0, 50.0)) < 1e-9 && l.end.distance(Point2::new(100.0, 60.0)) < 1e-9);
        // Z turns it, Previous goes back, World resets.
        run(&mut d, "UCS Z 90\n");
        assert!((d.header.ucs.angle - std::f64::consts::PI).abs() < 1e-9);
        let mut e = Engine::new(crate::default_registry());
        let mut sel = vec![];
        e.vars.ucs_previous = vec![u];
        e.text("UCS", Point2::new(0.0, 0.0), &mut d, &mut sel, 0.1);
        e.text("P", Point2::new(0.0, 0.0), &mut d, &mut sel, 0.1);
        assert_eq!(d.header.ucs, u);
        run(&mut d, "UCS W\n");
        assert!(d.header.ucs.is_world());
    }
}
