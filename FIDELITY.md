# Fidelity

Each Word feature below is rated by how faithfully the current release of stetdoc keeps it, shows it and writes it.
Four words cover every case:

- **Exact.** Kept byte for byte, or written the way Word writes it, with nothing changed.
- **Normalized.** Kept or written in an equivalent form that Word reads the same way. Each case below says what changes.
- **Read-only.** Shown to the agent, but an edit to it is refused (`readonly_region`), never silently dropped.
- **Omitted.** Not shown, not compared or not supported in this release. The package still keeps it exactly.

Two rules hold everywhere. An unedited round trip returns the input bytes, and an edited one changes only the elements
that the edit touched (law L1 and L2). Anything stetdoc does not model is preserved exactly, because it is never rewritten.

## By feature

| Feature | Round trip | View | Edit | Compare |
|---|---|---|---|---|
| Everything in the package, including parts stetdoc does not model | exact | omitted when not modelled | omitted | omitted |
| Paragraph text, runs, hyperlinks, unlocked content controls | exact | exact text | tracked, a cleaned word-level diff (normalized) | word-level |
| Content controls that are locked, bound to data or show their placeholder | exact | text, read-only | a placeholder is filled by an untracked `replace` of exactly its text; locked and bound controls are read-only | see below |
| Paragraph insert, delete, split, merge | exact | exact | tracked, paragraph-mark revisions | yes |
| Tables, merged and nested | exact | exact | cell text, rows insert and delete | rows and cell text; table, row and cell properties omitted |
| Table columns | exact | exact | omitted (next release) | omitted |
| Lists and clause numbers | exact | computed numbers, read-only | level, restart, removal | numbers are not compared, so renumbering is no difference |
| Number formats | exact | normalized: script formats and values out of range show decimal, with a `Note` | | |
| Styles and effective formatting | exact | exact, with the source of each value | paragraph style, run and paragraph properties, any schema property through `set`, tracked | run and paragraph formatting; style and numbering definitions omitted |
| Theme colours with a tint or shade | exact | normalized: within 2 of Word's value in a channel | | |
| Section and page setup | exact | exact | properties through `set`, tracked; adding a section break is untracked only | section properties omitted |
| Headers and footers | exact | by section and type | as paragraphs | yes; a header or footer on one side only is skipped, with a warning |
| Footnotes and endnotes | exact | exact | text; `delete-note` | yes, they follow their reference |
| Comments and threads | exact | exact, read-only in `comments.md` | `comment`, `reply`, `resolve`, `edit-comment`, `delete-comment`, never tracked | the original's comments are omitted; the revised document keeps its own |
| Existing tracked changes | exact | exact, moves shown as moves | another author's change is read-only; `accept`, `reject` | accepted first, with a warning |
| Moves | exact | shown as moves | written as a deletion plus an insertion (normalized) | written as a deletion plus an insertion, and listed as moves in the receipt |
| Fields | exact | cached results, read-only | the result is read-only; `xref` inserts a `REF` field to a paragraph; codes omitted | codes omitted |
| Equations | exact | a placeholder, read-only | a whole equation is one character; see below | excluded in deleted content |
| Images, charts, SmartArt | exact | alt text | omitted (inserting images is the next release) | charts and SmartArt in deleted content are excluded |
| Text boxes | exact | shown | | |
| Bookmarks | exact | | | |
| Hidden text | exact | flagged, with a warning | | |
| Dates of revisions and comments | | | normalized: see below | normalized |
| Pagination, page numbers, layout | omitted, never | | | |
| Macros | kept, never executed | | | |

An empty cell means the feature takes no part in that column.

## Settled details

Each of these was decided in a design, with the evidence there.

