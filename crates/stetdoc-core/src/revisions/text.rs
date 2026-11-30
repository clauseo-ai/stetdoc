//! `replace_text`: the one primitive for text (design `revisions.md`, 2.2). An insertion is a range
//! `at..at`, and a deletion replaces with the empty string.
//!
//! The call builds one text map for the paragraph, diffs the old text of the range against the new,
//! checks every edit of the difference against the document before it changes anything, and then
//! applies the edits from the last to the first, so that what is still to come keeps its offsets: a cut
//! keeps the original node as the left part, and an insertion goes after what was just deleted.

use super::compiler::{Compiler, ParaView};
use super::diff;
use super::errors::{invalid, readonly, unsupported};
use super::insert_run::check_new_text;
use super::names::is_w;
use super::outcome::Effect;
use crate::api::error::StetError;
use crate::wordml::BlockKey;
use crate::wordml::{
    ItemKind, Located, Mode, NO_FIELD, TextMap, WrapperKind, control, enclosing_controls,
};
use std::ops::Range;

/// The offset in `Final` at which each item starts.
pub(super) fn final_starts(map: &TextMap) -> Vec<usize> {
    let mut out = Vec::with_capacity(map.items().len());
    let mut at = 0usize;
    for item in map.items() {
        out.push(at);
        if item.vis.in_mode(Mode::Final) {
            at += item.len as usize;
        }
    }
    out
}

/// The character of a note's own number (`w:footnoteRef`, `w:endnoteRef`) in the text model.
const NOTE_MARK: char = '\u{3}';

/// The new text of a range with every note number of the old text kept: a text edit never deletes a note's own
/// number, as Word keeps it (a note goes only when its reference in the body goes). A number the new text lacks is
/// put back where it was, before the new text when it opened the range and after it otherwise, so that the
/// difference keeps it and writes no deletion of it.
fn keep_note_marks(old: &str, with: &str) -> String {
    let marks = old.chars().filter(|c| *c == NOTE_MARK).count();
    let have = with.chars().filter(|c| *c == NOTE_MARK).count();
    if marks <= have {
        return with.to_string();
    }
    let leading = old.chars().take_while(|c| *c == NOTE_MARK).count();
    let lead = leading.min(marks - have);
    let trail = marks - have - lead;
    let mut out = String::with_capacity(with.len() + marks);
    out.extend(std::iter::repeat_n(NOTE_MARK, lead));
    out.push_str(with);
    out.extend(std::iter::repeat_n(NOTE_MARK, trail));
    out
}

/// One edit of the difference, in offsets of the paragraph's `Final` text.
pub(super) struct Piece {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) with: String,
    /// The instruction of a complex field whose result is `with`, for `insert_field`: the new text is then the field.
    pub(super) instr: Option<String>,
}

impl Compiler<'_, '_> {
    /// Replaces the characters `range` of the paragraph's `Final` text with `with`. See the design for
    /// what each kind of text becomes. A refused call has changed nothing.
    pub(crate) fn replace_text(
        &mut self,
        block: &BlockKey,
        range: Range<usize>,
        with: &str,
    ) -> Result<Effect, StetError> {
        self.begin();
        match self.replace_text_inner(block, range, with) {
            Ok(()) => Ok(self.end()),
            Err(e) => {
                self.fx = Effect::default();
                Err(e)
            }
        }
    }

    fn replace_text_inner(
        &mut self,
        block: &BlockKey,
        range: Range<usize>,
        with: &str,
    ) -> Result<(), StetError> {
        let (p, pieces) = self.plan_text(block, range.clone(), with, true)?;
        if pieces.is_empty() {
            return Ok(());
        }
        // From the last edit to the first, on the one map.
        let starts = final_starts(&p.map);
        for piece in pieces.iter().rev() {
            self.apply_piece(&p, &starts, piece, &range)?;
        }
        self.unwrap_emptied_links(&p)?;
        self.touch(block);
        Ok(())
    }

