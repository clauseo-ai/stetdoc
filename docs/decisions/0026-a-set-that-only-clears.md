# 0026. A `set` that only clears: `props` may be empty or left out

- **Date:** 2026-11-30
- **Status:** accepted on 2026-11-30, for 0.9.6.

## Context

Issue #32: `merge` keeps the first paragraph's `w14:paraId` and paragraph properties, and takes the run properties of the
paragraph mark (`w:pPr/w:rPr`) from the second paragraph, as Word's join does. A caller that wants the first paragraph's mark
makes the second mark match it first. When the first mark is empty, the second mark has to be emptied, and no operation could
do that: `set` required a non-empty `props`, so a `clear` came only with something set, and `format` and `paragraph` do not
reach the mark. `SetOp` is public interface and its JSON schema says which fields are required, so this records the change.

## Options considered

| Option | Strength | Weakness |
|---|---|---|
| 1. `props` may be empty or left out when `clear` names what to remove, for every target | One rule for every container, no new field, and the mark case is `{"op":"set","ref":"p2","target":"mark","clear":["b"]}` | The schema can no longer say that `props` is required, so the rule that one of the two is given lives in the batch check |
| 2. A `merge` option that keeps the first paragraph's mark | Says what the caller means in one operation | A second way to set a mark, and it does not help a caller who wants to empty a mark without merging |
| 3. A new `clear` operation | Clear-only by construction | A twenty-first operation that duplicates `set`'s targets and names |

## Decision

Option 1. `SetOp::props` takes `#[serde(default)]`, the operations table marks it optional, and the batch check
(`ops/validate.rs`) refuses a `set` whose `props` and `clear` are both empty or missing, as `invalid_payload` before anything
is staged. Each `clear` entry must name a property of the target's container (issue #31), and clearing one
the target does not have reports `changed: false` with `no_change`.

## Consequences

- A batch written for 0.9.5 means the same: a non-empty `props` is read as before.
- The JSON schema and the TypeScript types say `props` is optional. A `set` that names nothing is still refused when the
  batch is parsed, now with a message that names both fields.
- Option 2 stays open as a separate request, without commitment.
