//! The formatting of text inserted after a paragraph whose mark has no run properties (issue #33, decision 0028).
//!
//! A new paragraph's text takes its run properties from the paragraph mark it copies (`w:pPr/w:rPr`), which is what Word
//! types with after Enter when the mark carries the paragraph's formatting. Documents that other tools write often leave the
//! mark empty and format every run, and then Word types with the formatting of the text before the cursor: the last run of
//! the paragraph. So when the anchor's mark has no run properties (its change-tracking elements aside), the text of a
//! paragraph inserted after it takes the run properties of its last run of text that is not deleted. An anchor whose mark
//! has properties keeps the rule of the mark.

use super::compiler::Compiler;
use super::names::is_w;
use super::outcome::Effect;
use super::policy::is_change_tracking;
use super::props_edit::find_chain;
use super::tree_ops::{detach, insert, rpr_of, strip_change_tracking};
use crate::api::error::StetError;
use crate::wordml::{BlockKey, NodeId};
use crate::xml::{NodeRef, SpanTree};

/// The run properties a paragraph's text ends with, to copy into new text after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EndFormat(NodeId);

/// True when the paragraph's mark carries a run property, a change-tracking element aside.
fn mark_has_props(tree: &SpanTree, para: NodeId) -> bool {
    find_chain(tree, para, &["pPr", "rPr"]).is_some_and(|rpr| {
        tree.node_ref(rpr)
            .child_elements()
            .any(|c| !is_change_tracking(c.local_name()))
    })
}

/// True for a run inside a deletion or the source of a move, whose text is not in the paragraph's Final text.
fn deleted(run: &NodeRef<'_>) -> bool {
    let mut at = run.parent();
    while let Some(a) = at {
        if is_w(&a, "p") {
            return false;
        }
        if is_w(&a, "del") || is_w(&a, "moveFrom") {
            return true;
        }
        at = a.parent();
    }
    false
}

/// The `w:rPr` of the paragraph's last run that holds text, a tab or a symbol and is not deleted, outside any nested
/// paragraph (a text box's).
fn last_text_run(tree: &SpanTree, para: NodeId) -> Option<NodeId> {
    let mut last = None;
    walk_in_order(tree.node_ref(para), &mut |c| {
        let text = is_w(&c, "r")
            && c.child_elements().any(|k| {
                (is_w(&k, "t") && !k.text_content().is_empty())
                    || is_w(&k, "tab")
                    || is_w(&k, "sym")
            });
        if text && !deleted(&c) {
            last = Some(c.id());
        }
    });
    last.and_then(|run| rpr_of(tree, run))
}

/// Calls `f` on every element below `n` in document order, not entering nested paragraphs, text boxes or `w:pPr`.
fn walk_in_order<'a>(n: NodeRef<'a>, f: &mut dyn FnMut(NodeRef<'a>)) {
    for c in n.child_elements() {
        if is_w(&c, "p") || is_w(&c, "txbxContent") || is_w(&c, "pPr") {
            continue;
        }
        f(c);
        if !is_w(&c, "r") {
            walk_in_order(c, f);
        }
    }
}

impl Compiler<'_, '_> {
    /// The run properties that text typed after the paragraph `anchor` takes when its mark has none: those of its last run of
    /// text. `None` when the anchor is not a paragraph, when its mark has run properties (the mark's rule holds), or when
    /// its last run has none.
    pub(crate) fn end_format(&self, anchor: &BlockKey) -> Result<Option<EndFormat>, StetError> {
        let tree = self.tree_ro(anchor.part())?;
        let node = tree.node_ref(anchor.node());
        if !node.is_element() || !is_w(&node, "p") || mark_has_props(tree, anchor.node()) {
            return Ok(None);
        }
        Ok(last_text_run(tree, anchor.node()).map(EndFormat))
    }

    /// Gives every run of the new paragraph `made` a copy of `format`, in place of the properties it copied from an empty
    /// mark. Hidden text and change tracking are left out of the copy, as `build_mark_run` leaves them out.
    pub(crate) fn apply_end_format(
        &mut self,
        made: &BlockKey,
        format: EndFormat,
    ) -> Result<Effect, StetError> {
        self.begin();
        match self.apply_end_format_inner(made, format) {
            Ok(()) => Ok(self.end()),
            Err(e) => {
                self.fx = Effect::default();
                Err(e)
            }
        }
    }

    fn apply_end_format_inner(
        &mut self,
        made: &BlockKey,
        format: EndFormat,
    ) -> Result<(), StetError> {
        let runs: Vec<NodeId> = {
            let tree = self.tree_ro(made.part())?;
            let mut out = Vec::new();
            walk_in_order(tree.node_ref(made.node()), &mut |c| {
                if is_w(&c, "r") {
                    out.push(c.id());
                }
            });
            out
        };
        let tree = self.tx.part_mut(made.part())?;
        for run in runs {
            if let Some(old) = rpr_of(tree, run) {
                detach(tree, old)?;
            }
            let copy = tree.edit().clone_subtree(format.0)?;
            strip_change_tracking(tree, copy)?;
            let hidden: Vec<NodeId> = tree
                .node_ref(copy)
                .child_elements()
                .filter(|c| is_w(c, "vanish") || is_w(c, "specVanish") || is_w(c, "oMath"))
                .map(|c| c.id())
                .collect();
            for id in hidden {
                detach(tree, id)?;
            }
            if tree.node_ref(copy).child_elements().next().is_some() {
                let first = tree.node_ref(run).first_child().map(|c| c.id());
                insert(tree, run, first, copy)?;
            }
        }
        self.touch(made);
        Ok(())
    }
}
