# 0027. Paragraphs in a new row's cells: a `cells` entry may be a list of paragraphs

- **Date:** 2026-11-30
- **Status:** accepted on 2026-11-30, for 0.9.6.

## Context

Issue #35: a `row` insert's `cells` gave each cell one text, and a newline in it is a line break, so a cell of a new row held
one paragraph. A cell with two paragraphs took two calls: insert the row, view the result, then `insert` paragraphs after the
new cell's paragraph by its ref, since a batch cannot name a block it created. `RowOp::cells` is public interface, and its
JSON schema and TypeScript type change, so this records it.

## Options considered

| Option | Strength | Weakness |
|---|---|---|
| 1. A `cells` entry is a text or a list of paragraphs, in the shape `insert`'s `paragraphs` takes | One call, the shape callers already write for `insert`, styles per paragraph, and a bare string keeps its meaning | A field whose entries have two shapes; block text can write only the text shape |
| 2. A newline in a cell's text starts a new paragraph | No new shape | Changes what an existing batch means: a line break becomes a paragraph |
| 3. Batch-local names for created blocks, so a later `insert` reaches the new cell (issue #36) | Solves more than cells | A larger change with its own record still to write; it is not in 0.9.6 |

## Decision

Option 1. `RowOp::cells` is a `Vec<NewCell>`, an untagged enum of `Text(String)` and `Paragraphs(Vec<NewParagraph>)`, and
`NewCell` is re-exported from the crate root. A text is one paragraph, as before. A list gives the cell's paragraphs in order,
each modelled on the anchor row's paragraph in that column, with its style when one is named, written directly since the
paragraph is the edit's own; an empty list is one empty paragraph. A cell that continues a merge refuses any text in any of
its paragraphs, as it refused a text. `Compiler::insert_row_paragraphs` takes the paragraphs, and `insert_row` keeps its
signature for a text per cell.

## Consequences

- A batch written for 0.9.5 means the same.
- The receipt's `added_count` counts the row and every new paragraph.
- Block text writes a cell as one line, the text shape. A list of paragraphs is JSON only.
