//! What a resolution does to the tree besides applying a rule (design `revisions.md`, 3B and 6.2): unwrapping
//! an element, removing one while its range markers stay, renaming deleted text back, pruning the
//! containers that became empty, and finding the block that owns a node.

use super::join::{is_leftover, leftovers};
use super::names::{is_w, is_word_ns};
use super::tree_ops::{child_ids, detach, insert, move_to, next_sibling_of, parent_of, rename};
use crate::api::error::StetError;
use crate::wordml::{NodeId, revision_at};
use crate::xml::{NodeKind, NodeRef, SpanTree};

/// True if the node is in the document: its ancestors reach the root element.
pub(super) fn is_attached(tree: &SpanTree, node: NodeId) -> bool {
    let root = tree.root().id();
    let mut cur = Some(tree.node_ref(node));
    while let Some(n) = cur {
        if n.id() == root {
            return true;
        }
        cur = n.parent();
    }
    false
}

/// The children of `el` take its place, in order, and `el` goes. Returns the parent.
pub(super) fn unwrap_element(tree: &mut SpanTree, el: NodeId) -> Result<NodeId, StetError> {
    let parent = parent_of(tree, el)
        .ok_or_else(|| super::errors::internal("an unwrapped element has no parent"))?;
    for c in child_ids(tree, el) {
        move_to(tree, c, parent, Some(el))?;
    }
    detach(tree, el)?;
    Ok(parent)
}

/// The ids of the revision elements strictly below a node.
pub(super) fn revision_ids_below(tree: &SpanTree, node: NodeId) -> Vec<i64> {
    let mut out = Vec::new();
    let mut stack = vec![tree.node_ref(node)];
    while let Some(n) = stack.pop() {
        for c in n.child_elements() {
            if let Some(r) = revision_at(&c)
                && let Some(id) = r.id
            {
                out.push(id);
            }
            stack.push(c);
        }
    }
    out.sort_unstable();
    out
}

/// The ids of the revision elements at or below a node.
pub(super) fn revision_ids_in(tree: &SpanTree, node: NodeId) -> Vec<i64> {
    let mut out = revision_ids_below(tree, node);
    if let Some(id) = revision_at(&tree.node_ref(node)).and_then(|r| r.id) {
        out.push(id);
    }
    out
}

/// Removes `el` and what it holds, except the range markers and comment references, which move to where
/// `el` was, so that no start loses its end. Returns the parent and the ids of the revisions that went
/// with it.
///
/// A range marker may stand between blocks, but a run may not: when `el` is a block-level element (a
/// row, a cell, a table) and a comment reference run is among what stays, what stays goes to the end of
/// the paragraph before `el` in document order, or the start of the one after it, in order, and that
/// paragraph is what is returned as the parent. The range markers that stand between `el` and that
/// paragraph go into it too, on the same side of what stays as they were, so that a range whose start was
/// in `el` and whose end stood between the blocks (or the other way round) keeps its start before its end,
/// as `join::place_leftovers` does with the markers between two paragraphs.
pub(super) fn remove_hoisting(
    tree: &mut SpanTree,
    el: NodeId,
) -> Result<(NodeId, Vec<i64>), StetError> {
    let h = hoist_out(tree, el)?;
    Ok((h.to, h.swallowed))
}

/// What [`hoist_out`] did.
pub(super) struct Hoisted {
    /// Where what stays went: the parent of the removed element, or the paragraph that took it.
    pub to: NodeId,
    /// The ids of the revisions that went with the element.
    pub swallowed: Vec<i64>,
    /// True if `to` is an empty paragraph made to take what stays, because the story had no other.
    pub made: bool,
}

