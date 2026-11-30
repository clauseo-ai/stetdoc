# 0031. The names `set` takes stay in the `w` namespace

- **Date:** 2026-11-30
- **Status:** accepted on 2026-11-30. To be revisited when a concrete request names the properties it needs.

## Context

Issue #37 asked, as its second part, for an expanded-name form so that `set` could write properties in other namespaces
inside `w:rPr` and `w:pPr`, such as `w14:ligatures` or `w15:collapsed`. Today a name is a local name in `w`, with or without
`w:`, and the container's declaration in the pinned WordprocessingML schema decides which names it takes (`ops/props_names.rs`;
the operations reference lists them since 0.9.6). A name with another prefix is
refused. Changing that would change what a batch may contain, so this records the answer.

## Options considered

| Option | Strength | Weakness |
|---|---|---|
| 1. Accept prefixed names in `w14`, `w15` and similar namespaces | Reaches the properties Word added after 2007 | Needs the schema of those namespaces pinned and checked, a namespace declaration and an `mc:Ignorable` entry on the part's root when one is missing, the place of each such element in the container's order, and what a tracked change of the container records for it, since a `*PrChange` snapshot holds only `w` children |
| 2. Keep `w` only until a concrete request comes in | Nothing to build, and every accepted name is checked by the same tables | A caller who needs an extension property edits the package another way |

## Decision

Option 2. `set` and `clear` take names in `w` only, and a name in another namespace stays `invalid_payload`. The answer is
revisited when a request names the properties it needs, which also tells which namespaces to pin.

## Consequences

- No change in behaviour.
- Two smaller ideas raised beside the 0.9.6 issues were answered at the same time, without a record of their own: a token in
  `find` to select across a note reference (#38) is not taken up now, since `start` and `end` reach such a range and the
  reference documents offsets; and a `merge` option to keep the first paragraph's mark (#32) is declined, since a `set`
  that only clears ([decision 0026](0026-a-set-that-only-clears.md)) does that before a `merge`.