    /// Removes the hyperlinks and simple fields of the paragraph that held text before the call and hold none now. Untracked, a
    /// deletion of all of a link's text, or of a simple field's result, removes its runs, and the element would be left empty.
    /// Tracked, a simple field whose content the call deleted whole becomes a complex field, all deleted, as Word writes it
    /// (`unfold_deleted_simple_fields`), and a link holds the `w:del` until the deletion is accepted, which removes the link
    /// (`cleanup::prune_from`).
    pub(super) fn unwrap_emptied_links(&mut self, p: &ParaView) -> Result<(), StetError> {
        let mut links: Vec<crate::wordml::NodeId> = Vec::new();
        for item in p.map.items().iter().filter(|i| i.len > 0) {
            for ctx in p.map.context(item.ctx) {
                let emptiable =
                    matches!(ctx.kind, WrapperKind::Hyperlink | WrapperKind::FieldSimple);
                if emptiable && !links.contains(&ctx.node) {
                    links.push(ctx.node);
                }
            }
        }
        if links.is_empty() {
            return Ok(());
        }
        if self.tracked() {
            self.unfold_deleted_simple_fields(p, &links)?;
        }
        let tree = self.tx.part_mut(&p.part)?;
        super::cleanup::unwrap_emptied_links(tree, &links)
    }

    /// Every check that can refuse the call, run before anything changes, and the difference as a list of
    /// pieces in offsets of the paragraph's `Final` text. With `keep_marks` a note's own number is never deleted, as a text
    /// edit of a note keeps it; without, it goes with the text, as when the whole note is deleted with its reference (`RP050`).
    pub(super) fn plan_text(
        &mut self,
        block: &BlockKey,
        range: Range<usize>,
        with: &str,
        keep_marks: bool,
    ) -> Result<(ParaView, Vec<Piece>), StetError> {
        let p = self.paragraph(block)?;
        // before the range, which a paragraph that is gone in `Final` has none of
        self.check_not_wrapped_away(&p)?;
        let final_len = p.map.len(Mode::Final);
        if range.start > range.end || range.end > final_len {
            return Err(invalid(format!(
                "the range {}..{} is outside the paragraph, which has {final_len} characters",
                range.start, range.end
            )));
        }
        self.check_editable(&p)?;
        check_carriable(with)?;
        let old: String = p
            .map
            .text(Mode::Final)
            .chars()
            .skip(range.start)
            .take(range.len())
            .collect();
        let with = if keep_marks {
            keep_note_marks(&old, with)
        } else {
            with.to_string()
        };
        let start = range.start;
        let keep = |r: Range<usize>| self.stays_out(&p, start + r.start..start + r.end);
        let pieces: Vec<Piece> = diff::edits_keeping(&old, &with, &keep)
            .into_iter()
            .map(|e| Piece {
                start: range.start + e.range.start,
                end: range.start + e.range.end,
                with: e.with,
                instr: None,
            })
            .collect();
        for piece in &pieces {
            check_new_text(&piece.with)?;
            self.preflight(&p, piece)?;
        }
        Ok((p, pieces))
    }

    /// Refuses an edit of a paragraph that is deleted or sits in a locked or placeholder block-level
    /// control.
    pub(super) fn check_editable(&self, p: &ParaView) -> Result<(), StetError> {
        use crate::wordml::{MARK_DELETED, MARK_MOVED_FROM};
        let marked = p.flags & (MARK_DELETED | MARK_MOVED_FROM) != 0;
        if (marked || p.in_deleted_row_or_cell) && p.map.len(Mode::Final) == 0 {
            return Err(readonly(
                "this paragraph is deleted by a tracked change, so it cannot be edited. Reject that change first, or edit another paragraph.",
            ));
        }
        let tree = self.tree_ro(&p.part)?;
        for sdt in enclosing_controls(tree.node_ref(p.node)) {
            let c = control(tree.node_ref(sdt));
            if c.lock.locks_content() || c.data_bound || c.showing_placeholder {
                return Err(readonly(
                    "this paragraph is in a content control that is locked, bound to data or showing its placeholder, so its text cannot be edited",
                ));
            }
        }
        Ok(())
    }

    /// Refuses a text or property edit of a paragraph inside a tracked deletion or move away that holds whole blocks: a
    /// `w:del` or `w:moveFrom` between the paragraph and its container. The paragraph is gone in `Final`, so what an
    /// edit wrote there would not show, as for deleted text. Inside a `w:ins` or `w:moveTo` the paragraph is live.
    pub(super) fn check_not_wrapped_away(&self, p: &ParaView) -> Result<(), StetError> {
        let tree = self.tree_ro(&p.part)?;
        let container = super::blocks::container_of(tree, p.node);
        let mut cur = tree.node_ref(p.node).parent();
        while let Some(n) = cur {
            if Some(n.id()) == container {
                break;
            }
            if is_w(&n, "moveFrom") {
                return Err(readonly(
                    "this paragraph is in a tracked move, on the side it was moved away from, so it cannot be edited. Edit it where it was moved to, or reject that change first.",
                ));
            }
            if is_w(&n, "del") {
                return Err(readonly(
                    "this paragraph is deleted by a tracked change, so it cannot be edited. Reject that change first, or edit another paragraph.",
                ));
            }
            cur = n.parent();
        }
        Ok(())
    }

