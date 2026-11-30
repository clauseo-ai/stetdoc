//! Applying one edit of a replacement to the XML: carve what it deletes, delete it by whose text it is,
//! and put the new text where the gap rule says. This is the body of `replace_text`, for one piece of
//! the difference, on the map that the call built before it changed anything.

use super::carve::groups;
use super::compiler::{Compiler, ParaView};
use super::errors::{internal, readonly};
use super::gap::{Boundary, SettleMode};
use super::keep::{Keep, keep_for};
use super::names::is_w;
use super::text::Piece;
use super::tree_ops::{detach, parent_of, rpr_of};
use crate::api::error::StetError;
use crate::wordml::{ItemKind, Mode, NO_FIELD, NodeId};
use crate::xml::NodeKind;
use std::ops::Range;

impl Compiler<'_, '_> {
    /// Applies one piece. `starts` are the `Final` offsets at which the map's items start, and `range` is the range the
    /// caller replaces, of which the piece is a part.
    pub(super) fn apply_piece(
        &mut self,
        p: &ParaView,
        starts: &[usize],
        piece: &Piece,
        range: &Range<usize>,
    ) -> Result<(), StetError> {
        if !self.tracked() && piece.instr.is_none() && self.untracked_in_place(p, starts, piece)? {
            return Ok(());
        }
        let map = &p.map;
        // What the new text replaces: the piece's own characters, or for an insertion inside the range the characters of the
        // range before it. A pure insertion, at an empty range, replaces nothing.
        let selection = if piece.start < piece.end {
            piece.start..piece.end
        } else if range.start < piece.start {
            range.start..piece.start
        } else {
            piece.start..piece.start
        };
        let keep = if piece.with.is_empty() {
            Keep::default()
        } else {
            keep_for(self.tree_ro(&p.part)?, p, selection)
        };
        // The simple fields with no text that a tracked deletion holds, written as deleted complex fields once the new text is
        // in place, as the place may be next to one.
        let mut blank = Vec::new();
        let (format, mut boundary, depth_item) = if piece.start < piece.end {
            let loc = map
                .locate(Mode::Final, piece.start..piece.end)
                .ok_or_else(|| internal("a range that was checked is outside the paragraph"))?;
            let loc = super::text::cover(p, loc)?;
            if map
                .items()
                .get(loc.items.clone())
                .is_some_and(|items| items.iter().any(|i| i.kind == ItemKind::NoteRef))
            {
                self.dropped_reference = true;
            }
            let before = map.gap(Mode::Final, piece.start);
            let after = map.gap(Mode::Final, piece.end);
            // The formatting of the first text that is deleted, read before the carve moves anything.
            let first_text_run = loc.spans.iter().find_map(|s| {
                let it = map.items().get(s.item)?;
                (it.kind == ItemKind::Text).then_some(it.run).flatten()
            });
            let format = match first_text_run {
                Some(run) => rpr_of(self.tree_ro(&p.part)?, run),
                None => {
                    let left = before.as_ref().and_then(|g| g.left);
                    let right = after.as_ref().and_then(|g| g.right);
                    self.format_source(p, left, right)?
                }
            };
            // The new text goes where the whole range was, which `cover` widened to the whole of every field it touches:
            // the depth that counts is the one after the last item of the widened range, past the end of a field whose
            // result the range ends with. Replacing exactly a field's result was refused before (`refuse_result_edit`).
            let last_item = loc.items.end.checked_sub(1);
            let empty_fields = self.empty_simple_fields(p, loc.items.clone())?;
            let carved = self.carve(p, &loc)?;
            let grouped = groups(self.tree_ro(&p.part)?, &carved.units);
            let boundary = self.delete_groups(p, grouped)?;
            let boundary = if self.tracked() {
                blank = empty_fields;
                boundary
            } else {
                self.drop_empty_simple_fields(p, empty_fields, boundary)?
            };
            if piece.with.is_empty() {
                return self.unfold_blank_simple_fields(&p.part, &blank);
            }
            let boundary =
                boundary.ok_or_else(|| internal("a deletion left no place for the new text"))?;
            (format, boundary, last_item)
        } else {
            let gap = map
                .gap(Mode::Final, piece.start)
                .ok_or_else(|| internal("an offset that was checked is outside the paragraph"))?;
            let format = self.format_source(p, gap.left, gap.right)?;
            // Past the fields with no width that stand at the gap, as past any element that ends there (issue #45).
            let left = past_empty_fields(p, gap.between.clone()).or(gap.left);
            let boundary = match (left, gap.right) {
                (Some(l), Some(r)) if l == r => {
                    let item = *map
                        .items()
                        .get(l)
                        .ok_or_else(|| internal("a gap names a missing item"))?;
                    let start = starts.get(l).copied().unwrap_or(0);
                    let at = item.from as usize + (piece.start - start);
                    self.boundary_inside_item(p, l, at)?
                }
                (Some(l), _) => self.boundary_after_item(p, l)?,
                (None, _) => self.boundary_at_start(p)?,
            };
            (format, boundary, left)
        };
        let (settled, ends) = self.settle_keeping(&p.part, boundary, SettleMode::Insert, &keep)?;
        boundary = settled;
        if self.field_depth_after(p, depth_item) - ends > 0 {
            return Err(readonly(
                "this position is inside a field, whose result is read-only",
            ));
        }
        // With no text to copy from, the source is the paragraph mark, whose hidden formatting the new
        // text does not take: `build_mark_run` drops it, as `insert_block` does.
        let from_mark = {
            let tree = self.tree_ro(&p.part)?;
            format
                .and_then(|f| parent_of(tree, f))
                .is_some_and(|ppr| is_w(&tree.node_ref(ppr), "pPr"))
        };
        if let Some(instr) = &piece.instr {
            self.place_field(&p.part, boundary, (format, from_mark), instr, &piece.with)?;
        } else {
            let run = if from_mark {
                self.build_mark_run(&p.part, &piece.with, format)?
            } else {
                self.build_run(&p.part, &piece.with, format)?
            };
            self.place_run(&p.part, boundary, run)?;
        }
        self.unfold_blank_simple_fields(&p.part, &blank)
    }

