//! Filling a content control that shows its placeholder (decision 0029, issue #34).
//!
//! The text of a control that shows its placeholder (`w:sdtPr/w:showingPlcHdr`) is read-only to every other edit. An untracked
//! replacement of exactly that text fills the control: its placeholder runs go, the new text goes in as a run inside it, and
//! the flag is removed. The new run keeps the placeholder run's properties except a `PlaceholderText` character style. A
//! tracked fill, or one with manual markup, is refused with the reason: no revision markup records the flag, so rejecting a
//! tracked fill could not give the placeholder back. A locked or data-bound control is left to the usual refusal, and so is
//! a range that is not exactly the placeholder.

use super::compiler::Compiler;
use super::errors::readonly;
use super::names::is_w;
use super::outcome::Effect;
use super::tree_ops::{detach, insert};
use crate::api::error::StetError;
use crate::wordml::{BlockKey, Mode, NodeId, WrapperKind, control, enclosing_controls};
use crate::xml::SpanTree;
use std::ops::Range;

/// Where the placeholder text sits: inside an inline control's `w:sdtContent`, or as the one paragraph of a block-level
/// control.
#[derive(Clone, Copy)]
enum Holder {
    /// The `w:sdtContent` of an inline control.
    Inline(NodeId),
    /// The paragraph, the only one of a block-level control.
    Block(NodeId),
}

/// The `w:sdtContent` child of a control.
fn content_of(tree: &SpanTree, sdt: NodeId) -> Option<NodeId> {
    tree.node_ref(sdt)
        .child_elements()
        .find(|c| is_w(c, "sdtContent"))
        .map(|c| c.id())
}

/// The first `w:r` below `node` in document order, depth first.
fn first_run_in_order(tree: &SpanTree, node: NodeId) -> Option<NodeId> {
    for c in tree.node_ref(node).child_elements() {
        if is_w(&c, "r") {
            return Some(c.id());
        }
        if is_w(&c, "pPr") {
            continue;
        }
        if let Some(found) = first_run_in_order(tree, c.id()) {
            return Some(found);
        }
    }
    None
}

impl Compiler<'_, '_> {
    /// Fills the control that shows its placeholder when `range` of the paragraph's Final text is exactly that placeholder,
    /// and returns the effect. `None` when the range is not a placeholder of a control that may be filled, so the edit takes
    /// its usual course (and its usual refusal). A tracked fill and a fill with manual markup (`manual`) are
    /// `readonly_region`, naming the route that works.
    pub(crate) fn fill_placeholder(
        &mut self,
        block: &BlockKey,
        range: Range<usize>,
        text: &str,
        manual: bool,
    ) -> Result<Option<Effect>, StetError> {
        if range.is_empty() || text.is_empty() {
            return Ok(None);
        }
        let Some((sdt, holder)) = self.placeholder_at(block, &range)? else {
            return Ok(None);
        };
        {
            let tree = self.tree_ro(block.part())?;
            let c = control(tree.node_ref(sdt));
            if c.lock.locks_content() || c.data_bound {
                return Ok(None);
            }
        }
        if self.tracked() || manual {
            return Err(readonly(
                "this content control shows its placeholder, and a placeholder is filled only by an untracked edit: no revision \
                 records the placeholder flag, so rejecting a tracked fill could not give the placeholder back",
            )
            .with_next("Run this replacement with --no-track (Edit::untracked), without manual markup."));
        }
        self.begin();
        match self.fill_inner(block, sdt, holder, text) {
            Ok(()) => Ok(Some(self.end())),
            Err(e) => {
                self.fx = Effect::default();
                Err(e)
            }
        }
    }

