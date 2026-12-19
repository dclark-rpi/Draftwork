// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! # draftwork-i18n
//!
//! User interface localization. Source strings are written in English in the code;
//! translations live in `locales/<lang>.tsv` (tab separated) and are embedded at
//! compile time. Three kinds of entries are supported:
//!
//! ```text
//! str	<English text>	<translation>
//! cmd	<GLOBAL NAME>	<LOCAL NAME>	<comma separated local aliases>
//! kw	<English keyword label>	<translated label>	<translated shortcut>
//! word	<English input word>	<translated word>
//! ```
//!
//! Placeholders in formatted strings are written as `{}` and filled in order.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

/// Supported user interface languages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    It,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::En, Lang::It];

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::It => "it",
        }
    }

    /// Native name of the language.
    pub fn name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::It => "Italiano",
        }
    }

    pub fn from_code(s: &str) -> Option<Lang> {
        match s.trim().to_lowercase().get(..2)? {
            "en" => Some(Lang::En),
            "it" => Some(Lang::It),
            _ => None,
        }
    }

    /// Language of the operating system (English when unknown).
    pub fn system() -> Lang {
        sys_locale::get_locale().and_then(|l| Lang::from_code(&l)).unwrap_or(Lang::En)
    }
}

static LANG: AtomicU8 = AtomicU8::new(0);

pub fn set_lang(l: Lang) {
    LANG.store(l as u8, Ordering::Relaxed);
}

pub fn lang() -> Lang {
    match LANG.load(Ordering::Relaxed) {
        1 => Lang::It,
        _ => Lang::En,
    }
}

/// Parsed translation tables of one language.
#[derive(Default)]
struct Table {
    strings: HashMap<&'static str, &'static str>,
    commands: Vec<(&'static str, &'static str, Vec<&'static str>)>,
    keywords: HashMap<&'static str, (&'static str, &'static str)>,
    words: Vec<(&'static str, &'static str)>,
}

/// Decodes `\n` (line break) in a table field.
fn unescape(s: &'static str) -> &'static str {
    if s.contains("\\n") { Box::leak(s.replace("\\n", "\n").into_boxed_str()) } else { s }
}

fn parse(src: &'static str) -> Table {
    let mut t = Table::default();
    for line in src.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let f: Vec<&'static str> = line.split('\t').map(unescape).collect();
        match f.as_slice() {
            ["str", en, tr, ..] => {
                t.strings.insert(en, tr);
            }
            ["cmd", name, local, rest @ ..] => {
                let aliases = rest.first().map(|a| a.split(',').map(str::trim).filter(|s| !s.is_empty()).collect()).unwrap_or_default();
                t.commands.push((name, local, aliases));
            }
            ["kw", en, label, key, ..] => {
                t.keywords.insert(en, (label, key));
            }
            ["word", en, local, ..] => t.words.push((en, local)),
            _ => {}
        }
    }
    t
}

fn italian() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| parse(include_str!("../locales/it.tsv")))
}

fn table() -> Option<&'static Table> {
    match lang() {
        Lang::En => None,
        Lang::It => Some(italian()),
    }
}

/// Translates an English string (returned unchanged when no translation exists).
pub fn tr<'a>(en: &'a str) -> &'a str {
    match table().and_then(|t| t.strings.get(en)) {
        Some(s) => s,
        None => en,
    }
}

/// Translates a template and fills its `{}` placeholders in order.
pub fn trf(en: &str, args: &[&dyn Display]) -> String {
    let template = tr(en);
    let mut out = String::with_capacity(template.len() + 16);
    let mut it = args.iter();
    let mut rest = template;
    while let Some(pos) = rest.find("{}") {
        out.push_str(&rest[..pos]);
        match it.next() {
            Some(a) => out.push_str(&a.to_string()),
            None => out.push_str("{}"),
        }
        rest = &rest[pos + 2..];
    }
    out.push_str(rest);
    out
}

/// Localized keyword: (label, shortcut) for the current language.
pub fn keyword(en_label: &str) -> Option<(&'static str, &'static str)> {
    table().and_then(|t| t.keywords.get(en_label).copied())
}

/// Translated keyword in any supported language (used to accept both languages).
pub fn keyword_any(en_label: &str) -> Option<(&'static str, &'static str)> {
    italian().keywords.get(en_label).copied()
}

/// Local command names and aliases of every language (always accepted when typed).
pub fn command_names() -> Vec<(&'static str, &'static str, Vec<&'static str>)> {
    italian().commands.clone()
}

