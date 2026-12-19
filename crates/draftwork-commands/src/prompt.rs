// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Prompts, keywords and command inputs.

use draftwork_core::EntityId;
use draftwork_geom::Point2;

/// Kind of input the command expects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputMode {
    /// A point (click or coordinates); a number means "direct distance entry".
    Point,
    /// A numeric value (distance, radius, factor) or a point to derive it from.
    Value,
    /// An angle in degrees or a point (angle from the base point).
    Angle,
    /// Multiple object selection ended with Enter.
    Selection,
    /// A single object picked with a click.
    Entity,
    /// Free text (spaces are part of the text).
    Text,
    /// Keywords only.
    Keyword,
}

/// Prompt option, e.g. `Close` with shortcut `C`.
///
/// `label` and `key` are the English (canonical) values: commands always receive the
/// English key. The translated label and shortcut come from the translation table and
/// are accepted as well, whatever the current language.
#[derive(Clone, Debug, PartialEq)]
pub struct Keyword {
    /// English label (e.g. "Close").
    pub label: String,
    /// English shortcut (e.g. "C"), delivered in `Input::Keyword`.
    pub key: String,
    /// Additional accepted shortcuts.
    pub alt: Vec<String>,
}

impl Keyword {
    pub fn new(label: &str, key: &str) -> Self {
        Self { label: label.into(), key: key.to_uppercase(), alt: vec![] }
    }

    /// Translated (label, shortcut), if a translation exists in any language.
    fn translated(&self) -> Option<(&'static str, &'static str)> {
        draftwork_i18n::keyword_any(&self.label)
    }

    /// Label shown to the user in the current language.
    pub fn display_label(&self) -> String {
        match draftwork_i18n::keyword(&self.label) {
            Some((l, _)) => l.to_string(),
            None => self.label.clone(),
        }
    }

    /// Shortcut of the current language.
    pub fn display_key(&self) -> String {
        match draftwork_i18n::keyword(&self.label) {
            Some((_, k)) => k.to_uppercase(),
            None => self.key.clone(),
        }
    }

    /// Match quality of the typed text: 4 = shortcut of the current language,
    /// 3 = any other shortcut, 2 = full label, 1 = label prefix (at least 3 letters).
    pub fn score(&self, text: &str) -> u8 {
        let english = text.trim().starts_with('_');
        let t = text.trim().trim_start_matches('_').to_uppercase();
        if t.is_empty() {
            return 0;
        }
        // "_X" is the English option whatever the language, as in AutoCAD scripts.
        if english {
            let label = self.label.to_uppercase();
            return if t == self.key || self.alt.contains(&t) {
                4
            } else if t == label {
                2
            } else if t.len() >= 3 && label.starts_with(&t) {
                1
            } else {
                0
            };
        }
        let tr = self.translated();
        let mut labels = vec![self.label.to_uppercase()];
        if let Some((l, _)) = tr {
            labels.push(l.to_uppercase());
        }
        if t == self.display_key() {
            4
        } else if t == self.key || tr.is_some_and(|(_, k)| k.eq_ignore_ascii_case(&t)) || self.alt.contains(&t) {
            3
        } else if labels.contains(&t) {
            2
        } else if t.len() >= 3 && labels.iter().any(|l| l.starts_with(&t)) {
            1
        } else {
            0
        }
    }

    /// True if the typed text selects this option.
    pub fn matches(&self, text: &str) -> bool {
        self.score(text) > 0
    }
}

/// Request shown in the command line.
#[derive(Clone, Debug, PartialEq)]
pub struct Prompt {
    pub message: String,
    pub mode: InputMode,
    pub keywords: Vec<Keyword>,
    /// Default value shown between `< >` and used with Enter.
    pub default: Option<String>,
    /// Base point: rubber band, ORTHO, relative coordinates, direct distance.
    pub base: Option<Point2>,
    /// If true, text that cannot be parsed is passed to the command as `Input::Text`.
    pub accepts_text: bool,
    /// A text prompt for a name: a space confirms it, as Enter does.
    pub word: bool,
}

impl Prompt {
    /// The message is translated into the current language.
    pub fn new(message: &str, mode: InputMode) -> Self {
        Self { message: draftwork_i18n::tr(message).into(), mode, keywords: vec![], default: None, base: None, accepts_text: false, word: false }
    }

    pub fn point(message: &str) -> Self {
        Self::new(message, InputMode::Point)
    }

    pub fn value(message: &str) -> Self {
        Self::new(message, InputMode::Value)
    }

    pub fn select(message: &str) -> Self {
        Self::new(message, InputMode::Selection)
    }

    pub fn entity(message: &str) -> Self {
        Self::new(message, InputMode::Entity)
    }

    pub fn text(message: &str) -> Self {
        Self::new(message, InputMode::Text)
    }

    /// A name (of a layer, a file...): text without spaces, confirmed by a space too.
    pub fn name(message: &str) -> Self {
        Self { word: true, ..Self::new(message, InputMode::Text) }
    }

    /// True if a space is part of what is typed (a text), not an Enter.
    pub fn spaces_in_text(&self) -> bool {
        self.mode == InputMode::Text && !self.word
    }

    pub fn with_base(mut self, p: Point2) -> Self {
        self.base = Some(p);
        self
    }

    pub fn with_default(mut self, d: impl ToString) -> Self {
        self.default = Some(draftwork_i18n::tr(&d.to_string()).to_string());
        self
    }

    /// Adds keywords as (label, shortcut) pairs.
    pub fn keywords(mut self, kws: &[(&str, &str)]) -> Self {
        self.keywords = kws.iter().map(|(l, k)| Keyword::new(l, k)).collect();
        self
    }

    pub fn mode(mut self, m: InputMode) -> Self {
        self.mode = m;
        self
    }

    /// Alternative shortcut for the keyword with shortcut `key`.
    pub fn alt(mut self, key: &str, alt: &str) -> Self {
        if let Some(k) = self.keywords.iter_mut().find(|k| k.key == key.to_uppercase()) {
            k.alt.push(alt.to_uppercase());
        }
        self
    }

    /// The command accepts free text when the input cannot be parsed.
    pub fn accept_text(mut self) -> Self {
        self.accepts_text = true;
        self
    }

    /// Full text as in AutoCAD: `Message [Opt1/Opt2] <def>:`.
    pub fn full_text(&self) -> String {
        let mut s = self.message.trim_end_matches(':').to_string();
        if !self.keywords.is_empty() {
            let k: Vec<String> = self.keywords.iter().map(Keyword::display_label).collect();
            s.push_str(&format!(" [{}]", k.join("/")));
        }
        if let Some(d) = &self.default {
            s.push_str(&format!(" <{d}>"));
        }
        s.push(':');
        s
    }

    pub fn find_keyword(&self, text: &str) -> Option<&Keyword> {
        self.keywords.iter().rev().filter(|k| k.score(text) > 0).max_by_key(|k| k.score(text))
    }
}

/// Input delivered to the command.
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    Point(Point2),
    Value(f64),
    /// Selected keyword (holds the English shortcut, e.g. "C").
    Keyword(String),
    Text(String),
    /// Enter without a value (accepts the default / ends).
    Enter,
    /// Selection completed: the ids are in `Ctx::selection`.
    SelectionDone,
    /// Object picked with a click, plus the pick point.
    Entity(EntityId, Point2),
}

/// Outcome of a command step.
#[derive(Clone, Debug)]
pub enum Step {
    Prompt(Prompt),
    Done,
}
