# 0029. Filling a content control that shows its placeholder: untracked first

- **Date:** 2026-11-30
- **Status:** accepted on 2026-11-30 and built for 0.9.6 (`revisions/placeholder.rs`). What Word writes when a user types into
  a placeholder is not yet recorded; the rule below drops the `PlaceholderText` style on that expectation, and follows the
  recording when it is made. The tracked fill is left open until a Word experiment settles its shape (below).

## Context

Issue #34: the text of a content control that shows its placeholder (`w:sdtPr/w:showingPlcHdr`) is `readonly_region`
(design `revisions.md` 3.6.2), inline and block-level alike, so a form or a template cannot be completed with stetdoc. The
refusal was a conservative default, not a policy: filling in a placeholder is what a placeholder is for. The hard part is a
tracked fill. `w:showingPlcHdr` is a flag in the control's properties, and WordprocessingML has no revision markup for it:
`w:sdtPr` has no `*PrChange`. A tracked fill can record the deleted placeholder text and the inserted value, but not the
flag, so rejecting it would leave the placeholder text shown as if it were content. Changing what an edit may write is a
change of the public behaviour, so this records it.

## Options considered

| Option | Strength | Weakness |
|---|---|---|
| 1. Allow an untracked fill first; tracked, locked and data-bound stay refused | Small and safe: nothing has to be undone by a reject, and it completes forms and templates, which are usually filled before review | A caller who wants the fill tracked still cannot have it, and must run that edit with `--no-track` |
| 2. Also allow a tracked fill now: a deletion of the placeholder text, an insertion of the value, and the flag removed untracked | One route for both | Reject All in Word would leave the old placeholder text as ordinary text with no flag: not the source. Unproven in Word |
| 3. Keep refusing | Nothing to build | The issue stands, and the refusal reads as a policy it was never meant to be |

## Decision

Option 1.

- **What is filled.** An untracked edit (`--no-track`, `Edit::untracked`) whose range is the whole placeholder text of a
  control that shows its placeholder, and that is neither locked against editing (`contentLocked`, `sdtContentLocked`) nor
  bound to data (`w:dataBinding`), replaces it: `replace` with no `find` or with a `find` that covers the placeholder, and
  for a block-level control, a `replace` of its paragraph. The placeholder is one unit, so a range that covers part of
  it is still `readonly_region`, with a message that says to replace all of it.
- **What is written.** The placeholder's runs go, the new text goes in as runs inside the `w:sdtContent`, and
  `w:showingPlcHdr` is removed from `w:sdtPr`. The new runs drop a `PlaceholderText` character style (`w:rStyle`) that the
  placeholder runs carried and keep their other properties. That is what Word is expected to write when a user types into a
  placeholder; the Word recording below checks it, and the rule follows what it shows. The
  `w:placeholder/w:docPart` reference stays, so Word shows the placeholder again if the control is emptied.
- **What stays refused.** A tracked fill, and a fill with manual markup, which would strike the placeholder text as if it
  were content, are `readonly_region`, and the message names `--no-track` as the route. Locked and data-bound controls stay
  refused tracked or not, as now: a lock is the author's, and Word refreshes bound content from its custom XML part.
- **The view.** `{ctl ... placeholder "..."}` is unchanged; after a fill the control shows as any control with content.

## Consequences

- A batch that 0.9.6 refuses may succeed untracked. Nothing that succeeds today changes.
- The tracked fill needs a Word experiment first: the first shape to test is one where Word's Reject All restores both the
  placeholder text and `w:showingPlcHdr`. If Word has such a shape, a later record adds the tracked fill in it; if not, the
  tracked fill stays refused and the reference says so.
- Tests: an untracked fill of an inline and a block-level placeholder, with the flag and the placeholder style gone; a
  partial range, a tracked fill, a manual-markup fill, a locked control and a bound control each refused; Word opens the
  filled output with no repair (the Word batch that the experiment above joins).