    /// True if the characters `range` of `Final` must stay out of an edit that the bracket rule of the difference would
    /// widen (design `revisions.md`, 2.5 rule 5): they are in another author's pending change, or deleting them would be
    /// refused. The rule then leaves the bracket standing, as the edit was before it.
    fn stays_out(&self, p: &ParaView, range: Range<usize>) -> bool {
        let Some(loc) = p.map.locate(Mode::Final, range.clone()) else {
            return true;
        };
        let deletion = Piece {
            start: range.start,
            end: range.end,
            with: String::new(),
            instr: None,
        };
        self.preflight(p, &deletion).is_err()
            || !matches!(self.foreign_item(p, loc.items), Ok(None))
    }

    /// Every check that can refuse an edit, run before anything changes.
    pub(super) fn preflight(&self, p: &ParaView, piece: &Piece) -> Result<(), StetError> {
        let map = &p.map;
        if piece.start < piece.end {
            let loc = map
                .locate(Mode::Final, piece.start..piece.end)
                .ok_or_else(|| invalid("a range lies outside the paragraph"))?;
            let loc = cover(p, loc)?;
            self.check_whole_items(p, loc.items.clone())?;
            if self.tracked() {
                self.refuse_empty_simple_fields(p, loc.items.clone())?;
            }
            if !piece.with.is_empty() {
                refuse_result_edit(p, piece, &loc)?;
            }
            if self.tracked() {
                self.check_deletable(p, loc.items.clone())?;
            }
            self.refuse_foreign_items(p, loc.items.clone())?;
        }
        if !piece.with.is_empty() || piece.start == piece.end {
            let gap = map
                .gap(Mode::Final, piece.start)
                .ok_or_else(|| invalid("an offset lies outside the paragraph"))?;
            self.check_gap(p, gap.left, gap.right)?;
            self.refuse_foreign_gap(p, gap.left, gap.right)?;
        }
        Ok(())
    }

    /// Refuses a range of items that are in something this release does not edit: a locked or bound
    /// control, ruby text, alternate content, or a simple field.
    pub(super) fn check_items(&self, p: &ParaView, items: Range<usize>) -> Result<(), StetError> {
        self.check_items_in(p, items, false)
    }

    /// `check_items` for a range that `cover` widened, which holds every field it touches whole: a simple field in it is
    /// deleted or formatted whole, as a complex field is, and only the other refusals apply.
    pub(super) fn check_whole_items(
        &self,
        p: &ParaView,
        items: Range<usize>,
    ) -> Result<(), StetError> {
        self.check_items_in(p, items, true)
    }

    /// Refuses a tracked deletion of a `w:fldSimple` with no content (issue #17): it has no run that a `w:del` could hold, and
    /// the element cannot stand in one, so a tracked deletion cannot mark it. Untracked, it goes with the range
    /// (`apply_piece`'s `drop_empty_simple_fields`).
    fn refuse_empty_simple_fields(
        &self,
        p: &ParaView,
        items: Range<usize>,
    ) -> Result<(), StetError> {
        let tree = self.tree_ro(&p.part)?;
        for i in items {
            let Some(item) = p.map.items().get(i) else {
                continue;
            };
            if item.kind == ItemKind::FieldBegin
                && item.vis.in_mode(Mode::Final)
                && super::cleanup::is_empty_simple_field(&tree.node_ref(item.node))
            {
                return Err(readonly(
                    "this range holds a simple field with no result, which has no text that a tracked deletion could mark. Delete it untracked (--no-track), or edit the text around it.",
                ));
            }
        }
        Ok(())
    }