    /// The simple fields with no text among a deletion's items (`cleanup::is_blank_simple_field`), found before the deletion
    /// changes anything: a field that the deletion itself empties is removed after the new text is placed
    /// (`unwrap_emptied_links`), as the place may be inside it.
    fn empty_simple_fields(
        &self,
        p: &ParaView,
        items: Range<usize>,
    ) -> Result<Vec<NodeId>, StetError> {
        let tree = self.tree_ro(&p.part)?;
        Ok(p.map
            .items()
            .get(items)
            .unwrap_or_default()
            .iter()
            .filter(|i| i.kind == ItemKind::FieldBegin && i.vis.in_mode(Mode::Final))
            .map(|i| i.node)
            .filter(|n| super::cleanup::is_blank_simple_field(&tree.node_ref(*n)))
            .collect())
    }

    /// Removes the simple fields with no text that an untracked deletion held (`empty_simple_fields`): they go with the text
    /// around them, empty runs and all, as they have no character to delete (issues #17 and #46). Their range markers stay
    /// where they were. Returns the place for the new text, moved past a field that went. A tracked deletion writes them as
    /// deleted complex fields instead (`unfold_blank_simple_fields`).
    fn drop_empty_simple_fields(
        &mut self,
        p: &ParaView,
        fields: Vec<NodeId>,
        mut boundary: Option<Boundary>,
    ) -> Result<Option<Boundary>, StetError> {
        if fields.is_empty() {
            return Ok(boundary);
        }
        let tree = self.tx.part_mut(&p.part)?;
        for field in fields {
            if !super::cleanup::is_attached(tree, field) {
                continue;
            }
            let next = tree.node_ref(field).next_sibling().map(|s| s.id());
            let hollow: Vec<NodeId> = tree
                .node_ref(field)
                .child_elements()
                .filter(super::join::is_empty_run)
                .map(|c| c.id())
                .collect();
            for run in hollow {
                detach(tree, run)?;
            }
            super::cleanup::unwrap_emptied_links(tree, &[field])?;
            if let Some(b) = boundary.as_mut()
                && b.before == Some(field)
            {
                b.before = next;
            }
        }
        Ok(boundary)
    }

