//! Batch-local names for the blocks a batch creates (decision 0030, issue #36).
//!
//! An operation that creates blocks may name them with `as`: a paragraph object of `insert` and of a new row's cell, the new
//! paragraph of a `split`, and a new row. A later operation of the same batch names such a block as `$name` wherever it names a
//! block (`ref`, `to`, `second`). A name is bound to the element its operation created, not to a position, so later inserts and
//! splits do not move it, and a name whose block a later operation removed is `stale_ref`. The batch check refuses a name used
//! before it is declared, declared twice or badly spelt; a scope cannot hold one, since it is resolved against the input.

use crate::api::error::{ErrorCode, StetError};
use crate::api::op::{NewCell, Op};
use crate::refs::BaseToken;
use crate::state::Tx;
use crate::wordml::BlockKey;

fn invalid(message: impl Into<String>) -> StetError {
    StetError::new(ErrorCode::InvalidPayload, message)
}

/// The longest name.
const MAX_NAME: usize = 64;

/// What a ref of an operation is read against: the batch's base token, and the names that the batch's earlier operations gave
/// the blocks they created.
pub(super) struct Refs<'a> {
    /// The base token the batch names.
    pub base: &'a BaseToken,
    /// Each name and the block it is bound to, in the order they were declared.
    pub names: &'a [(String, BlockKey)],
}

/// True when a ref field holds a name, `$name`, and not a ref.
pub(super) fn is_name(text: &str) -> bool {
    text.trim_start().starts_with('$')
}

/// Checks the spelling of a name: a lowercase letter, then lowercase letters, digits, `-` and `_`, at most 64 characters.
pub(super) fn spelling(name: &str) -> Result<(), StetError> {
    let ok = name.len() <= MAX_NAME
        && name.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if ok {
        Ok(())
    } else {
        Err(invalid(format!(
            "`{name}` is not a name: a name is a lowercase letter, then lowercase letters, digits, `-` and `_`, at most \
             {MAX_NAME} characters, written in `as` without the `$` that a later operation puts before it."
        )))
    }
}

/// The names an operation uses in its ref fields, without the `$`.
fn used(op: &Op) -> Vec<&str> {
    let fields: Vec<Option<&String>> = match op {
        Op::Replace(o) => vec![Some(&o.r#ref)],
        Op::Insert(o) => vec![Some(&o.r#ref)],
        Op::Delete(o) => vec![Some(&o.r#ref), o.to.as_ref()],
        Op::Split(o) => vec![Some(&o.r#ref)],
        Op::Merge(o) => vec![Some(&o.r#ref), o.second.as_ref()],
        Op::Format(o) => vec![Some(&o.r#ref)],
        Op::Paragraph(o) => vec![Some(&o.r#ref)],
        Op::Style(o) => vec![Some(&o.r#ref)],
        Op::List(o) => vec![Some(&o.r#ref)],
        Op::Set(o) => vec![o.r#ref.as_ref()],
        Op::Row(o) => vec![Some(&o.r#ref)],
        Op::Xref(o) => vec![Some(&o.r#ref), Some(&o.to)],
        Op::Comment(o) => vec![Some(&o.r#ref)],
        Op::Reply(_)
        | Op::Resolve(_)
        | Op::EditComment(_)
        | Op::DeleteComment(_)
        | Op::DeleteNote(_)
        | Op::Accept(_)
        | Op::Reject(_) => Vec::new(),
    };
    fields
        .into_iter()
        .flatten()
        .filter_map(|t| t.trim().strip_prefix('$'))
        .collect()
}

/// The names an operation declares, in the order of the blocks it creates.
pub(super) fn declared(op: &Op) -> Vec<&str> {
    match op {
        Op::Insert(o) => o
            .paragraphs
            .iter()
            .filter_map(|p| p.name.as_deref())
            .collect(),
        Op::Split(o) => o.r#as.as_deref().into_iter().collect(),
        Op::Row(o) => {
            let mut out: Vec<&str> = o.r#as.as_deref().into_iter().collect();
            for cell in o.cells.iter().flatten() {
                if let NewCell::Paragraphs(list) = cell {
                    out.extend(list.iter().filter_map(|p| p.name.as_deref()));
                }
            }
            out
        }
        _ => Vec::new(),
    }
}

/// Refuses a name that is badly spelt, declared twice, or used before the operation that declares it.
pub(super) fn check(ops: &[Op]) -> Result<(), StetError> {
    let mut known: Vec<&str> = Vec::new();
    for (index, op) in ops.iter().enumerate() {
        for name in used(op) {
            if !known.contains(&name) {
                return Err(invalid(format!(
                    "`${name}` names no block: no earlier operation of the batch declared `{name}` with `as`."
                ))
                .with_next("Declare the name with `as` on the operation that creates the block, before the operation that uses it.")
                .at_op(index));
            }
        }
        for name in declared(op) {
            spelling(name).map_err(|e| e.at_op(index))?;
            if known.contains(&name) {
                return Err(invalid(format!(
                    "the name `{name}` is declared twice in the batch: a name names one block."
                ))
                .at_op(index));
            }
            known.push(name);
        }
    }
    Ok(())
}

/// The block a ref field names: a ref of the input, read against the base token, or a name of the batch.
pub(super) fn block(tx: &Tx<'_>, refs: &Refs<'_>, text: &str) -> Result<BlockKey, StetError> {
    let Some(name) = text.trim().strip_prefix('$') else {
        return tx.resolve(crate::refs::Claim::Base(refs.base), text);
    };
    let key = refs
        .names
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, k)| k.clone())
        .ok_or_else(|| {
            invalid(format!(
                "`${name}` names no block: no earlier operation of the batch declared it."
            ))
        })?;
    let view = tx.parts();
    let present = view
        .id(key.part())
        .and_then(|part| view.story(part).ok())
        .is_some_and(|story| story.index_of(key.node()).is_some());
    if !present {
        return Err(StetError::new(
            ErrorCode::StaleRef,
            format!(
                "`${name}` named a block that an earlier operation of the batch removed or joined into another."
            ),
        )
        .with_next("Name the block that took its place, or leave that operation out."));
    }
    Ok(key)
}