/// [`remove_hoisting`], and whether the paragraph that took what stays was made for it.
pub(super) fn hoist_out(tree: &mut SpanTree, el: NodeId) -> Result<Hoisted, StetError> {
    let parent = parent_of(tree, el)
        .ok_or_else(|| super::errors::internal("a removed element has no parent"))?;
    let mut keep: Vec<NodeId> = Vec::new();
    let mut stack: Vec<NodeRef<'_>> = tree.node_ref(el).child_elements().collect();
    stack.reverse();
    // Document order, so the markers keep their order (a comment's start before its end): a pre-order walk, which takes a
    // leftover whole and goes into anything else.
    while let Some(n) = stack.pop() {
        if is_leftover(&n) {
            keep.push(n.id());
        } else {
            let at = stack.len();
            stack.extend(n.child_elements());
            if let Some(children) = stack.get_mut(at..) {
                children.reverse();
            }
        }
    }
    let swallowed: Vec<i64> = revision_ids_below(tree, el)
        .into_iter()
        .filter(|id| {
            !keep
                .iter()
                .any(|k| revision_at(&tree.node_ref(*k)).and_then(|r| r.id) == Some(*id))
        })
        .collect();
    let has_run = keep.iter().any(|k| is_w(&tree.node_ref(*k), "r"));
    let mut to = parent;
    let mut made = false;
    if has_run && !within_paragraph(tree, parent) {
        if let Some((p, between)) = paragraph_beside(tree, el, false) {
            for &k in between.iter().chain(&keep) {
                move_to(tree, k, p, None)?;
            }
            to = p;
        } else if let Some((p, between)) = paragraph_beside(tree, el, true) {
            // After the paragraph's properties, and any white space before them.
            let ppr = tree
                .node_ref(p)
                .child_elements()
                .find(|c| is_w(c, "pPr"))
                .map(|c| c.id());
            let first = match ppr {
                Some(pp) => next_sibling_of(tree, pp),
                None => tree.node_ref(p).first_child().map(|c| c.id()),
            };
            for &k in keep.iter().chain(&between) {
                move_to(tree, k, p, first)?;
            }
            to = p;
        }
        if to == parent {
            // No paragraph is left in the story: one empty paragraph takes them where `el` was, since a
            // story is never left with none (a body that held only this table).
            let uri = super::names::wns(tree);
            let p = super::tree_ops::create_w(tree, &uri, "p")?;
            let story = top_level_of(tree, el);
            let at = story.unwrap_or(el);
            let holder = parent_of(tree, at).unwrap_or(parent);
            insert(tree, holder, Some(at), p)?;
            for &k in &keep {
                move_to(tree, k, p, None)?;
            }
            to = p;
            made = true;
        }
        detach(tree, el)?;
        return Ok(Hoisted {
            to,
            swallowed,
            made,
        });
    }
    for k in keep {
        move_to(tree, k, parent, Some(el))?;
    }
    detach(tree, el)?;
    Ok(Hoisted {
        to: parent,
        swallowed,
        made,
    })
}

/// A story (the body, a cell, a note, a comment, a header, a footer, a text box) that a removal left with no
/// block keeps one empty paragraph, which takes the range markers left between blocks there: a story is never
/// left with none. Returns the paragraph made, if one was.
pub(super) fn keep_a_paragraph(
    tree: &mut SpanTree,
    story: NodeId,
) -> Result<Option<NodeId>, StetError> {
    let (is_story, empty, sect, loose) = {
        let n = tree.node_ref(story);
        let is_story = is_word_ns(n.namespace())
            && matches!(
                n.local_name(),
                "body" | "tc" | "footnote" | "endnote" | "comment" | "hdr" | "ftr" | "txbxContent"
            );
        let empty = !n
            .child_elements()
            .any(|x| is_w(&x, "p") || is_w(&x, "tbl") || is_w(&x, "sdt") || is_w(&x, "customXml"));
        let sect = n
            .child_elements()
            .find(|x| is_w(x, "sectPr"))
            .map(|x| x.id());
        let loose: Vec<NodeId> = n
            .child_elements()
            .filter(|x| is_leftover(x))
            .map(|x| x.id())
            .collect();
        (is_story, empty, sect, loose)
    };
    if !is_story || !empty {
        return Ok(None);
    }
    let uri = super::names::wns(tree);
    let p = super::tree_ops::create_w(tree, &uri, "p")?;
    match sect {
        Some(s) => insert(tree, story, Some(s), p)?,
        None => tree.edit().append_child(story, p)?,
    }
    for l in loose {
        move_to(tree, l, p, None)?;
    }
    Ok(Some(p))
}

/// The outermost block-level ancestor of `el` (or `el`) below its story: where a paragraph can stand in
/// its place.
fn top_level_of(tree: &SpanTree, el: NodeId) -> Option<NodeId> {
    let mut cur = tree.node_ref(el);
    loop {
        let parent = cur.parent()?;
        let story = parent.parent().is_none()
            || (is_word_ns(parent.namespace())
                && matches!(
                    parent.local_name(),
                    "body"
                        | "tc"
                        | "txbxContent"
                        | "footnote"
                        | "endnote"
                        | "comment"
                        | "hdr"
                        | "ftr"
                ));
        if story {
            return Some(cur.id());
        }
        cur = parent;
    }
}

/// True if `node` is a paragraph or lies in one.
fn within_paragraph(tree: &SpanTree, node: NodeId) -> bool {
    let mut cur = Some(tree.node_ref(node));
    while let Some(n) = cur {
        if is_w(&n, "p") {
            return true;
        }
        cur = n.parent();
    }
    false
}

