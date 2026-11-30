//! `insert_field`: a complex field in place of a range of a paragraph's text (decision 0025).
//!
//! The field is the new text of one piece of a replacement, so it is placed as new text is: by the same checks (read-only
//! regions, another author's change, a field's result), at the same place after what the range deleted, formatted from the
//! same source, and in a `w:ins` of the stamp when tracked. Its five runs are Word's: the begin, the instruction, the
//! separator, the result and the end, each with the formatting the new text would have.

use super::compiler::Compiler;
use super::errors::{internal, invalid};
use super::gap::Boundary;
use super::insert_run::check_new_text;
use super::names::wns;
use super::outcome::Effect;
use super::text::{Piece, check_carriable, final_starts};
use super::tree_ops::{create_w, ensure_preserve, insert, next_sibling_of, parent_of, set_w_attr};
use crate::api::error::StetError;
use crate::wordml::{BlockKey, Mode, NodeId};
use std::ops::Range;
use std::sync::Arc;

impl Compiler<'_, '_> {
    /// Replaces the characters `range` of the paragraph's `Final` text with a complex field whose instruction is `instr` and
    /// whose stored result is `result`. An empty range inserts the field and deletes nothing. A refused call has changed
    /// nothing.
    pub(crate) fn insert_field(
        &mut self,
        block: &BlockKey,
        range: Range<usize>,
        instr: &str,
        result: &str,
    ) -> Result<Effect, StetError> {
        self.begin();
        match self.insert_field_inner(block, range, instr, result) {
            Ok(()) => Ok(self.end()),
            Err(e) => {
                self.fx = Effect::default();
                Err(e)
            }
        }
    }

    fn insert_field_inner(
        &mut self,
        block: &BlockKey,
        range: Range<usize>,
        instr: &str,
        result: &str,
    ) -> Result<(), StetError> {
        if result.is_empty() || instr.trim().is_empty() {
            return Err(internal("a field needs an instruction and a result"));
        }
        if instr.contains(['\t', '\n']) {
            return Err(invalid("a field's instruction is one line"));
        }
        let p = self.paragraph(block)?;
        self.check_not_wrapped_away(&p)?;
        let len = p.map.len(Mode::Final);
        if range.start > range.end || range.end > len {
            return Err(invalid(format!(
                "the range {}..{} is outside the paragraph, which has {len} characters",
                range.start, range.end
            )));
        }
        self.check_editable(&p)?;
        check_carriable(result)?;
        check_carriable(instr)?;
        check_new_text(result)?;
        check_new_text(instr)?;
        let piece = Piece {
            start: range.start,
            end: range.end,
            with: result.to_string(),
            instr: Some(instr.to_string()),
        };
        self.preflight(&p, &piece)?;
        let starts = final_starts(&p.map);
        self.apply_piece(&p, &starts, &piece, &range)?;
        self.unwrap_emptied_links(&p)?;
        self.touch(block);
        Ok(())
    }

    /// Puts the runs of a complex field at a settled boundary, as `apply_piece` puts a run of new text: the first goes where
    /// the run would, in a `w:ins` when tracked, and the others follow it. `format` is the `w:rPr` to copy and whether it is a
    /// paragraph mark's.
    pub(super) fn place_field(
        &mut self,
        part: &Arc<str>,
        boundary: Boundary,
        (format, from_mark): (Option<NodeId>, bool),
        instr: &str,
        result: &str,
    ) -> Result<(), StetError> {
        let run = |c: &mut Self, text: &str| {
            if from_mark {
                c.build_mark_run(part, text, format)
            } else {
                c.build_run(part, text, format)
            }
        };
        let begin = run(self, "")?;
        let code = run(self, "")?;
        let separate = run(self, "")?;
        let shown = run(self, result)?;
        let end = run(self, "")?;
        let wns_uri = wns(self.tree_ro(part)?);
        {
            let tree = self.tx.part_mut(part)?;
            for (r, kind) in [(begin, "begin"), (separate, "separate"), (end, "end")] {
                let el = create_w(tree, &wns_uri, "fldChar")?;
                set_w_attr(tree, el, &wns_uri, "fldCharType", kind)?;
                tree.edit().append_child(r, el)?;
            }
            let el = create_w(tree, &wns_uri, "instrText")?;
            let text = tree.edit().create_text(instr)?;
            tree.edit().append_child(el, text)?;
            tree.edit().append_child(code, el)?;
            ensure_preserve(tree, el)?;
        }
        self.place_run(part, boundary, begin)?;
        let mut previous = begin;
        for r in [code, separate, shown, end] {
            let tree = self.tx.part_mut(part)?;
            let parent =
                parent_of(tree, previous).ok_or_else(|| internal("a placed run has no parent"))?;
            let next = next_sibling_of(tree, previous);
            insert(tree, parent, next, r)?;
            previous = r;
        }
        Ok(())
    }
}
