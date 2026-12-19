// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! In-place editor of TEXT and MTEXT (TEXTEDIT, double click): a box over the text.
//! Enter (Ctrl+Enter in an MTEXT) or a click elsewhere accepts, Esc cancels.

use crate::app::DraftworkApp;
use egui::{Context, Key, Modifiers, vec2};
use draftwork_core::{EntityId, EntityKind};

pub struct TextEdit {
    id: EntityId,
    value: String,
    multiline: bool,
    /// The box takes the keyboard when it appears.
    focused: bool,
    /// Document it belongs to: switching drawing closes it.
    uid: u64,
}

impl TextEdit {
    /// Opens the editor on a text that can be changed.
    pub fn open(app: &DraftworkApp, id: EntityId) -> Option<Self> {
        if app.doc.is_locked(id) {
            return None;
        }
        let (value, multiline) = match &app.doc.entity(id)?.kind {
            EntityKind::Text(t) => (t.value.clone(), false),
            EntityKind::MText(m) => (to_lines(&m.value), true),
            _ => return None,
        };
        Some(Self { id, value, multiline, focused: false, uid: app.doc.uid() })
    }
}

/// MTEXT paragraphs (`\\P`) as lines; the other formatting codes are left as they are.
fn to_lines(s: &str) -> String {
    let (mut out, mut it) = (String::new(), s.chars().peekable());
    while let Some(c) = it.next() {
        match (c, it.peek()) {
            ('\\', Some('P')) => {
                it.next();
                out.push('\n');
            }
            // An escaped backslash is not the start of a code.
            ('\\', Some(&n)) => {
                it.next();
                out.push('\\');
                out.push(n);
            }
            _ => out.push(c),
        }
    }
    out
}

fn from_lines(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\n', "\\P")
}

pub fn show(app: &mut DraftworkApp, ctx: &Context) {
    let Some(mut st) = app.text_edit.take() else { return };
    if app.doc.uid() != st.uid || app.doc.entity(st.id).is_none() || app.engine.is_active() {
        return;
    }
    let bb = app.doc.bbox_of(st.id);
    let at = app.view.w2s(draftwork_geom::Point2::new(bb.min.x, bb.max.y));
    let width = ((bb.width() * app.view.scale) as f32 + 24.0).clamp(160.0, 700.0);
    let (esc, enter) = ctx.input_mut(|i| {
        let ctrl_enter = i.consume_key(Modifiers::COMMAND, Key::Enter);
        (i.consume_key(Modifiers::NONE, Key::Escape), ctrl_enter || (!st.multiline && i.consume_key(Modifiers::NONE, Key::Enter)))
    });
    let mut done = enter;
    egui::Area::new(egui::Id::unique("text_edit")).fixed_pos(at - vec2(4.0, 4.0)).constrain(true).order(egui::Order::Foreground).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            let edit = if st.multiline { egui::TextEdit::multiline(&mut st.value).desired_rows(3) } else { egui::TextEdit::singleline(&mut st.value) };
            let r = ui.add(edit.desired_width(width).font(egui::TextStyle::Monospace));
            if !st.focused {
                r.request_focus();
                st.focused = true;
            } else if r.clicked_elsewhere() {
                done = true;
            }
        });
    });
    if esc {
        return;
    }
    if done {
        apply(app, &st);
    } else {
        app.text_edit = Some(st);
    }
}

fn apply(app: &mut DraftworkApp, st: &TextEdit) {
    let Some(mut e) = app.doc.entity(st.id).cloned() else { return };
    let old = e.clone();
    match &mut e.kind {
        EntityKind::Text(t) => t.value = st.value.clone(),
        EntityKind::MText(m) => m.value = from_lines(&st.value),
        _ => return,
    }
    // An emptied text is left as it was: ERASE removes it.
    if e != old && !st.value.trim().is_empty() {
        app.doc.begin("TEXTEDIT");
        app.doc.replace(st.id, e);
        app.doc.commit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mtext_paragraphs() {
        let m = "First\\Psecond \\\\Path {\\fArial;third}";
        assert_eq!(to_lines(m), "First\nsecond \\\\Path {\\fArial;third}");
        assert_eq!(from_lines(&to_lines(m)), m);
    }
}
