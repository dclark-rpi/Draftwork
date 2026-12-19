// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Customizable keyboard shortcuts and command aliases (persisted in `%APPDATA%\Draftwork`).
//!
//! A binding maps a key combination to an action: either a command name (e.g. `QSAVE`)
//! or an internal action prefixed with `@` (e.g. `@toggle_osnap`).

use egui::{Key, Modifiers};
use std::path::PathBuf;

/// A key combination such as `Ctrl+Shift+S`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Combo {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: Key,
}

impl Combo {
    pub const fn new(ctrl: bool, shift: bool, key: Key) -> Self {
        Self { ctrl, shift, alt: false, key }
    }

    pub fn label(&self) -> String {
        let mut s = String::new();
        if self.ctrl {
            s.push_str("Ctrl+");
        }
        if self.alt {
            s.push_str("Alt+");
        }
        if self.shift {
            s.push_str(t!("Shift"));
            s.push('+');
        }
        s.push_str(self.key.name());
        s
    }

    pub fn parse(text: &str) -> Option<Self> {
        let mut c = Combo { ctrl: false, shift: false, alt: false, key: Key::A };
        let mut key = None;
        for part in text.split('+').map(str::trim).filter(|p| !p.is_empty()) {
            match part.to_lowercase().as_str() {
                "ctrl" | "control" | "cmd" => c.ctrl = true,
                s if draftwork_i18n::is_word("SHIFT", s) => c.shift = true,
                "alt" => c.alt = true,
                _ => key = Key::from_name(part),
            }
        }
        c.key = key?;
        Some(c)
    }

    pub fn matches(&self, key: Key, m: &Modifiers) -> bool {
        self.key == key && self.ctrl == m.command && self.shift == m.shift && self.alt == m.alt
    }
}

/// Internal actions that can be bound to keys (label shown in the Options window).
pub const ACTIONS: &[(&str, &str)] = &[
    ("@help", "Command list"),
    ("@textwindow", "Text window"),
    ("@toggle_osnap", "Object Snap on/off"),
    ("@toggle_grid", "Grid on/off"),
    ("@toggle_ortho", "Ortho on/off"),
    ("@toggle_snap", "Grid snap on/off"),
    ("@toggle_polar", "Polar on/off"),
    ("@toggle_dyn", "Dynamic input on/off"),
    ("@toggle_otrack", "Object snap tracking on/off"),
    ("@toggle_lwt", "Lineweights on/off"),
    ("@toggle_cmdline", "Command line on/off"),
    ("@toggle_ribbon", "Ribbon on/off"),
    ("@properties", "Properties palette on/off"),
    ("@cleanscreen", "Clean screen"),
    ("@selectall", "Select All"),
    ("@zoom_extents", "Zoom Extents"),
    ("@options", "Options"),
];

/// Human readable description of an action string.
pub fn action_label(action: &str) -> String {
    ACTIONS
        .iter()
        .find(|(a, _)| *a == action)
        .map(|(_, l)| t!(l).to_string())
        .unwrap_or_else(|| tf!("Command {}", action))
}

#[derive(Clone, Debug)]
pub struct KeyMap {
    pub bindings: Vec<(Combo, String)>,
    /// User aliases (alias → command name), on top of the built-in ones.
    pub aliases: Vec<(String, String)>,
}

impl Default for KeyMap {
    fn default() -> Self {
        let b = |ctrl, shift, key, a: &str| (Combo::new(ctrl, shift, key), a.to_string());
        Self {
            bindings: vec![
                b(true, false, Key::N, "NEW"),
                b(true, false, Key::O, "OPEN"),
                b(true, false, Key::S, "QSAVE"),
                b(true, true, Key::S, "SAVEAS"),
                b(true, false, Key::Z, "U"),
                b(true, false, Key::Y, "REDO"),
                b(true, false, Key::A, "@selectall"),
                b(true, false, Key::Num1, "@properties"),
                b(true, false, Key::Num0, "@cleanscreen"),
                b(true, false, Key::Num9, "@toggle_cmdline"),
                b(false, false, Key::F1, "@help"),
                b(false, false, Key::F2, "@textwindow"),
                b(false, false, Key::F3, "@toggle_osnap"),
                b(false, false, Key::F7, "@toggle_grid"),
                b(false, false, Key::F8, "@toggle_ortho"),
                b(false, false, Key::F9, "@toggle_snap"),
                b(false, false, Key::F10, "@toggle_polar"),
                b(false, false, Key::F11, "@toggle_otrack"),
                b(false, false, Key::F12, "@toggle_dyn"),
                b(false, false, Key::Delete, "ERASE"),
                b(true, false, Key::P, "PLOT"),
            ],
            aliases: vec![],
        }
    }
}

fn dir() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(PathBuf::from))?;
    Some(base.join("Draftwork"))
}

impl KeyMap {
    /// Loads `keys.ini` and `aliases.pgp`; missing files fall back to defaults.
    pub fn load() -> Self {
        let mut km = Self::default();
        let Some(d) = dir() else { return km };
        if let Ok(text) = std::fs::read_to_string(d.join("keys.ini")) {
            let parsed: Vec<(Combo, String)> = text
                .lines()
                .filter(|l| !l.trim_start().starts_with('#'))
                .filter_map(|l| l.split_once('='))
                .filter_map(|(k, v)| Some((Combo::parse(k)?, v.trim().to_string())))
                .filter(|(_, v)| !v.is_empty())
                .collect();
            if !parsed.is_empty() {
                km.bindings = parsed;
            }
        }
        if let Ok(text) = std::fs::read_to_string(d.join("aliases.pgp")) {
            // acad.pgp syntax: "ALIAS, *COMMAND"
            km.aliases = text
                .lines()
                .filter(|l| !l.trim_start().starts_with(';'))
                .filter_map(|l| l.split_once(','))
                .map(|(a, c)| (a.trim().to_uppercase(), c.trim().trim_start_matches('*').trim().to_uppercase()))
                .filter(|(a, c)| !a.is_empty() && !c.is_empty())
                .collect();
        }
        km
    }

    pub fn save(&self) {
        let Some(d) = dir() else { return };
        let _ = std::fs::create_dir_all(&d);
        let mut keys = String::from("# Draftwork shortcut keys: Combination = COMMAND or @action\n");
        for (c, a) in &self.bindings {
            keys.push_str(&format!("{} = {}\n", c.label().replace(t!("Shift"), "Shift"), a));
        }
        let mut pgp = String::from("; Draftwork command aliases (acad.pgp syntax)\n");
        for (a, c) in &self.aliases {
            pgp.push_str(&format!("{a}, *{c}\n"));
        }
        if let Err(e) = std::fs::write(d.join("keys.ini"), keys).and_then(|_| std::fs::write(d.join("aliases.pgp"), pgp)) {
            log::warn!("cannot save the shortcut keys: {e}");
        }
    }

    pub fn action_for(&self, key: Key, m: &Modifiers) -> Option<&str> {
        self.bindings.iter().find(|(c, _)| c.matches(key, m)).map(|(_, a)| a.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combo_roundtrip() {
        let c = Combo::parse("Ctrl+Shift+S").unwrap();
        assert!(c.ctrl && c.shift && c.key == Key::S);
        assert_eq!(Combo::parse(&c.label().replace(t!("Shift"), "Shift")), Some(c));
        assert_eq!(Combo::parse("F3").unwrap().key, Key::F3);
    }
}