/// The paragraph next to `el` in document order within its story, outside it: the one before it, or the
/// one after it if `after`, with the range markers that stand between `el` and it, in document order.
fn paragraph_beside(tree: &SpanTree, el: NodeId, after: bool) -> Option<(NodeId, Vec<NodeId>)> {
    // The outermost paragraph of a subtree, first or last in document order, collecting the markers passed.
    fn edge(n: &crate::xml::NodeRef<'_>, after: bool, passed: &mut Vec<NodeId>) -> Option<NodeId> {
        let kids: Vec<_> = n.child_elements().collect();
        let ordered: Box<dyn Iterator<Item = _>> = if after {
            Box::new(kids.into_iter())
        } else {
            Box::new(kids.into_iter().rev())
        };
        for c in ordered {
            if is_w(&c, "p") {
                return Some(c.id());
            }
            if is_leftover(&c) {
                passed.push(c.id());
            } else if let Some(p) = edge(&c, after, passed) {
                return Some(p);
            }
        }
        None
    }
    // In the order walked: backwards when the paragraph is before `el`.
    let mut passed = Vec::new();
    let found = |p: NodeId, mut passed: Vec<NodeId>| {
        if !after {
            passed.reverse();
        }
        Some((p, passed))
    };
    let mut cur = tree.node_ref(el);
    loop {
        let mut sib = if after {
            cur.next_sibling()
        } else {
            cur.prev_sibling()
        };
        while let Some(s) = sib {
            if s.is_element() {
                if is_w(&s, "p") {
                    return found(s.id(), passed);
                }
                if is_leftover(&s) {
                    passed.push(s.id());
                } else if let Some(p) = edge(&s, after, &mut passed) {
                    return found(p, passed);
                }
            }
            sib = if after {
                s.next_sibling()
            } else {
                s.prev_sibling()
            };
        }
        let parent = cur.parent()?;
        let story = parent.parent().is_none()
            || (is_word_ns(parent.namespace())
                && matches!(
                    parent.local_name(),
                    "body" | "txbxContent" | "footnote" | "endnote" | "comment" | "hdr" | "ftr"
                ));
        if story || is_w(&parent, "p") {
            return None;
        }
        cur = parent;
    }
}