    /// Untracked, an edit that lies inside one text node is done in the node, so that the runs of the
    /// paragraph stay as they were. Returns false when the edit is not that simple. Text in a field is never
    /// that simple: the edit takes the path a tracked edit takes, which widens a deletion to the whole field
    /// and refuses new text inside a field's result, so that untracked changes only whether the change is
    /// tracked and never what is read-only.
    fn untracked_in_place(
        &mut self,
        p: &ParaView,
        starts: &[usize],
        piece: &Piece,
    ) -> Result<bool, StetError> {
        if piece.with.contains(['\t', '\n']) {
            return Ok(false);
        }
        let map = &p.map;
        let (node, from, to) = if piece.start < piece.end {
            let Some(loc) = map.locate(Mode::Final, piece.start..piece.end) else {
                return Ok(false);
            };
            let [span] = loc.spans.as_slice() else {
                return Ok(false);
            };
            let Some(item) = map.items().get(span.item) else {
                return Ok(false);
            };
            if item.kind != ItemKind::Text || item.field != NO_FIELD {
                return Ok(false);
            }
            (span.node, span.start as usize, span.end as usize)
        } else {
            let Some(gap) = map.gap(Mode::Final, piece.start) else {
                return Ok(false);
            };
            let (Some(l), Some(r)) = (gap.left, gap.right) else {
                return Ok(false);
            };
            let Some(item) = map.items().get(l) else {
                return Ok(false);
            };
            if l != r || item.kind != ItemKind::Text || item.field != NO_FIELD {
                return Ok(false);
            }
            let at = item.from as usize + (piece.start - starts.get(l).copied().unwrap_or(0));
            (item.node, at, at)
        };
        {
            let tree = self.tree_ro(&p.part)?;
            if tree.node_ref(node).kind() != NodeKind::Text {
                return Ok(false);
            }
        }
        let tree = self.tx.part_mut(&p.part)?;
        tree.edit()
            .replace_text_range(node, from, to, &piece.with)?;
        let empty = tree.node_ref(node).text().is_empty();
        if empty {
            self.prune_empty_text(&p.part, node)?;
        } else if let Some(holder) = parent_of(self.tree_ro(&p.part)?, node) {
            let tree = self.tx.part_mut(&p.part)?;
            super::tree_ops::ensure_preserve(tree, holder)?;
        }
        Ok(true)
    }

    /// Removes a text node that has become empty, the `w:t` that held it, the run that held that, and
    /// the revision wrapper that held the run, as far as each is left with nothing.
    fn prune_empty_text(
        &mut self,
        part: &std::sync::Arc<str>,
        text: NodeId,
    ) -> Result<(), StetError> {
        let tree = self.tx.part_mut(part)?;
        let Some(holder) = parent_of(tree, text) else {
            return Ok(());
        };
        let only = tree.node_ref(holder).children().count() == 1;
        if !only {
            detach(tree, text)?;
            return Ok(());
        }
        let run = parent_of(tree, holder);
        detach(tree, holder)?;
        let Some(run) = run else { return Ok(()) };
        let run_empty = {
            let n = tree.node_ref(run);
            super::names::is_w(&n, "r")
                && n.children()
                    .all(|c| !c.is_element() || super::names::is_w(&c, "rPr"))
        };
        if run_empty {
            let wrapper = parent_of(tree, run);
            detach(tree, run)?;
            if let Some(w) = wrapper {
                super::wrap::drop_wrapper_if_empty(tree, w)?;
            }
        }
        Ok(())
    }
}

/// The last item of `between`, the items at a gap, that ends a field with no width which begins there too: a new insertion
/// goes after it, as it goes after a range end or a hyperlink that ends where it is inserted, and before what begins there,
/// such as a field with a result. `None` when no such field is there, or when the gap is at the end of a field that began
/// before it, whose end the boundary passes as it settles.
fn past_empty_fields(p: &ParaView, between: Range<usize>) -> Option<usize> {
    let mut depth = 0i64;
    let mut last = None;
    for i in between {
        let Some(item) = p.map.items().get(i) else {
            break;
        };
        if !item.vis.in_mode(Mode::Final) {
            continue;
        }
        match item.kind {
            ItemKind::FieldBegin => depth += 1,
            ItemKind::FieldEnd => {
                depth -= 1;
                if depth < 0 {
                    break;
                }
                if depth == 0 {
                    last = Some(i);
                }
            }
            _ => {}
        }
    }
    last
}