- **Dates are the caller's wall clock labelled `Z`, with no `dateUtc`.** A revision's or a comment's `w:date` is the local
  time that the caller passes (the CLI's clock in the zone `TZ` names, or the user's zone in a host application), written as `YYYY-MM-DDTHH:MM:SSZ`, which is Word's own
  convention. No `w16cex:dateUtc` is written. See [revisions 5.3](docs/design/revisions.md#53-dates) and
  [comments and notes](docs/design/comments-and-notes.md).
- **A tracked replacement is a cleaned word-level diff, not the character-minimal one.** Dense edits become one
  replacement, deletion before insertion, as a careful reviewer would write it. See
  [revisions 2.5](docs/design/revisions.md#25-cleaning-the-word-diff).
- **Moves are written as a deletion plus an insertion**, in edits and in compare. Writing true moves is the next release.
- **A tracked deletion of a simple field writes it as a complex field** (normalized). A `w:fldSimple` cannot stand in a
  `w:del`, and Word does not take a `w:fldSimple` whose runs are deleted inside it as a deleted field, so stetdoc writes
  the field's begin, code, separate, result and end as runs, all deleted, as Word's own tracked deletion does. Rejecting
  gives back a complex field with the same code, result and formatting where the source had a `w:fldSimple`, which is
  also what Word's Reject All gives. One known gap: a field whose result two other authors' insertions make up keeps
  the `w:fldSimple` with its runs deleted inside it, so that rejecting one of them keeps the field as the source does,
  and Word's Accept All may leave an empty field there. See [revisions 3.6.3](docs/design/revisions.md#36-other-places).
- **A content control or smart tag whose content is deleted stays, empty.** Deleting all of an inline `w:sdt`'s or
  `w:smartTag`'s content, untracked, or tracked and then accepted, keeps the element with nothing in it, as Word keeps a
  content control whose content is deleted. A field there goes the same way as text of the same extent: a simple or a
  complex field deleted inside a control leaves the same empty control that deleting plain text does. No text edit
  removes an inline control, even with the text around it, and a working copy whose `{ctl}` markers were removed is
  `readonly_region`; deleting the whole paragraph removes it.
- **A deleted paragraph that carries a section break keeps its mark and the break**, so accepting leaves an empty paragraph
  that still ends the section. Word drops the break with the mark. See
  [revisions 3.2](docs/design/revisions.md#32-paragraph-marks).
- **Deleting the last paragraph of a container deletes the mark of the paragraph before it** and the last paragraph's
  text, when a paragraph with text is left before it, so accepting leaves that paragraph last, with its own properties.
  This is what Word writes in a cell, but in the body Word's own triple-click delete tracks only the text and leaves an
  empty last paragraph after accepting. When the two paragraphs' properties differ, the last one also gets a
  paragraph-property change that gives it the earlier one's. In the body only, Word for Mac's single Accept All leaves that
  change pending on the merged paragraph, which already looks right, and a second Accept All clears it; a table cell clears
  in one pass. stetdoc keeps the change because without it accepting would reformat a paragraph the user did not touch. A
  paragraph inserted, in a later batch, before such an emptied last paragraph takes the paragraph before's properties
  when the deleted paragraph carried the author's own pending property change, which the join folded its change into. And a
  paragraph inserted after deleting all of the paragraph before an empty last paragraph does not take that last
  paragraph's alignment, which 0.9.3 kept. A
  paragraph the container needs is emptied and kept, and the receipt says so (`kept_required_paragraph`). See [revisions 3.2](docs/design/revisions.md#32-paragraph-marks).
- **An insertion after a paragraph goes directly after it**, before any bookmark, permission range or other markup that
  follows, and **a section break stays on that paragraph**. Word's Enter shape moves the break onto the new paragraph, so
  after a paragraph that ends a section stetdoc writes a self-contained new paragraph instead, with the next paragraph's
  properties, at the start of the next section. After the last paragraph of a container Word's shape is needed for Reject
  All, so **a tracked insertion after a body's last paragraph that ends a section is refused** (`readonly_region`). An
  untracked one keeps the break where it was. See [revisions 3.2](docs/design/revisions.md#32-paragraph-marks).
- **A section break added with `set` is untracked only**, because a `w:pPrChange` cannot hold it. A tracked attempt is
  `invalid_payload`. See [document and ops 2.1](docs/design/document-and-ops.md#21-the-set).
- **A tracked deletion of an equation that already holds a tracked deletion is refused**, because Word writes a form for it
  that the schema does not allow, and stetdoc never writes a nested deletion. See
  [revisions 1.3](docs/design/revisions.md#13-word-writes-x-for-y).
- **A merge into a paragraph that begins a field spanning paragraphs is refused** (`readonly_region`): the paragraphs a table of
  contents or another such field spans are one read-only block, and a merge would move the other paragraph's text into
  it. A merge out of such a field was already refused. See [revisions 3.2](docs/design/revisions.md#32-paragraph-marks).
- **Number formats that cannot show a value fall back to decimal, with a `Note`**: a Roman numeral above 3,999, and the
  script formats (CJK, Hindi, Thai, Hebrew, Arabic, Cyrillic, `bahtText`, `dollarText`) until they are built. See
  [styles and numbering 5](docs/design/styles-and-numbering.md#5-number-formats).
- **Tinted and shaded theme colours are approximated within 2** in any channel of Word's value (89% exact on the curated
  Word documents). See [styles and numbering 3.5](docs/design/styles-and-numbering.md#35-theme-fonts-and-colours).
- **Pattern shading is not read for hidden text.** Only `w:fill` is read, so white text on a shading pattern whose colour is
  the pattern's own counts as on no background and is flagged, although it is readable. See
  [styles and numbering 3.6](docs/design/styles-and-numbering.md#36-hidden-text).
- **Compare does not compare** section properties, a table's grid, style and numbering definitions, field codes, or a
  comment that has no partner in the other document. A comment's changed author or initials has no tracked form: the
  redline keeps the revised value and warns (`compare_not_tracked`). See [compare 8.3](docs/design/compare.md#83-not-compared-said-once).
- **Compare excludes** equations, charts and SmartArt in deleted content, because their changed form cannot be written the way
  Word writes it. See [compare 19](docs/design/compare.md#19-the-build-and-the-quality-check-as-built).
- **Compare does not carry content controls into deleted content.** A deleted copy of the original's text keeps the text of
  an inline content control but not the control, and a deleted table or paragraph that sat in a block-level content control
  (at body level or in a cell) is copied without it. So Reject All gives the text back without the control, also for a
  locked or data-bound control in a paragraph that compare replaced whole (a change inside the control, or a word that runs
  into it). The receipt does not warn. See [compare 7.2](docs/design/compare.md#72-fragments-runs-of-a-paragraph) and
  [decision 0021](docs/decisions/0021-compare-never-refuses-for-a-carried-problem-or-an-edge.md).
- **A header or footer present on one side only is skipped by compare**, with a `compare_story_unmatched` warning in the
  receipt. See [compare 4.7](docs/design/compare.md#47-stories).
- **White space at the ends of a `w:t` without `xml:space="preserve"` is text**, as Word shows it (checked in Word for the
  web, hand-check file 37): the views and the offsets count it, and what stetdoc writes or copies with such white space says
  `preserve` unless an ancestor does. **LibreOffice drops it**, so a document that relies on it reads one way in Word and
  stetdoc and another in LibreOffice; `check` flags such text (`edge_space_without_preserve`). See
  [wordml 4.7](docs/design/wordml.md#47-reading-decisions-that-could-have-gone-another-way).
- **A table placed directly inside a paragraph** (`w:p/w:tbl`, which the schema does not allow) **is left out of the views,
  and edits cannot reach it.** Edits of the paragraph around it and of the blocks beside it keep it byte for byte.
- **The text of a vertically merged continuation cell is flagged hidden.** A cell with `w:vMerge` and no `restart` joins the
  merged cell that the cell above starts (ECMA-376 Part 1, 17.4.85, and `ST_Merge`: "all following cells which have a value
  of continue shall be merged into this merged cell group"), and the group is drawn as one cell with the first cell's
  content, so Word does not show the continuation cell's own text. The view keeps it, flagged hidden, so that an agent sees
  what the file holds.
- **A text edit never deletes a note's own number** (`w:footnoteRef`, `w:endnoteRef`): deleting a note's whole text keeps
  the number, as Word does. A note goes only when its reference in the body goes: the `Final` view of the notes leaves out
  a note whose reference is a pending deletion, and the `Original` view one whose reference is a pending insertion. A note's
  id (`fn3`), which refs and `delete-note` use, counts every reference and is the same in every view; the two views add the
  number Word shows as its mark once their changes are resolved, when that is another (`{footnote 3 mark=2}`, `"mark"`).
  An untracked edit (`--no-track`) that takes out a note's last reference, by a replace, a delete or the removal of a row,
  takes the note out with it, as accepting the deletion would, and the operation's `notes_removed` in the receipt names it.
  `check` reports a note that no reference in any story names as `unreferenced_note`, a note and not a violation, so a
  document that already has one can still be edited.
- **Quotes typed into a paragraph follow its convention**, curly or straight, and the receipt says so. `--quotes as-typed`
  keeps them as typed. See [document and ops 2.8](docs/design/document-and-ops.md#28-quotes).

## Never

Pagination, page numbers and layout; the legacy binary `.doc` format; executing macros.