    fn check_items_in(
        &self,
        p: &ParaView,
        items: Range<usize>,
        whole_fields: bool,
    ) -> Result<(), StetError> {
        let tree = self.tree_ro(&p.part)?;
        for i in items {
            let Some(item) = p.map.items().get(i) else {
                continue;
            };
            for ctx in p.map.context(item.ctx) {
                match ctx.kind {
                    WrapperKind::Control => {
                        let c = control(tree.node_ref(ctx.node));
                        if c.lock.locks_content() || c.data_bound || c.showing_placeholder {
                            return Err(readonly(
                                "this text is in a content control that is locked, bound to data or showing its placeholder, so it cannot be edited",
                            ));
                        }
                    }
                    WrapperKind::Alternate | WrapperKind::Ruby => {
                        return Err(unsupported(
                            "this text is inside ruby text or alternate content, which this release does not edit",
                        ));
                    }
                    WrapperKind::FieldSimple if !whole_fields => {
                        return Err(readonly(
                            "this text is the result of a simple field, which is read-only",
                        ));
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }
}

impl Compiler<'_, '_> {
    /// Refuses an insertion point that is strictly inside something whose text is read-only, given the items on its two sides
    /// (design `revisions.md`, 4.2 rule 1). The point is inside a field, simple or complex, or a content control that is
    /// locked, bound to data or showing its placeholder, only when both neighbours are in it: at its start or its end the point
    /// is outside, and the gap rule puts the new text before or after it. Ruby text and alternate content are refused on
    /// either side.
    pub(super) fn check_gap(
        &self,
        p: &ParaView,
        left: Option<usize>,
        right: Option<usize>,
    ) -> Result<(), StetError> {
        let tree = self.tree_ro(&p.part)?;
        let items = p.map.items();
        let controls_of = |i: Option<usize>| -> Vec<crate::wordml::NodeId> {
            i.and_then(|i| items.get(i))
                .map(|item| {
                    p.map
                        .context(item.ctx)
                        .filter(|c| c.kind == WrapperKind::Control)
                        .map(|c| c.node)
                        .collect()
                })
                .unwrap_or_default()
        };
        let (left_controls, right_controls) = (controls_of(left), controls_of(right));
        for i in [left, right].into_iter().flatten() {
            let Some(item) = items.get(i) else {
                continue;
            };
            for ctx in p.map.context(item.ctx) {
                match ctx.kind {
                    WrapperKind::Control => {
                        let around =
                            left_controls.contains(&ctx.node) && right_controls.contains(&ctx.node);
                        let c = control(tree.node_ref(ctx.node));
                        if around
                            && (c.lock.locks_content() || c.data_bound || c.showing_placeholder)
                        {
                            return Err(readonly(
                                "this text is in a content control that is locked, bound to data or showing its placeholder, so it cannot be edited",
                            ));
                        }
                    }
                    WrapperKind::Alternate | WrapperKind::Ruby => {
                        return Err(unsupported(
                            "this text is inside ruby text or alternate content, which this release does not edit",
                        ));
                    }
                    _ => {}
                }
            }
        }
        let (Some(l), Some(r)) = (left, right) else {
            return Ok(());
        };
        let fields_of = |i: usize| {
            let mut out = Vec::new();
            let mut id = items.get(i).map(|it| it.field).filter(|f| *f != NO_FIELD);
            while let Some(f) = id {
                out.push(f);
                id = p
                    .map
                    .fields()
                    .iter()
                    .find(|r| r.id == f)
                    .and_then(|r| r.parent);
            }
            out
        };
        let outer = fields_of(r);
        if fields_of(l).iter().any(|f| outer.contains(f)) {
            return Err(readonly(
                "this position is inside a field, whose result is read-only",
            ));
        }
        Ok(())
    }

    /// Refuses a tracked deletion of an equation that already holds a tracked deletion (RP013: Word deletes a
    /// math run with a `w:del` inside its `m:r`). An equation is deleted whole, with a `w:del` around it, and
    /// that would put a `w:del` inside a `w:del` (W5); the deletion inside is another revision, which is
    /// never edited.
    fn check_deletable(&self, p: &ParaView, items: Range<usize>) -> Result<(), StetError> {
        let tree = self.tree_ro(&p.part)?;
        for i in items {
            let Some(item) = p.map.items().get(i) else {
                continue;
            };
            if item.kind != crate::wordml::ItemKind::Math {
                continue;
            }
            let mut stack: Vec<_> = tree.node_ref(item.node).child_elements().collect();
            while let Some(n) = stack.pop() {
                if is_w(&n, "del") {
                    return Err(readonly(
                        "this equation holds a tracked deletion, so it cannot be deleted as a tracked change. Accept or reject that deletion first, or edit around the equation.",
                    ));
                }
                stack.extend(n.child_elements());
            }
        }
        Ok(())
    }
}

/// What a range covers, widened to whole fields. A field is one unit: its begin, its code, its separator,
/// its result and its end are covered together or not at all, and a range that covers all the visible
/// characters of a field's result covers the field, though the begin and the end have no width and lie at
/// the range's edges. A range that covers part of a field, or only part of a field's result, is
/// `readonly_region`, as is one that touches a field that spans paragraphs.
pub(super) fn cover(p: &ParaView, mut loc: Located) -> Result<Located, StetError> {
    let items = p.map.items();
    let fields = p.map.fields();
    if fields.is_empty() {
        return Ok(loc);
    }
    let in_final = |i: usize| {
        items
            .get(i)
            .is_some_and(|it| it.len > 0 && it.vis.in_mode(Mode::Final))
    };
    // The fields that a covered character is in, and the fields they are nested in.
    let mut touched: Vec<u32> = Vec::new();
    for s in &loc.spans {
        let Some(item) = items.get(s.item) else {
            continue;
        };
        let mut id = (item.field != NO_FIELD).then_some(item.field);
        while let Some(f) = id {
            if !touched.contains(&f) {
                touched.push(f);
            }
            id = fields.iter().find(|r| r.id == f).and_then(|r| r.parent);
        }
    }
    let position = |node: crate::wordml::NodeId, kind: ItemKind| {
        items.iter().position(|i| i.node == node && i.kind == kind)
    };
    let (mut lo, mut hi) = (loc.items.start, loc.items.end);
    for f in fields {
        let begin = position(f.begin, ItemKind::FieldBegin);
        let end = f.end.and_then(|e| position(e, ItemKind::FieldEnd));
        let begin_in = begin.is_some_and(|b| loc.items.contains(&b));
        let end_in = end.is_some_and(|e| loc.items.contains(&e));
        if !(touched.contains(&f.id) || begin_in || end_in) {
            continue;
        }
        let whole = match (begin, end, f.begins_here) {
            (Some(b), Some(e), true) => {
                (b + 1..e).all(|i| !in_final(i) || loc.spans.iter().any(|s| s.item == i && s.whole))
            }
            _ => false,
        };
        let (Some(b), Some(e), true) = (begin, end, whole) else {
            return Err(readonly(
                "the range covers only part of a field. A field is deleted whole, from its first character to its last, or not at all.",
            ));
        };
        lo = lo.min(b);
        hi = hi.max(e + 1);
    }
    loc.items = lo..hi;
    Ok(loc)
}

/// Refuses new text in place of exactly a field's result: a range, widened by `cover`, that starts where a field starts and
/// ends where its result ends. Both edges are at the field, so the new text would be the field's result, which is read-only
/// (design `revisions.md`, 4.2). A range that starts before the field or ends after it holds the whole field, and its new
/// text replaces the field.
pub(super) fn refuse_result_edit(
    p: &ParaView,
    piece: &Piece,
    loc: &Located,
) -> Result<(), StetError> {
    let items = p.map.items();
    let starts = final_starts(&p.map);
    let position = |node: crate::wordml::NodeId, kind: ItemKind| {
        items.iter().position(|i| i.node == node && i.kind == kind)
    };
    for f in p.map.fields().iter().filter(|f| f.begins_here) {
        let begin = position(f.begin, ItemKind::FieldBegin);
        let end = f.end.and_then(|e| position(e, ItemKind::FieldEnd));
        let (Some(b), Some(e)) = (begin, end) else {
            continue;
        };
        let at = |i: usize| starts.get(i).copied();
        if loc.items.contains(&b)
            && loc.items.contains(&e)
            && at(b) == Some(piece.start)
            && at(e) == Some(piece.end)
        {
            return Err(readonly(
                "this position is inside a field, whose result is read-only",
            ));
        }
    }
    Ok(())
}

/// Refuses text that XML cannot carry, and a carriage return, which is not a character of the text
/// model. Atoms are checked after the difference, since an atom that is kept is not written.
pub(super) fn check_carriable(text: &str) -> Result<(), StetError> {
    for c in text.chars() {
        let atom = matches!(c, '\u{1}'..='\u{6}' | '\u{c}' | '\u{e}');
        let ok = matches!(c, '\t' | '\n' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}');
        if !atom && !ok {
            return Err(invalid(format!(
                "the new text holds U+{:04X}, which cannot be written in a Word document. Use \\n for a line break and \\t for a tab.",
                u32::from(c)
            )));
        }
    }
    Ok(())
}
