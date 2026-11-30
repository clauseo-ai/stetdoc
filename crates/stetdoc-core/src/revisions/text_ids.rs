//! A new `w14:textId` for each paragraph whose text a transaction changed (issue #30).
//!
//! Word writes a `w14:textId` on a paragraph and gives it a new one whenever the paragraph's text changes, so a tool that
//! compares two versions can tell which paragraphs changed by it. A paragraph keeps its `w14:paraId` through every edit, and
//! now takes a new `textId` when the text it holds differs from the base's: inserted, deleted, accepted or rejected text, a
//! field's code. The text is every text node below the paragraph, deleted text included, so wrapping text in a revision
//! or unwrapping it (accepting an insertion) changes nothing, while a tracked insertion or deletion, and accepting a
//! deletion or rejecting an insertion, do. A paragraph with no `textId` gets none, as Word gives none to a document that
//! has none, and a paragraph that the transaction created already has the one `blocks.rs` writes.

use crate::api::error::StetError;
use crate::state::Tx;
use crate::wordml::IdKind;
use crate::xml::{NodeId, SpanTree};
use std::sync::Arc;

/// The Word 2010 namespace, the only one `textId` is written in.
const W14_URI: &str = "http://schemas.microsoft.com/office/word/2010/wordml";

/// True when the node is a paragraph that carries a `w14:textId`.
fn has_text_id(tree: &SpanTree, node: NodeId) -> bool {
    let n = tree.node_ref(node);
    n.is_element()
        && n.local_name() == "p"
        && n.attrs()
            .any(|a| a.local_name() == "textId" && a.namespace() == W14_URI)
}

/// Gives a new `textId` to every paragraph that the transaction touched, that the base had with a `textId`, and whose text is
/// not the base's. The ids are minted in the order the blocks were touched, so a dry run and the real edit mint the same ones.
pub(crate) fn refresh_text_ids(tx: &mut Tx<'_>) -> Result<(), StetError> {
    let mut stale: Vec<(Arc<str>, NodeId)> = Vec::new();
    {
        let (now, was) = (tx.parts(), tx.base().parts());
        for key in tx.touched() {
            if stale
                .iter()
                .any(|(p, n)| **p == **key.part() && *n == key.node())
            {
                continue;
            }
            let (Some(a), Some(b)) = (now.id(key.part()), was.id(key.part())) else {
                continue;
            };
            let (after, before) = (now.tree(a)?, was.tree(b)?);
            // A node that is not in the base reads as no element there, so a paragraph the transaction made is left out.
            if !has_text_id(after, key.node()) || !has_text_id(before, key.node()) {
                continue;
            }
            if after.node_ref(key.node()).text_content()
                != before.node_ref(key.node()).text_content()
            {
                stale.push((key.part().clone(), key.node()));
            }
        }
    }
    for (part, node) in stale {
        let id = tx.mint_id(IdKind::TextId, &part)?;
        tx.part_mut(&part)?
            .edit()
            .set_attr(node, W14_URI, "textId", &format!("{id:08X}"))?;
    }
    Ok(())
}
