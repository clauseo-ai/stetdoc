//! `insert` and `row`: new blocks, and the style lookup that names their paragraphs (design `document-and-ops.md` 2.3).

use super::context::{Context, Done};
use super::names::Refs;
use super::target;
use super::text::{follow_quotes, follow_quotes_in, quotes_to_follow};
use crate::api::error::{ErrorCode, StetError};
use crate::api::files::Place as ApiPlace;
use crate::api::op::{InsertOp, RowAction, RowOp};
use crate::revisions::compiler::Compiler;
use crate::revisions::types::{InsertRun, NewParagraph, Place, PropEdit};
use crate::state::Tx;
use crate::wordml::{BlockKey, BlockKind, StyleKind};

fn invalid(message: impl Into<String>) -> StetError {
    StetError::new(ErrorCode::InvalidPayload, message)
}

fn place_of(place: ApiPlace) -> Place {
    match place {
        ApiPlace::Before => Place::Before,
        ApiPlace::After => Place::After,
    }
}

/// How close a style name is to what was typed: names that hold it come first, then the shorter ones.
pub(super) fn nearest(typed: &str, names: &[String]) -> String {
    let typed = typed.to_lowercase();
    let mut ranked: Vec<&String> = names.iter().collect();
    ranked.sort_by_key(|n| {
        let lower = n.to_lowercase();
        (
            !(lower.contains(&typed) || typed.contains(&lower)),
            n.len().abs_diff(typed.len()),
        )
    });
    let shown: Vec<String> = ranked
        .into_iter()
        .take(6)
        .map(|n| format!("`{n}`"))
        .collect();
    shown.join(", ")
}

/// The `w:styleId` of a paragraph style, as `props::style_id` finds it.
pub(super) fn style_id(tx: &Tx<'_>, typed: &str) -> Result<String, StetError> {
    super::props::style_id(tx, StyleKind::Paragraph, typed)
}

/// `insert`: new paragraphs before or after a paragraph or a table, in order.
pub(super) fn insert(
    c: &mut Compiler<'_, '_>,
    cx: &Context<'_>,
    base: &Refs<'_>,
    op: &InsertOp,
) -> Result<Done, StetError> {
    let anchor = target::block(c.tx(), base, &op.r#ref)?;
    let (kind, _) = target::kind_of(c.tx(), &anchor)?;
    if kind == BlockKind::Row {
        return Err(invalid(format!(
            "{} is a table row. Insert a row with `row`, and paragraphs next to a paragraph or a table.",
            op.r#ref
        )));
    }
    let mut done = Done::naming(&[&anchor]);
    let mut at: BlockKey = anchor.clone();
    let mut place = place_of(op.place);
    // The quotes follow the anchor and its neighbours as they were before the first paragraph went in, read once.
    let mut quotes = op
        .paragraphs
        .iter()
        .any(|p| quotes_to_follow(cx, &p.text))
        .then(|| target::quote_context(c.tx(), &anchor));
    // Each paragraph after the first goes after the one before it, so the run carries its neighbours.
    let mut run = InsertRun::default();
    let mut made_all: Vec<BlockKey> = Vec::new();
    for paragraph in &op.paragraphs {
        let style = match &paragraph.style {
            Some(typed) => Some(style_id(c.tx(), typed)?),
            None => None,
        };
        // The quotes follow the paragraph the new one is next to, which is the anchor, whatever came before.
        let text = follow_quotes_in(
            c.tx(),
            cx,
            &anchor,
            ("", &paragraph.text, None),
            &mut done.warnings,
            &mut quotes,
        );
        // After a paragraph whose mark has no run properties, the text takes those of its last run, as Word types after
        // Enter there (issue #33, decision 0028).
        let end = if place == Place::After {
            c.end_format(&at)?
        } else {
            None
        };
        let effect = c.insert_block_in(
            &mut run,
            &at,
            place,
            &NewParagraph {
                text,
                props: PropEdit::default(),
                style,
            },
        )?;
        let made = effect.new_blocks.first().cloned().ok_or_else(|| {
            StetError::new(ErrorCode::Internal, "internal: an insertion made no block")
        })?;
        done.effects.push(effect);
        if let Some(format) = end
            && !paragraph.text.is_empty()
        {
            done.effects.push(c.apply_end_format(&made, format)?);
        }
        if let Some(name) = &paragraph.name {
            done.named.push((name.clone(), made.clone()));
        }
        // Each next paragraph goes after the one before it, as repeated Enters would put it.
        made_all.push(made.clone());
        at = made;
        place = Place::After;
    }
    // Manual markup underlines the new paragraphs, once they are all in.
    for made in &made_all {
        if let Some(effect) = super::manual::underline_new(c, cx, made, &mut done.marked)? {
            done.effects.push(effect);
        }
    }
    Ok(done)
}

/// `row`: a table row inserted next to a row, or deleted.
pub(super) fn row(
    c: &mut Compiler<'_, '_>,
    cx: &Context<'_>,
    base: &Refs<'_>,
    op: &RowOp,
) -> Result<Done, StetError> {
    let key = target::block(c.tx(), base, &op.r#ref)?;
    let (kind, _) = target::kind_of(c.tx(), &key)?;
    if kind != BlockKind::Row {
        return Err(invalid(format!(
            "{} is not a table row. `row` takes the ref of a row, such as r17.",
            op.r#ref
        )));
    }
    let mut done = Done::naming(&[&key]);
    match op.action {
        RowAction::Delete => {
            if op.cells.is_some() || op.place.is_some() || op.r#as.is_some() {
                return Err(invalid(
                    "`cells`, `place` and `as` are for a row that is inserted.",
                ));
            }
            done.effects.push(c.delete_block(&key)?);
        }
        RowAction::Insert => {
            // Each cell's paragraphs: a text is one paragraph, and a list is its paragraphs with their styles (issue #35).
            let mut cells: Vec<Vec<NewParagraph>> = Vec::new();
            // The name of each new paragraph, in the order the row makes them: an empty list makes one paragraph.
            let mut para_names: Vec<Option<String>> = Vec::new();
            for cell in op.cells.as_deref().unwrap_or_default() {
                let mut paragraphs = Vec::new();
                let listed = cell.paragraphs();
                if listed.is_empty() {
                    para_names.push(None);
                }
                for p in listed {
                    para_names.push(p.name.clone());
                    let style = match &p.style {
                        Some(typed) => Some(style_id(c.tx(), typed)?),
                        None => None,
                    };
                    let text =
                        follow_quotes(c.tx(), cx, &key, ("", &p.text, None), &mut done.warnings);
                    paragraphs.push(NewParagraph {
                        text,
                        props: PropEdit::default(),
                        style,
                    });
                }
                cells.push(paragraphs);
            }
            let place = place_of(op.place.unwrap_or(ApiPlace::After));
            let effect = c.insert_row_paragraphs(&key, place, &cells)?;
            // The row comes first among the new blocks, then the paragraphs of its cells in order (decision 0030).
            if let (Some(name), Some(row)) = (&op.r#as, effect.new_blocks.first()) {
                done.named.push((name.clone(), row.clone()));
            }
            for (name, made) in para_names.iter().zip(effect.new_blocks.iter().skip(1)) {
                if let Some(name) = name {
                    done.named.push((name.clone(), made.clone()));
                }
            }
            done.effects.push(effect);
        }
    }
    Ok(done)
}
