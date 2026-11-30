# 0028. The formatting of inserted text after a paragraph whose mark is empty

- **Date:** 2026-11-30
- **Status:** accepted on 2026-11-30, for 0.9.6.

## Context

Issue #33: a paragraph that `insert` writes copies the properties of the paragraph it is modelled on, and its text takes
the run properties of that paragraph's mark (`w:pPr/w:rPr`), by the copy rule of `revisions.md` 3.2.1. That is what Word
types with after Enter when the mark carries the paragraph's formatting. Documents that tools other than Word write often
leave the mark empty and format every run: there the new text came out plain, while Word, after Enter at the end of such a
paragraph, types with the formatting of the text before the cursor. No public item changes, but what an existing batch
writes does, so this records it.

## Options considered

| Option | Strength | Weakness |
|---|---|---|
| 1. After a paragraph whose mark has no run properties, the text takes the run properties of its last run of text | What Word types after Enter there; one call where two were needed (insert, then `format`, which cannot name the new paragraph in the same batch) | A rule with an exception, and an existing batch writes formatted text where it wrote plain |
| 2. Keep the mark's rule and document it | No change in output | The common case of a tool-written document needs a second call |
| 3. Always take the last run's properties | One rule | Changes the result where the mark has properties and Word follows it, such as a bold lead-in followed by plain text |

## Decision

Option 1, for `insert` with `place: after` a paragraph. The mark counts as empty when its `w:rPr` holds nothing but
change-tracking elements. The last run of text is the last run that holds text, a tab or a symbol and is not in a deletion or
the source of a move, outside a nested paragraph such as a text box's. Its `w:rPr` is copied by the copy rule, without hidden
text. Each next paragraph of the list is modelled on the one before it and takes the same. `ops::insert` reads the format
before the insertion (`Compiler::end_format`) and writes it on the new runs after (`Compiler::apply_end_format`).

## Consequences

- After a paragraph whose mark has run properties, and before a paragraph, the output is what 0.9.5 wrote.
- After a paragraph whose mark is empty and whose last run is formatted, a batch written for 0.9.5 now writes formatted
  text. The CHANGELOG says so under Changed.
- Tracked, the formatting is part of the inserted run, so rejecting the insertion gives the source back.
