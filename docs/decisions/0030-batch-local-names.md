# 0030. Batch-local names for the blocks a batch creates

- **Date:** 2026-11-30
- **Status:** accepted on 2026-11-30 for a release after 0.9.6. Not built yet.

## Context

Issue #36: a batch is written blind (design `document-and-ops.md` rule 3, `refs-and-state.md` 3.3). No operation can name a
block that an earlier operation of the same batch created, and a ref written for the new block names whatever block has
that ref in the input. So structured content costs several calls with a view between them: paragraphs that each need their
own formatting, both halves of a split, the paragraphs of a new row's cells. Each call reads, validates and writes the whole
package. The blind rule is right for input refs: it stops an old ref from hitting another block. A name the batch defines
for itself does not reopen that. This adds fields to the batch format, which is public interface.

## Options considered

| Option | Strength | Weakness |
|---|---|---|
| 1. Names declared on the operations that create blocks, used by later operations with a sigil that no ref can have | One call for structured content; a name is bound to the block, so later inserts and splits do not move it | New fields on four operations, and rules for scope, removal and the receipt |
| 2. Positional refs for new blocks, such as "the second block added by operation 3" | No declaration | Breaks as soon as an earlier operation adds another block; hard to read |
| 3. Keep batches blind and recommend a second call | Nothing to build | The issue stands; #35 removed one case and the rest remain |

## Decision

Option 1.

- **Declaring a name.** A paragraph object of `insert`'s `paragraphs`, and of a `row` cell's paragraph list (decision
  [0027](0027-paragraphs-in-a-new-rows-cells.md)), takes `as`: `{"text": "Intro.", "as": "intro"}`. `split` takes `as`
  for the new paragraph it makes, and `row` with `action: insert` takes `as` for the new row. A name is a lowercase letter
  then lowercase letters, digits, `-` and `_`, at most 64 characters, and it is unique in the batch.
- **Using a name.** A later operation writes `$intro` wherever it writes a ref of a block: `ref`, `to` and `second`. A
  scope entry is not one of them (below). `$` is not in the ref grammar (`[ptr][1-9][0-9]*`), so a name never reads as a ref, in JSON or
  block text. A name used before the operation that declares it, or never declared, is `invalid_payload` when the batch is
  parsed, naming the operation and the name.
- **What a name is bound to.** The element the declaring operation created, as `Applied::new_blocks` records it, not a
  position. Later inserts and splits do not move it. For a split, the paragraph that keeps the input ref is the one with
  the text before the cut, and the named one is the new paragraph: at offset 0, the empty one before it, as the `split`
  reference says. A named block that a later operation removes or merges away makes a later use of the name
  `stale_ref`, as a retired ref does, and a merge whose survivor is the named block keeps the name.
- **Scope.** A named block is in scope because the operation that created it was admitted: the guard already allows new
  blocks (`document-and-ops.md` 3.3), and a target given by name is checked as a new block, not against the scope. An
  `accept` or `reject` in the batch takes the revisions on named blocks as it takes those on any block the batch created
  (#29). A name in `--scope` is refused: the scope is resolved before the batch runs, against the input.
- **Empty paragraphs.** A named paragraph may be empty, leading, trailing, interior or consecutive, as any new paragraph may.
- **The receipt.** Each operation's result lists the names it declared with the refs they got, as `names: {"intro": "p57"}`
  (empty for a dry run, which issues no ref, where the text shows `new:` with the name). On a .docx whose written file
  numbers its blocks again, the names are listed without refs, as `added` is (#38).
- **Not included.** `Edit::files` has no names: an edit of files describes the result, not steps. Names do not outlive the
  batch.

## Consequences

- A batch without `as` or `$` means what it means today, and the blind rule for input refs stands.
- The operations table, both parsers, the JSON schema and the TypeScript types gain `as` and the `$name` ref form; the
  reference and the skill teach them.
- Tests: formatting each of several inserted paragraphs separately in one batch; naming both halves of a split at offset 0,
  in the middle and at the end; the paragraphs of a new row's cells; a name used before it is declared, declared twice,
  used after its block was deleted, and in a scope, each refused; the receipt's `names`; and a scope that admits named
  blocks and refuses an unrelated input block.
