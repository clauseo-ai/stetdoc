# 0025. An operation inserts a cross-reference: a REF field to a paragraph

- **Date:** 2026-11-30
- **Status:** accepted on 2026-11-30. Word opened the tracked and the untracked output with no repair and showed the stored
  results. Word's AppleScript does not update `REF` fields on this machine (it updates a `DATE` field and leaves every `REF`
  as it is, Word's own included), so the rule for `\r` below is not yet compared with Word's own update.

## Context

A user moving their own document writer to stetdoc said that stetdoc cannot write cross-references. stetdoc reads `REF`
fields and typed mentions such as "clause 4.2", resolves them, answers `lookup` and warns about drift in receipts
([0015](0015-cross-reference-drift.md)), but a field code is read-only and no operation makes a field. An agent that writes
"see clause 4.2" can only type the number, which goes stale when the clauses are renumbered. The change adds an `Op`
variant, which is public interface, so this records it.

## Options considered

What the operation writes for a reference to a paragraph.

| Option | Strength | Weakness |
|---|---|---|
| 1. A `REF` field to a hidden `_Ref` bookmark around the target, as Word's Cross-reference dialog inserts it | Word keeps it up to date, and stetdoc's reference graph already reads it | Needs a bookmark in the target, which is not a revision |
| 2. A `HYPERLINK \l` field or an internal link to a bookmark, with the number typed as its text | A link, and no number switch to get right | The text is still typed, so it goes stale as typed text does |
| 3. Leave fields read-only and keep typed references | Nothing to build | The user's request stands, and drift warnings stay the only defence |

What the reject-all law makes of the bookmark that a tracked `xref` leaves.

| Option | Strength | Weakness |
|---|---|---|
| A. Reversible: the law's comparison does not see a hidden bookmark that nothing names | It is what Word does: its own tracked cross-reference adds the bookmark untracked and Reject All leaves it | The package is not byte for byte what it was |
| B. Not reversible in `op_spec` | Nothing to argue | A reference that rejecting takes back whole, text and field, would be listed with `accept` and the comment operations, and the random laws would stop checking that its reject restores the text |

## Decision

Option 1, and option A.

- **The operation.** `xref` takes `ref` (the citing paragraph), `to` (the paragraph cited), exactly one of `find`
  (with `occurrence`), whose text the field replaces, and `at`, an offset where it goes with nothing deleted, then `show`
  and `link`. The target is `to` and not `target`, because one field name has one kind in every operation (the MCP tool
  merges them into one schema), `set` already has `target` as a choice, and `delete` has `to` as a ref. `find` is the main use: it turns a typed "4.2" into a live reference. The names of `show` are those of Word's
  dialog: `number` (the default, "Paragraph number", `\r`), `number-full-context` (`\w`), `number-no-context` (`\n`) and
  `text` ("Paragraph text", no number switch). `link` (true by default) adds `\h`, as Word does by default. The field is
  ` REF _Ref… \r \h `, written as Word writes it: begin, instruction, separator, result and end, each a run.
- **Through the compiler.** The field is new text of the citing paragraph: `Compiler::insert_field` builds it as one piece
  of a replacement, so it passes every check `replace` passes (a field's result, a locked control, another author's
  change, a deleted paragraph), goes after what the range deleted, takes the formatting new text would take there, and is
  one `w:ins` of the batch's stamp when tracked. `--no-track` writes it plain. With manual markup the typed text stays,
  struck through, and the field follows it, underlined.
- **The bookmark.** A `_Ref` bookmark that already spans exactly the target's content is used, as Word uses it, and the
  target is left alone. Otherwise one is added with the next annotation id and a name `_Ref` and nine digits, made from a
  hash of the target's part, place and text and then the next free number, so that one batch on one document always gives
  the same name, and no clock or random number is needed. It spans the content after the paragraph's properties
  (`place_markers`). It is never a revision, in a tracked edit too: Word does not track bookmarks. Adding it changes the
  target, so the operation names the target for the scope guard when it adds one.
- **The stored result** is what Word would show, so the text reads right before anyone updates fields. Numbers come from
  `StoryNumbers` in `Final` and drop trailing periods (`1.` gives `1`). `\w` is the full-context number and `\n` the
  level's own label. `\r` is the full-context number without the labels of the levels that the citing place shares with
  the target: the citing place is the citing paragraph when it is an item of the target's list, else the nearest item of
  that list before it in the same story, and two items share a level while their counters agree from the first level down.
  So 1.1(a) cited from 1.1(b) reads `(a)`, from 1.2 or a paragraph after 2. reads `1.1(a)`, and 1.1 cited from inside it
  reads `1.1`, because the target's own label always shows. A level whose text carries its ancestors (`%1.%2`) shows them.
  `text` stores the target's Final text without the characters that stand for atoms.
- **A typed label.** Word's number switches read list numbers only, and give nothing for a label the author typed. A
  paragraph whose label is typed ("4.2 Payment") is cited by a bookmark around the label and a field with no number switch,
  which shows the bookmarked text, so Word keeps it up to date as the label is edited. `number-full-context` there is
  refused when the full label is composed from the labels above it, since one bookmark cannot hold it.
- **Refusals.** A table or a row as target is `cross_block`. A number for a paragraph with neither Word's number nor a typed
  label, a target outside the body (Word's cross-references point at the body), a paragraph citing itself (the field would
  sit inside its own bookmark), and `find` with `at` or neither are `invalid_payload`. A target deleted by a tracked change
  and a place inside a read-only region are `readonly_region`. Each message says what to do instead. No error code is
  added.
- **Read back.** The new field is a field edge of the reference graph like any `REF` read from Word, so `lookup` lists it
  both ways and `view` shows `{field REF "1.1(a)" ->p3}`. The drift check of 0015 compares typed mentions, and a field
  never drifts in that sense: it names its target by bookmark, not by label, so a renumbering leaves it on the same block.
  A mention that `xref` replaces is one the agent edited, which is not drift.
- **Reversibility (option A).** Rejecting a tracked `xref` takes back the field and gives back the typed text. It leaves
  the bookmark, which holds no text, is hidden in Word (a name that starts with an underscore), and that nothing names
  once the field is gone. Word's Reject All leaves the same. The laws compare what a reader sees: the random law L5
  compares the Original and Final views, which do not show bookmarks, and the conformance suite checks that no revision of
  the author is left. So `xref` is `trackable` and `reversible` in the table, and no normalization was added for it: the
  only one that names bookmarks, `revisions::laws_norm`, is the compiler's own and never runs an operation.

## Out of scope

- `PAGEREF`: stetdoc does not lay out pages, so it cannot fill in a page number.
- `NOTEREF` and `SEQ`.
- Updating the stored result of a field that is already there, after a renumbering or another edit. Word does that when
  fields are updated.

## Consequences

- `Op::Xref` with `XrefOp` and `XrefShow`; the operations reference, `capabilities()` and the skill's table list it.
- `ops` depends on `index` (the Allowed dependencies table), so that a new cross-reference stores the number that `view` and
  `lookup` already compute, and `ListItem` keeps the levels of its full-context number and its counters for `\r`.
- A tracked `xref` cannot be wholly undone in bytes: the bookmark stays. It is the one operation that leaves markup a
  reject does not take, and the receipt does not say so.
- If Word's own update of `\r` is shown to differ (a paragraph that is no list item may have no context in Word), this
  record and `StoryNumbers::relative` change together. A wrong stored result lasts only until fields are updated.
