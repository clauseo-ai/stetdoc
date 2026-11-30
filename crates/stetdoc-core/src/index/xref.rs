//! What a new cross-reference shows: the result Word would compute for a `REF` field to a paragraph, and the part of the
//! paragraph its bookmark spans (decision 0025).
//!
//! A paragraph that Word numbers is cited by its number, read from `StoryNumbers` in `Final`: `\r` in relative context, `\w` in
//! full context and `\n` with none, each without trailing periods, as Word shows them. A number in Word's sense is a list
//! number, so a paragraph whose label the author typed is cited by a bookmark around the typed label and a field that shows
//! the bookmarked text: Word keeps that up to date as it keeps any `REF`, and a number switch would give nothing there.

use crate::api::error::{ErrorCode, StetError};
use crate::api::op::XrefShow;
use crate::api::view::Mode;
use crate::numbering::StoryNumbers;
use crate::state::PartsView;
use crate::wordml::{BlockKey, NodeId};
use std::ops::Range;

/// A cross-reference to a paragraph, planned: what its bookmark spans, its number switch and the result to store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct XrefPlan {
    /// The characters of the target's Final text that the bookmark spans: all of them, or a typed label.
    pub span: Range<usize>,
    /// The number switch, `\r`, `\w` or `\n`, if the field shows a number of Word's.
    pub switch: Option<&'static str>,
    /// The result, as Word would show it.
    pub result: String,
}

/// The characters of the text model that stand for an atom (a drawing, a note reference, a field's displayed value), which a
/// field's stored result does not hold.
fn is_atom(c: char) -> bool {
    matches!(c, '\u{1}'..='\u{6}' | '\u{c}' | '\u{e}')
}

fn invalid(message: impl Into<String>) -> StetError {
    StetError::new(ErrorCode::InvalidPayload, message)
}

impl PartsView<'_> {
    /// Plans a cross-reference from the paragraph `citing` to the paragraph `target`, whose Final text is `text` and which the
    /// batch calls `name`. A number for a paragraph with no clause number is `invalid_payload`, as is one with no text to show.
    pub(crate) fn xref(
        &self,
        citing: &BlockKey,
        target: &BlockKey,
        (name, text): (&str, &str),
        show: XrefShow,
    ) -> Result<XrefPlan, StetError> {
        let len = text.chars().count();
        if show == XrefShow::Text {
            let result: String = text.chars().filter(|c| !is_atom(*c)).collect();
            if result.trim().is_empty() {
                return Err(invalid(format!(
                    "{name} has no text, so a cross-reference to its text would show nothing."
                ))
                .with_next("Cite a paragraph that has text, or a numbered one by its number."));
            }
            return Ok(XrefPlan {
                span: 0..len,
                switch: None,
                result,
            });
        }
        let part = self.id(target.part()).ok_or_else(|| {
            StetError::new(
                ErrorCode::Internal,
                "internal: a block's part is not in the document",
            )
        })?;
        let numbers = self.numbers(part, Mode::Final)?;
        let node = target.node();
        if numbers.clause_number(node).is_some() {
            let (switch, result) = match show {
                XrefShow::Number => (
                    "\\r",
                    numbers.relative(node, self.context_item(&numbers, citing, target)?),
                ),
                XrefShow::NumberFullContext => {
                    ("\\w", numbers.full_context(node).map(str::to_string))
                }
                XrefShow::NumberNoContext | XrefShow::Text => (
                    "\\n",
                    numbers
                        .clause_number(node)
                        .map(|n| n.trim_end_matches(['.', ' ', '\t']).to_string()),
                ),
            };
            let result = result.unwrap_or_default();
            if !result.is_empty() {
                return Ok(XrefPlan {
                    span: 0..len,
                    switch: Some(switch),
                    result,
                });
            }
        }
        self.typed_xref((name, text), target, show)
    }

    /// The list item that stands for the citing place in the target's list, for `\r`: the citing paragraph or the nearest item
    /// of the target's list before it, in the target's story. `None` from another story or before the list starts.
    fn context_item(
        &self,
        numbers: &StoryNumbers,
        citing: &BlockKey,
        target: &BlockKey,
    ) -> Result<Option<NodeId>, StetError> {
        if citing.part() != target.part() {
            return Ok(None);
        }
        let Some(list) = numbers.item(target.node()).map(|i| i.list) else {
            return Ok(None);
        };
        let Some(part) = self.id(citing.part()) else {
            return Ok(None);
        };
        let story = self.story(part)?;
        let Some(at) = story.index_of(citing.node()) else {
            return Ok(None);
        };
        Ok(story
            .blocks()
            .iter()
            .take(at + 1)
            .rev()
            .map(|e| e.node)
            .find(|n| numbers.item(*n).is_some_and(|i| i.list == list)))
    }

    /// A number for a paragraph that Word does not number: its typed label, as the text of a bookmark around it.
    fn typed_xref(
        &self,
        (name, text): (&str, &str),
        target: &BlockKey,
        show: XrefShow,
    ) -> Result<XrefPlan, StetError> {
        let index = self.doc_index()?;
        let typed = index
            .clause_of(target)
            .filter(|c| c.source == super::Source::Typed);
        let Some(clause) = typed else {
            return Err(invalid(format!(
                "{name} has no clause number: Word does not number it, and it does not start with a typed label such as 4.2 or (a)."
            ))
            .with_next("Cite a numbered paragraph, or show the target's text with `show` `text`."));
        };
        if show == XrefShow::NumberFullContext
            && super::labels::normalize(&clause.full) != super::labels::normalize(&clause.label)
        {
            return Err(invalid(format!(
                "the label {} of {name} is typed, so a cross-reference can show only that text, and not its full label {}.",
                clause.label, clause.full
            ))
            .with_next(format!(
                "Use `show` `number` to show {}, or type the full label.",
                clause.label
            )));
        }
        let Some(byte) = text.find(clause.label.as_str()) else {
            return Err(invalid(format!(
                "the typed label {} of {name} is not written that way in its text, so no bookmark can hold it.",
                clause.label
            ))
            .with_next("Show the target's text with `show` `text`, or type the number."));
        };
        let start = text.get(..byte).map_or(0, |t| t.chars().count());
        let end = start + clause.label.chars().count();
        Ok(XrefPlan {
            span: start..end,
            switch: None,
            result: clause.label.clone(),
        })
    }
}