/// Localized name of a command for display (the global name in English).
pub fn command_display(name: &'static str) -> &'static str {
    match table() {
        Some(t) => t.commands.iter().find(|c| c.0 == name).map(|c| c.1).unwrap_or(name),
        None => name,
    }
}

/// True if `typed` is the English word `en` or one of its translations
/// (e.g. `ALL` / `TUTTO`), case insensitive.
pub fn is_word(en: &str, typed: &str) -> bool {
    let t = typed.trim().trim_start_matches('_');
    t.eq_ignore_ascii_case(en) || italian().words.iter().any(|(e, l)| e.eq_ignore_ascii_case(en) && l.eq_ignore_ascii_case(t))
}

/// Global name of a translated command name (e.g. the Italian name of LINE -> `LINE`); the input otherwise.
pub fn global_command(typed: &str) -> String {
    let u = typed.trim().to_uppercase();
    italian().commands.iter().find(|c| c.1 == u).map(|c| c.0.to_string()).unwrap_or(u)
}

/// Decimal separator used in measurements shown to the user.
pub fn decimal_separator() -> char {
    match lang() {
        Lang::It => ',',
        Lang::En => '.',
    }
}

/// `t!("text")`: translated string.
#[macro_export]
macro_rules! t {
    ($s:expr) => {
        $crate::tr($s)
    };
}

/// `tf!("text {} and {}", a, b)`: translated template with positional arguments.
#[macro_export]
macro_rules! tf {
    ($s:expr $(, $a:expr)* $(,)?) => {
        $crate::trf($s, &[$(&$a as &dyn std::fmt::Display),*])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_and_fallback() {
        set_lang(Lang::En);
        assert_eq!(trf("{} of {}", &[&1, &2]), "1 of 2");
        assert_eq!(tr("__missing__"), "__missing__");
        set_lang(Lang::It);
        assert_eq!(tr("__missing__"), "__missing__");
        set_lang(Lang::En);
    }

    /// Every `t!("...")` / `tf!("...")` literal of the other crates has an Italian row
    /// (words that are the same in both languages are listed here).
    #[test]
    fn every_marked_string_is_translated() {
        const SAME: [&str; 7] = ["Alias", "Input", "Layer", "No", "Pan", "Draftwork", "Pattern:"];
        let table = italian();
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut missing = vec![];
        let mut stack = vec![crates.to_path_buf()];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    if !p.ends_with("draftwork-i18n") && !p.ends_with("target") {
                        stack.push(p);
                    }
                    continue;
                }
                if p.extension().is_none_or(|x| x != "rs") {
                    continue;
                }
                let src = std::fs::read_to_string(&p).unwrap();
                let src = src.split("#[cfg(test)]").next().unwrap_or_default();
                for marker in ["t!(\"", "tf!(\""] {
                    for (i, _) in src.match_indices(marker) {
                        if i > 0 && src.as_bytes()[i - 1].is_ascii_alphanumeric() {
                            continue;
                        }
                        let rest = &src[i + marker.len()..];
                        let mut lit = String::new();
                        let mut chars = rest.chars();
                        while let Some(c) = chars.next() {
                            match c {
                                '"' => break,
                                '\\' => match chars.next() {
                                    Some('n') => lit.push('\n'),
                                    Some(o) => lit.push(o),
                                    None => break,
                                },
                                c => lit.push(c),
                            }
                        }
                        if lit.chars().any(|c| c.is_ascii_lowercase()) && !SAME.contains(&lit.as_str()) && !table.strings.contains_key(lit.as_str()) {
                            missing.push(format!("{}: {lit:?}", p.file_name().unwrap().to_string_lossy()));
                        }
                    }
                }
            }
        }
        assert!(missing.is_empty(), "strings without Italian translation:\n{}", missing.join("\n"));
    }

    #[test]
    fn no_duplicate_strings() {
        let src = include_str!("../locales/it.tsv");
        let mut seen = std::collections::HashSet::new();
        for l in src.lines().filter(|l| l.starts_with("str\t")) {
            let key = l.split('\t').nth(1).unwrap();
            assert!(seen.insert(key), "duplicate translation of {key:?}");
        }
    }

    #[test]
    fn table_is_well_formed() {
        let t = italian();
        assert!(!t.strings.is_empty());
        assert!(t.commands.iter().any(|c| c.0 == "LINE" && c.1 != "LINE"));
    }
}