    /// The control showing its placeholder whose text is exactly `range`, and where that text is.
    fn placeholder_at(
        &self,
        block: &BlockKey,
        range: &Range<usize>,
    ) -> Result<Option<(NodeId, Holder)>, StetError> {
        let p = self.paragraph(block)?;
        let tree = self.tree_ro(&p.part)?;
        // A block-level control that holds only this paragraph, whose whole text is the range.
        for sdt in enclosing_controls(tree.node_ref(p.node)) {
            if !control(tree.node_ref(sdt)).showing_placeholder {
                continue;
            }
            let only_this = content_of(tree, sdt).is_some_and(|c| {
                let blocks: Vec<_> = tree
                    .node_ref(c)
                    .child_elements()
                    .filter(|k| is_w(k, "p") || is_w(k, "tbl") || is_w(k, "sdt"))
                    .collect();
                blocks.len() == 1 && blocks.first().is_some_and(|b| b.id() == p.node)
            });
            if only_this && *range == (0..p.map.len(Mode::Final)) {
                return Ok(Some((sdt, Holder::Block(p.node))));
            }
            return Ok(None);
        }
        // An inline control: the Final span of the items it holds.
        let mut spans: Vec<(NodeId, Range<usize>)> = Vec::new();
        let mut at = 0usize;
        for item in p.map.items() {
            if !item.vis.in_mode(Mode::Final) {
                continue;
            }
            let len = item.len as usize;
            for ctx in p.map.context(item.ctx) {
                if ctx.kind != WrapperKind::Control {
                    continue;
                }
                match spans.iter_mut().find(|(n, _)| *n == ctx.node) {
                    Some((_, r)) => r.end = at + len,
                    None => spans.push((ctx.node, at..at + len)),
                }
            }
            at += len;
        }
        for (sdt, span) in spans {
            if span == *range && control(tree.node_ref(sdt)).showing_placeholder {
                return Ok(content_of(tree, sdt).map(|c| (sdt, Holder::Inline(c))));
            }
        }
        Ok(None)
    }

    fn fill_inner(
        &mut self,
        block: &BlockKey,
        sdt: NodeId,
        holder: Holder,
        text: &str,
    ) -> Result<(), StetError> {
        let part = block.part().clone();
        let (place, format) = {
            let tree = self.tree_ro(&part)?;
            let place = match holder {
                Holder::Inline(c) | Holder::Block(c) => c,
            };
            let format = first_run_in_order(tree, place).and_then(|r| {
                tree.node_ref(r)
                    .child_elements()
                    .find(|c| is_w(c, "rPr"))
                    .map(|c| c.id())
            });
            (place, format)
        };
        let run = self.build_mark_run(&part, text, format)?;
        let tree = self.tx.part_mut(&part)?;
        // The placeholder's own character style goes with it; the run's other properties stay.
        let style: Vec<NodeId> = tree
            .node_ref(run)
            .child_elements()
            .filter(|c| is_w(c, "rPr"))
            .flat_map(|rpr| rpr.child_elements().collect::<Vec<_>>())
            .filter(|c| {
                is_w(c, "rStyle")
                    && c.attrs()
                        .any(|a| a.local_name() == "val" && a.value() == "PlaceholderText")
            })
            .map(|c| c.id())
            .collect();
        for id in style {
            detach(tree, id)?;
        }
        let empty = tree
            .node_ref(run)
            .child_elements()
            .find(|c| is_w(c, "rPr"))
            .filter(|rpr| rpr.child_elements().next().is_none())
            .map(|c| c.id());
        if let Some(rpr) = empty {
            detach(tree, rpr)?;
        }
        // The placeholder's content goes: every child of the control's content, or of the paragraph but its properties.
        let gone: Vec<NodeId> = tree
            .node_ref(place)
            .children()
            .filter(|c| !(c.is_element() && is_w(c, "pPr")))
            .map(|c| c.id())
            .collect();
        for id in gone {
            detach(tree, id)?;
        }
        insert(tree, place, None, run)?;
        let flags: Vec<NodeId> = tree
            .node_ref(sdt)
            .child_elements()
            .filter(|c| is_w(c, "sdtPr"))
            .flat_map(|pr| pr.child_elements().collect::<Vec<_>>())
            .filter(|c| is_w(c, "showingPlcHdr"))
            .map(|c| c.id())
            .collect();
        for id in flags {
            detach(tree, id)?;
        }
        self.touch(block);
        Ok(())
    }
}
