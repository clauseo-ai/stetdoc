//! `xref`: a cross-reference to a paragraph, as Word inserts one (decision 0025).
//!
//! The field is a `REF` to a hidden `_Ref` bookmark around the target's content, or around its typed label, with the number
//! switch the `show` asks for and `\h` when it is a link. The result it stores is the one Word would compute
//! (`PartsView::xref`), so the text reads right before anyone updates fields. A `_Ref` bookmark that already spans exactly
//! that text is used, as Word uses it; otherwise one is added with the next annotation id and a name made from the target, so
//! that the same batch on the same document gives the same name. A bookmark is not a revision, in Word either, so it is
//! added untracked whatever the edit is (`place_markers`). The field is new text of the citing paragraph, written through
//! `insert_field`: tracked, untracked or as manual markup, with the read-only rules of `replace`.
//!
//! For the scope guard the operation names the citing paragraph, and the target too when it adds a bookmark there.

use super::context::{Context, Done};
use super::manual;
use super::props::w_ns;
use super::target::{self, warning};
use crate::api::error::{ErrorCode, StetError};
use crate::api::op::XrefOp;
use crate::api::view::{Mode, WarningCode};
use crate::refs::BaseToken;
use crate::revisions::compiler::Compiler;
use crate::revisions::types::{MarkerSpec, PropElement};
use crate::state::Tx;
use crate::wordml::{BlockKey, BlockKind, MARK_DELETED, StoryKind};
use std::collections::HashSet;
use std::ops::Range;

fn invalid(message: impl Into<String>) -> StetError {
    StetError::new(ErrorCode::InvalidPayload, message)
}