/// Renames the deleted text below `el` back: `w:delText` to `w:t`, `w:delInstrText` to `w:instrText`.
pub(super) fn rename_text_back(tree: &mut SpanTree, el: NodeId) -> Result<(), StetError> {
    let mut targets: Vec<(NodeId, &'static str)> = Vec::new();
    let mut stack = vec![tree.node_ref(el)];
    while let Some(n) = stack.pop() {
        for c in n.child_elements() {
            if is_w(&c, "delText") {
                targets.push((c.id(), "t"));
            } else if is_w(&c, "delInstrText") {
                targets.push((c.id(), "instrText"));
            } else {
                stack.push(c);
            }
        }
    }
    for (id, name) in targets {
        rename(tree, id, name)?;
    }
    Ok(())
}

/// True for a `w:hyperlink` that holds nothing but range markers and white space. Word fills an empty link with its address
/// when fields are updated, so a removal that empties a link removes the link too, and its markers stay where it was.
pub(super) fn is_empty_link(n: &NodeRef<'_>) -> bool {
    is_w(n, "hyperlink")
        && n.children().all(|c| {
            super::carve::is_transparent(&c) || (!c.is_element() && c.kind() != NodeKind::Text)
        })
}

/// True for a `w:fldSimple` that holds nothing but range markers, white space and its `w:fldData`. A removal that empties a
/// simple field removes the field, as deleting all of a complex field's result deletes the field (`text::cover`): at once
/// untracked, and tracked when a deletion inside it is accepted. stetdoc writes a tracked deletion of a whole simple field as a
/// complex field (`simple_unfold`), but a document can hold a `w:fldSimple` whose content is all in a `w:del`.
pub(super) fn is_empty_simple_field(n: &NodeRef<'_>) -> bool {
    is_w(n, "fldSimple")
        && n.children().all(|c| {
            super::carve::is_transparent(&c)
                || is_w(&c, "fldData")
                || (!c.is_element() && c.kind() != NodeKind::Text)
        })
}

/// True for a `w:fldSimple` with no text: one that `is_empty_simple_field`, or that holds empty runs besides (`<w:r><w:t/></w:r>`,
/// `join::is_empty_run`), which have no width either. A deletion that holds such a field removes it (issue #46).
pub(super) fn is_blank_simple_field(n: &NodeRef<'_>) -> bool {
    is_w(n, "fldSimple")
        && n.children().all(|c| {
            super::carve::is_transparent(&c)
                || is_w(&c, "fldData")
                || super::join::is_empty_run(&c)
                || (!c.is_element() && c.kind() != NodeKind::Text)
        })
}

/// Unwraps each hyperlink or simple field of `links` that is still in the tree and is empty (`is_empty_link`,
/// `is_empty_simple_field`): an edit that removed all of a link's text removes the link, and one that removed all of a simple
/// field's result removes the field. Their markers take their place. One element can hold another (a link that ends with a
/// simple field), and the outer one is empty only once the inner one went, so the passes repeat until one unwraps nothing.
pub(super) fn unwrap_emptied_links(tree: &mut SpanTree, links: &[NodeId]) -> Result<(), StetError> {
    let mut left: Vec<NodeId> = links.to_vec();
    loop {
        let before = left.len();
        let mut kept = Vec::with_capacity(left.len());
        for link in left {
            if !is_attached(tree, link) {
                continue;
            }
            if is_emptied(&tree.node_ref(link)) {
                unwrap_emptied(tree, link)?;
            } else {
                kept.push(link);
            }
        }
        if kept.len() == before {
            return Ok(());
        }
        left = kept;
    }
}

/// True for a hyperlink or a simple field that a removal emptied.
fn is_emptied(n: &NodeRef<'_>) -> bool {
    is_empty_link(n) || is_empty_simple_field(n)
}

/// Unwraps an emptied hyperlink or simple field: its markers take its place, and a simple field's `w:fldData`, which is
/// part of the field, goes with it. Returns the parent.
fn unwrap_emptied(tree: &mut SpanTree, el: NodeId) -> Result<NodeId, StetError> {
    let data: Vec<NodeId> = tree
        .node_ref(el)
        .child_elements()
        .filter(|c| is_w(c, "fldData"))
        .map(|c| c.id())
        .collect();
    for d in data {
        detach(tree, d)?;
    }
    unwrap_element(tree, el)
}

/// Removes the containers that a removal emptied, from `start` up: an empty `w:rPr`, `w:pPr`, `w:trPr`,
/// `w:tcPr` or `w:numPr`, an insertion or deletion with nothing in it, and a hyperlink or a simple field with no text left
/// (`is_empty_link`, `is_empty_simple_field`), whose markers stay. The old properties inside a `*PrChange` may be empty, and are left. Returns the node that is left in the tree where the pruning
/// stopped: `start` itself if it stays, and what holds it if it went, which is what a caller that marks
/// `start` as changed marks, because a node that left the tree has no block to touch.
pub(super) fn prune_from(tree: &mut SpanTree, start: NodeId) -> Result<NodeId, StetError> {
    let mut cur = start;
    loop {
        if is_emptied(&tree.node_ref(cur)) {
            cur = unwrap_emptied(tree, cur)?;
            continue;
        }
        let (empty, prunable, parent) = {
            let n = tree.node_ref(cur);
            let empty = !n.children().any(|c| c.is_element());
            let prunable = is_word_ns(n.namespace())
                && matches!(
                    n.local_name(),
                    "rPr"
                        | "pPr"
                        | "trPr"
                        | "tcPr"
                        | "numPr"
                        | "ins"
                        | "del"
                        | "moveFrom"
                        | "moveTo"
                );
            let parent = n.parent().filter(|p| p.is_element()).map(|p| p.id());
            let in_snapshot = n
                .parent()
                .is_some_and(|p| is_word_ns(p.namespace()) && p.local_name().ends_with("PrChange"));
            (empty && !in_snapshot, prunable, parent)
        };
        if !(empty && prunable) {
            return Ok(cur);
        }
        let Some(parent) = parent else {
            return Ok(cur);
        };
        // A paragraph mark's revision with nothing else: the `w:ins` is the revision itself.
        detach(tree, cur)?;
        cur = parent;
    }
}

/// Which block owns a node, for touching: the paragraph it is in, else the row whose properties or
/// cell properties it is in, else the table whose properties or grid it is in.
pub(super) fn owner_block(tree: &SpanTree, node: NodeId) -> Option<NodeId> {
    let mut cur = Some(tree.node_ref(node));
    while let Some(n) = cur {
        if is_word_ns(n.namespace()) && matches!(n.local_name(), "p" | "tr" | "tbl") {
            return Some(n.id());
        }
        cur = n.parent();
    }
    None
}

/// Moves what a paragraph holds that is not its own content (markers, comment references) into another
/// paragraph, at its start, if the paragraph holds nothing else. Returns true if the paragraph is now
/// empty of content.
pub(super) fn hand_over_leftovers(
    tree: &mut SpanTree,
    from: NodeId,
    to: NodeId,
) -> Result<bool, StetError> {
    let Some(left) = leftovers(tree, from) else {
        return Ok(false);
    };
    let at = tree
        .node_ref(to)
        .child_elements()
        .find(|c| !is_w(c, "pPr"))
        .map(|c| c.id());
    for n in left {
        move_to(tree, n, to, at)?;
    }
    Ok(true)
}

/// Inserts `node` as a child of `parent` before `before` (a thin wrapper kept here for the resolvers).
pub(super) fn put(
    tree: &mut SpanTree,
    parent: NodeId,
    before: Option<NodeId>,
    node: NodeId,
) -> Result<(), StetError> {
    insert(tree, parent, before, node)
}