/// `xref`: a `REF` field to the paragraph `to`, in place of `find` or at `at` in `ref`. `to` is the target.
pub(super) fn xref(
    c: &mut Compiler<'_, '_>,
    cx: &Context<'_>,
    base: &BaseToken,
    op: &XrefOp,
) -> Result<Done, StetError> {
    let citing = target::block(c.tx(), base, &op.r#ref)?;
    let para = target::paragraph(c.tx(), &citing, &op.r#ref)?;
    let to = target::block(c.tx(), base, &op.to)?;
    let tpara = target_paragraph(c.tx(), &to, &citing, op)?;
    let mut done = Done::naming(&[&citing]);
    let range = match (&op.find, op.at) {
        (Some(find), None) => {
            let found = target::find(&para, &op.r#ref, find, op.occurrence, c.tx())?;
            if found.loose {
                done.warnings.push(warning(
                    WarningCode::FindMatchedLoosely,
                    c.tx(),
                    Some(&citing),
                    "`find` matched only after curly and straight quotes were treated as equal.",
                ));
            }
            found.range
        }
        (None, Some(at)) if op.occurrence.is_none() => {
            let at = target::offset(&para, &op.r#ref, at, cx.unit)?;
            at..at
        }
        (None, Some(_)) => {
            return Err(invalid(
                "`occurrence` goes with `find`, and `xref` here has `at`.",
            ));
        }
        _ => {
            return Err(invalid(
                "`xref` takes exactly one of `find` (the text the cross-reference replaces) and `at` (an offset).",
            ));
        }
    };
    let plan = c.tx().parts().xref(
        &citing,
        &to,
        (&op.to, &tpara.text),
        op.show.unwrap_or_default(),
    )?;
    let existing = existing_bookmark(c.tx(), &to, &tpara.map, plan.span.clone())?;
    let name = match &existing {
        Some(name) => name.clone(),
        None => new_name(c.tx(), &to, &tpara.text)?,
    };
    let mut instr = format!(" REF {name}");
    if let Some(switch) = plan.switch {
        instr.push(' ');
        instr.push_str(switch);
    }
    if op.link.unwrap_or(true) {
        instr.push_str(" \\h");
    }
    instr.push(' ');
    let effects = manual::field(
        c,
        cx,
        &citing,
        range,
        (&instr, &plan.result),
        &mut done.marked,
    )?;
    done.effects.extend(effects);
    if existing.is_none() {
        let w = w_ns(c.tx(), &to)?;
        let id = c.parts_mut().next_annotation_id()?.to_string();
        let spec = MarkerSpec {
            start: element(&w, "bookmarkStart", &[("id", &id), ("name", &name)]),
            end: element(&w, "bookmarkEnd", &[("id", &id)]),
            reference: None,
        };
        done.effects.push(c.place_markers(&to, plan.span, &spec)?);
        done.targets.push(to);
    }
    Ok(done)
}

fn element(ns: &str, local: &str, attrs: &[(&str, &str)]) -> PropElement {
    PropElement {
        ns: ns.to_owned(),
        local: local.to_owned(),
        attrs: attrs
            .iter()
            .map(|(l, v)| (ns.to_owned(), (*l).to_owned(), (*v).to_owned()))
            .collect(),
        children: Vec::new(),
    }
}

/// The target, read as a paragraph of the body that is there in Final and is not the citing paragraph.
fn target_paragraph(
    tx: &Tx<'_>,
    to: &BlockKey,
    citing: &BlockKey,
    op: &XrefOp,
) -> Result<target::Para, StetError> {
    let name = &op.to;
    let (kind, index) = target::kind_of(tx, to)?;
    let what = match kind {
        BlockKind::Paragraph => None,
        BlockKind::Table => Some("a table"),
        BlockKind::Row => Some("a table row"),
    };
    if let Some(what) = what {
        return Err(StetError::new(
            ErrorCode::CrossBlock,
            format!("{name} is {what}, and a cross-reference points at a paragraph."),
        )
        .with_next("Name a paragraph, such as the heading of the table or a paragraph in one of its cells."));
    }
    let story = target::story_of(tx, to);
    if story != Some(StoryKind::Body) {
        let label = story.map_or("another story", target::story_label);
        return Err(invalid(format!(
            "{name} is in the {label}, and a cross-reference points at a paragraph of the body, as Word's do."
        ))
        .with_next("Cite a paragraph of the body."));
    }
    let para = target::paragraph(tx, to, name)?;
    if to == citing {
        return Err(invalid(format!(
            "{name} cannot cite itself: the field would sit inside the bookmark it names."
        ))
        .with_next("Cite another paragraph, or type the text."));
    }
    let deleted = {
        let view = tx.parts();
        view.id(to.part())
            .and_then(|part| view.story(part).ok())
            .and_then(|story| story.blocks().get(index).map(|e| e.has(MARK_DELETED)))
            .unwrap_or(false)
    };
    if deleted && para.len == 0 {
        return Err(StetError::new(
            ErrorCode::ReadonlyRegion,
            format!("{name} is deleted by a tracked change, so a cross-reference to it would point at nothing once the change is accepted."),
        )
        .with_next("If an earlier operation of this batch deletes it, leave that operation out; if another author's tracked change deletes it, reject that change first. Or cite another paragraph."));
    }
    Ok(para)
}

/// The name of a `_Ref` bookmark that spans exactly `span` of the target's Final text, in the target, if there is one.
fn existing_bookmark(
    tx: &Tx<'_>,
    to: &BlockKey,
    map: &crate::wordml::TextMap,
    span: Range<usize>,
) -> Result<Option<String>, StetError> {
    let view = tx.parts();
    let Some(part) = view.id(to.part()) else {
        return Ok(None);
    };
    let story = view.story(part)?;
    let tree = view.tree(part)?;
    let node = to.node();
    for b in story.anchors(tree).bookmarks {
        let (Some(start), Some(end)) = (b.start, b.end) else {
            continue;
        };
        if !b.name.starts_with("_Ref")
            || start.paragraph != Some(node)
            || end.paragraph != Some(node)
        {
            continue;
        }
        let from = map.offset_of(Mode::Final, start.node, 0);
        let until = map.offset_of(Mode::Final, end.node, 0);
        if from == Some(span.start) && until == Some(span.end) {
            return Ok(Some(b.name));
        }
    }
    Ok(None)
}

/// A new `_Ref` name: nine digits from a hash of the target's part, place and text, and the next number up while the name is
/// taken. Word compares bookmark names without case, and so does this.
fn new_name(tx: &Tx<'_>, to: &BlockKey, text: &str) -> Result<String, StetError> {
    let view = tx.parts();
    let mut taken: HashSet<String> = HashSet::new();
    for spec in &view.story_specs()?.0 {
        let Some(part) = view.id(&spec.part) else {
            continue;
        };
        let story = view.story(part)?;
        let tree = view.tree(part)?;
        taken.extend(
            story
                .anchors(tree)
                .bookmarks
                .into_iter()
                .map(|b| b.name.to_lowercase()),
        );
    }
    let place = view
        .id(to.part())
        .and_then(|part| view.story(part).ok())
        .and_then(|story| story.index_of(to.node()))
        .unwrap_or(0);
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in to
        .part()
        .bytes()
        .chain(place.to_le_bytes())
        .chain(text.bytes())
    {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let mut n = 100_000_000 + hash % 900_000_000;
    loop {
        let name = format!("_Ref{n}");
        if !taken.contains(&name.to_lowercase()) {
            return Ok(name);
        }
        n = if n >= 999_999_999 { 100_000_000 } else { n + 1 };
    }
}
