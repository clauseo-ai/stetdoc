//! The table that describes every operation: its name, its fields and what kind each is, whether it is trackable and
//! whether it is reversible.
//!
//! One table drives the block-text parser, `capabilities()`, the generated operations reference
//! (`docs/reference/operations.md`), the skill's table and the conformance suite, so none of them lists operations by hand.
//! It is written as one macro invocation of literals so that `cargo xtask docs` can read it with `syn` without compiling the
//! core, as it reads `error_codes!`. `Op::name` is an exhaustive match over the variants, so a variant with no entry here does
//! not compile.
//!
//! **Adding an operation.** Add a payload and a variant in `op.rs`, an entry below, and a file in `ops/`. A test checks that the
//! example of each entry reads as the operation of that name, and that its fields are the fields of the payload.

use super::op::Op;

/// What kind of value a field holds, which is what the block-text parser needs to read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    /// A ref (`p42`, `t3`, `r17`), a comment (`c3`) or a note (`fn3`): one line.
    Ref,
    /// Text. One line, or several in a heredoc.
    Text,
    /// A whole number.
    Number,
    /// `true` or `false`.
    Bool,
    /// One of a few words, listed in the field's choices.
    Choice,
    /// A list of texts: one for each line of a heredoc, or the key repeated.
    List,
    /// A list of whole numbers.
    NumberList,
    /// A list of property elements, one for each line: `name`, then an optional value, then `attribute=value` pairs.
    Props,
}

impl FieldKind {
    /// The word that names the kind in the reference and in `capabilities()`.
    pub const fn as_str(self) -> &'static str {
        match self {
            FieldKind::Ref => "ref",
            FieldKind::Text => "text",
            FieldKind::Number => "number",
            FieldKind::Bool => "bool",
            FieldKind::Choice => "choice",
            FieldKind::List => "list",
            FieldKind::NumberList => "number list",
            FieldKind::Props => "properties",
        }
    }
}

/// One field of an operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldSpec {
    /// The key, as JSON and block text spell it.
    pub name: &'static str,
    /// What kind of value it holds.
    pub kind: FieldKind,
    /// Whether the operation needs it.
    pub required: bool,
    /// What it means. A text field says what a newline in it means.
    pub doc: &'static str,
    /// For a choice, the words it may be.
    pub choices: &'static [&'static str],
}

/// One operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpSpec {
    /// The name, as the `op` field spells it.
    pub name: &'static str,
    /// What it does, in a sentence.
    pub summary: &'static str,
    /// Whether it writes revisions. A comment operation and a resolution do not.
    pub trackable: bool,
    /// Whether rejecting everything the batch wrote restores the original content and structure.
    pub reversible: bool,
    /// Its fields.
    pub fields: &'static [FieldSpec],
    /// A group of optional fields of which exactly one must be given. Empty when there is none.
    pub one_of: &'static [&'static str],
    /// An example, as JSON, that reads as this operation.
    pub example: &'static str,
}

macro_rules! op_specs {
    ($(
        $variant:ident {
            name: $name:literal,
            summary: $summary:literal,
            trackable: $trackable:literal,
            reversible: $reversible:literal,
            one_of: [$($one:literal),* $(,)?],
            example: $example:literal,
            fields: [$( ($fname:literal, $kind:ident, $required:literal, $doc:literal, $choices:expr) ),* $(,)?],
        }
    )*) => {
        // One static for each entry, named after the `Op` variant, so that `Op::spec` can be an exhaustive match and a
        // variant with no entry does not compile.
        #[expect(
            non_upper_case_globals,
            reason = "each static is named after its Op variant, so that the match in Op::spec is exhaustive"
        )]
        mod specs {
            use super::{FieldKind, FieldSpec, OpSpec};
            $(
                pub static $variant: OpSpec = OpSpec {
                    name: $name,
                    summary: $summary,
                    trackable: $trackable,
                    reversible: $reversible,
                    fields: &[$(
                        FieldSpec { name: $fname, kind: FieldKind::$kind, required: $required, doc: $doc, choices: $choices },
                    )*],
                    one_of: &[$($one),*],
                    example: $example,
                };
            )*
        }

        /// Every operation, in the order of the scope.
        pub static OPS: &[&OpSpec] = &[$(&specs::$variant),*];

        impl Op {
            /// The name of the operation, as the `op` field spells it.
            pub const fn name(&self) -> &'static str {
                match self {
                    $(Op::$variant(_) => $name,)*
                }
            }

            /// The entry of the table that describes this operation.
            pub fn spec(&self) -> &'static OpSpec {
                match self {
                    $(Op::$variant(_) => &specs::$variant,)*
                }
            }
        }
    };
}

op_specs! {
    Replace {
        name: "replace",
        summary: "Replaces a text range, or the whole paragraph, with new text. The difference is made word by word.",
        trackable: true,
        reversible: true,
        one_of: [],
        example: "{\"op\":\"replace\",\"ref\":\"p42\",\"find\":\"shall\",\"with\":\"must\"}",
        fields: [
            ("ref", Ref, true, "The paragraph. A content control that shows its placeholder is filled by an untracked replacement of exactly the placeholder text (`find` or offsets that cover it, or no range for the paragraph of a block-level control that holds only it): the placeholder goes, the new text takes its run properties without the `PlaceholderText` style, and the control stops showing its placeholder. A tracked fill and one with manual markup are `readonly_region`, since no revision records the placeholder flag, and so are a range that covers only part of the placeholder and a control that is locked or bound to data.", &[]),
            ("with", Text, true, "The new text. A newline is a line break inside the paragraph, and a tab is written as a tab. The new text is placed piece by piece of the word-level difference, and a piece's new text goes inside a hyperlink, content control, smart tag, custom XML element, `dir` or `bdo` element, bookmark, permission range or comment range when the text it replaces (for an insertion inside the range, the range's text before it) starts inside that element or at its start and ends at its end, as typing over a selection in Word does. An insertion that replaces nothing, such as one at an empty range, goes after an element that ends there and before one that starts there, and after a field with no width there, such as an empty HYPERLINK field. This holds for a field and for a content control that is locked, bound to data or showing its placeholder too: an insertion at its start or its end goes outside it and is accepted, and only one with both neighbours inside its text is refused. A piece of the difference that covers all of a field's result and starts before the field or ends after it holds the whole field, which is deleted, and its new text goes where the field was. A piece that is exactly a field's result is refused, since its new text would be the result, which is read-only. The pieces are what changed, not the range given: replacing `beta 1` (where `1` is a field's result) with `beta X` leaves `beta ` unchanged, so the one piece is exactly the result and is refused, while replacing it with `new text` makes one piece that holds the field and replaces it.", &[]),
            ("find", Text, false, "The text to find in the paragraph's Final text. It must match once, or `occurrence` says which match. A newline matches a line break of the paragraph.", &[]),
            ("occurrence", Number, false, "Which match of `find` to use, counted from 1.", &[]),
            ("start", Number, false, "The first character of the range, as an offset in the Final text. Not with `find`.", &[]),
            ("end", Number, false, "One past the last character of the range, as an offset in the Final text. Not with `find`.", &[]),
        ],
    }
    Insert {
        name: "insert",
        summary: "Inserts new paragraphs before or after a paragraph or a table, in order.",
        trackable: true,
        reversible: true,
        one_of: [],
        example: "{\"op\":\"insert\",\"ref\":\"p42\",\"place\":\"after\",\"paragraphs\":[\"A new paragraph.\"]}",
        fields: [
            ("ref", Ref, true, "The paragraph or table the new paragraphs go next to.", &[]),
            ("place", Choice, true, "Whether they go before or after it. After puts them directly after it, before any bookmark or other markup that follows, and a section break it ends stays on it. A tracked insert after the last paragraph of the body when that paragraph ends a section is refused, since the break would move: insert it untracked. An insert after a paragraph that an earlier operation of the batch deleted is refused: insert after the paragraph before it.", &["before", "after"]),
            ("paragraphs", List, true, "The paragraphs, in order. Each is one paragraph of text, and a newline inside one is a line break of that paragraph. In JSON an entry may be an object with a text, a style and `as`, a [batch-local name](#batch-local-names) for the new paragraph, and in block text one style applies to all. A new paragraph copies the properties of the paragraph it is modelled on, and its text takes the run properties of that paragraph's mark (`w:pPr/w:rPr`). After a paragraph whose mark has no run properties, the text takes those of the anchor's last run of text instead, which is what Word types with after Enter at its end. Before a paragraph, the mark's rule holds.", &[]),
        ],
    }
    Delete {
        name: "delete",
        summary: "Deletes a whole paragraph or table, a text range, or the blocks from one paragraph through another.",
        trackable: true,
        reversible: true,
        one_of: [],
        example: "{\"op\":\"delete\",\"ref\":\"p42\"}",
        fields: [
            ("ref", Ref, true, "The paragraph, table or first paragraph of the range. A deletion of all of a hyperlink's text removes the hyperlink too, at once untracked and when the deletion is accepted tracked. A deletion that covers all of a field's result deletes the whole field, a complex field or a simple field (`w:fldSimple`) alike. Untracked, a simple field's element goes at once. Tracked, the simple field is written as a complex field whose runs are all deleted, as Word writes it, so rejecting gives back a complex field with the same code, result and formatting. A simple field with no result goes with a deletion that holds it too, as a complex field with no result, all deleted, when the deletion is tracked. A bookmark, permission range or content control that a deletion empties stays. A whole paragraph goes unless its container needs it: the only paragraph of a cell or of the body, one that ends a cell or the body after a table, one between two tables, the body's last paragraph after a section break, and one that holds a section break are emptied and kept, with a `kept_required_paragraph` warning. So are the last paragraph of a container when only tables, content controls or imported parts follow it, the last paragraph of a block-level content control, one right before an imported part, one that holds bookmarks or comment ranges with no paragraph before it to take them, and a last paragraph whose deletion leaves other content, such as a content control. Tracked, the last paragraph of a container keeps its mark and the paragraph before it loses its own, as Word needs, so accepting joins the two with the earlier paragraph's properties. A paragraph this batch removed cannot be named by a later operation: insert after the paragraph before it, or delete only its text.", &[]),
            ("to", Ref, false, "The last paragraph of a range that spans paragraphs. Then `start` is an offset in `ref` and `end` an offset in `to`.", &[]),
            ("find", Text, false, "The text to find in the paragraph's Final text. It must match once, or `occurrence` says which match. A newline matches a line break of the paragraph.", &[]),
            ("occurrence", Number, false, "Which match of `find` to use, counted from 1.", &[]),
            ("start", Number, false, "The first character of the range, as an offset in the Final text. Not with `find`.", &[]),
            ("end", Number, false, "One past the last character of the range, as an offset in the Final text. Not with `find`.", &[]),
        ],
    }
    Split {
        name: "split",
        summary: "Cuts a paragraph in two, at an offset or before or after some text.",
        trackable: true,
        reversible: true,
        one_of: ["at", "before", "after"],
        example: "{\"op\":\"split\",\"ref\":\"p42\",\"before\":\"Notwithstanding\"}",
        fields: [
            ("ref", Ref, true, "The paragraph. It keeps its ref and its `w14:paraId` with its text: it keeps the text before the cut, and a new paragraph after it takes the text after the cut. At offset 0 nothing comes before the cut, so the new paragraph is the empty one, before the paragraph, which keeps all of its text. At the end the new paragraph after it is empty.", &[]),
            ("at", Number, false, "The offset of the cut in the Final text.", &[]),
            ("before", Text, false, "Cut just before this text, which must match once. A newline matches a line break.", &[]),
            ("after", Text, false, "Cut just after this text, which must match once. A newline matches a line break.", &[]),
            ("as", Text, false, "A batch-local name for the new paragraph the cut makes: at offset 0 the empty one before, otherwise the one after with the text after the cut. A later operation of the same batch names it as `$name` in `ref`, `to` or `second`. See [batch-local names](#batch-local-names).", &[]),
        ],
    }
    Merge {
        name: "merge",
        summary: "Joins a paragraph and the one after it.",
        trackable: true,
        reversible: true,
        one_of: [],
        example: "{\"op\":\"merge\",\"ref\":\"p42\"}",
        fields: [
            ("ref", Ref, true, "The paragraph that stays.", &[]),
            ("second", Ref, false, "The paragraph that is joined into it. By default the next paragraph that is not a deleted block.", &[]),
        ],
    }
    Format {
        name: "format",
        summary: "Changes the formatting of the runs in a range, or of the whole paragraph.",
        trackable: true,
        reversible: true,
        one_of: [],
        example: "{\"op\":\"format\",\"ref\":\"p42\",\"find\":\"Losses\",\"bold\":true}",
        fields: [
            ("ref", Ref, true, "The paragraph.", &[]),
            ("bold", Bool, false, "Bold on or off.", &[]),
            ("italic", Bool, false, "Italic on or off.", &[]),
            ("underline", Text, false, "The underline style: `single`, `double`, `none` and the others Word has.", &[]),
            ("strike", Bool, false, "Strike through on or off.", &[]),
            ("color", Text, false, "The text colour, `RRGGBB` or `auto`.", &[]),
            ("highlight", Text, false, "The highlight colour, by Word's name.", &[]),
            ("size", Text, false, "The font size with a unit, such as `12pt`.", &[]),
            ("font", Text, false, "The font name.", &[]),
            ("char_style", Text, false, "The id or name of a character style.", &[]),
            ("clear", List, false, "The names of formatting to remove, one for each entry. A name is a field of this operation (`bold`, `italic`, `underline`, `strike`, `color`, `highlight`, `size`, `font`, `char_style`), which clears the elements that field writes (`bold` clears `b` and `bCs`, `italic` clears `i` and `iCs`, `size` clears `sz` and `szCs`), or the name of a property of `w:rPr`, such as `b`, `u` or `vertAlign`, with or without `w:`. A name that is no property of a run is refused as `invalid_payload`. Clearing a property the runs do not have changes nothing.", &[]),
            ("find", Text, false, "The text to find in the paragraph's Final text. It must match once, or `occurrence` says which match. A newline matches a line break of the paragraph.", &[]),
            ("occurrence", Number, false, "Which match of `find` to use, counted from 1.", &[]),
            ("start", Number, false, "The first character of the range, as an offset in the Final text. Not with `find`.", &[]),
            ("end", Number, false, "One past the last character of the range, as an offset in the Final text. Not with `find`.", &[]),
        ],
    }
    Paragraph {
        name: "paragraph",
        summary: "Changes the formatting of a paragraph. Values take units such as 0.5in, 6pt and 1.5cm.",
        trackable: true,
        reversible: true,
        one_of: [],
        example: "{\"op\":\"paragraph\",\"ref\":\"p42\",\"align\":\"center\",\"space_after\":\"6pt\"}",
        fields: [
            ("ref", Ref, true, "The paragraph.", &[]),
            ("align", Choice, false, "The alignment.", &["left", "center", "right", "justify"]),
            ("indent_left", Text, false, "The left indent.", &[]),
            ("indent_right", Text, false, "The right indent.", &[]),
            ("first_line", Text, false, "The indent of the first line.", &[]),
            ("hanging", Text, false, "The hanging indent.", &[]),
            ("space_before", Text, false, "The space before the paragraph.", &[]),
            ("space_after", Text, false, "The space after the paragraph.", &[]),
            ("line_spacing", Text, false, "The line spacing.", &[]),
            ("keep_next", Bool, false, "Keep with the next paragraph.", &[]),
            ("keep_lines", Bool, false, "Keep the lines together.", &[]),
            ("page_break_before", Bool, false, "Start a new page before the paragraph.", &[]),
            ("clear", List, false, "The names of properties to remove, one for each entry. A name is a field of this operation or the name of a property of `w:pPr`, such as `jc`, `ind` or `outlineLvl`, with or without `w:`. `align` clears `jc`; `indent` and every indent field clear the whole `ind`; `spacing` and every spacing field clear the whole `spacing`; `keep_next`, `keep_lines` and `page_break_before` clear `keepNext`, `keepLines` and `pageBreakBefore`. A name that is no property of a paragraph is refused as `invalid_payload`, and so is a run property such as `b`: the paragraph mark's run properties are cleared with `set` and `target: mark`. Clearing a property the paragraph does not have changes nothing.", &[]),
        ],
    }
    Style {
        name: "style",
        summary: "Sets the paragraph style.",
        trackable: true,
        reversible: true,
        one_of: [],
        example: "{\"op\":\"style\",\"ref\":\"p42\",\"style\":\"Heading 2\"}",
        fields: [
            ("ref", Ref, true, "The paragraph.", &[]),
            ("style", Text, true, "The style, by id or by name as the view shows it. One line.", &[]),
        ],
    }
    List {
        name: "list",
        summary: "Changes the level of a list item, restarts its numbering at a number, or takes it out of the list.",
        trackable: true,
        reversible: true,
        one_of: ["level", "restart", "remove"],
        example: "{\"op\":\"list\",\"ref\":\"p42\",\"level\":1}",
        fields: [
            ("ref", Ref, true, "The paragraph.", &[]),
            ("level", Number, false, "The new level, from 0.", &[]),
            ("restart", Number, false, "Restart the numbering at this number.", &[]),
            ("remove", Bool, false, "Take the paragraph out of its list.", &[]),
        ],
    }
    Set {
        name: "set",
        summary: "Sets any schema property of a paragraph, run, paragraph mark, section, table, row or cell.",
        trackable: true,
        reversible: true,
        one_of: [],
        example: "{\"op\":\"set\",\"ref\":\"p42\",\"props\":[{\"name\":\"jc\",\"val\":\"center\"}]}",
        fields: [
            ("props", Props, false, "The properties to set, by the names [the list at the end of this reference](#the-names-set-takes) gives for the target. It may be empty or left out when `clear` names what to remove, which is how the run properties of a paragraph mark are emptied: `target: mark` with `clear`. A `set` that names nothing to set or clear is refused. In block text each line is a name, an optional value and `attribute=value` pairs, with no spaces inside a value. A property with children is JSON only.", &[]),
            ("target", Choice, false, "What to set it on. By default from the kind of `ref`.", &["paragraph", "run", "mark", "section", "table", "row", "cell"]),
            ("ref", Ref, false, "The paragraph, table or row. A section is named by `section` instead.", &[]),
            ("section", Number, false, "The number of the section, as `inspect sections` shows it, from 1.", &[]),
            ("cell", Number, false, "The cell of a row, from 1.", &[]),
            ("clear", List, false, "The names of properties to remove, one for each entry: the name of a property of the target's container, with or without `w:`, as [the names `set` takes](#the-names-set-takes) lists them. A name that is no property of that container is refused as `invalid_payload`. Clearing a property the target does not have changes nothing.", &[]),
            ("find", Text, false, "The text to find in the paragraph's Final text. It must match once, or `occurrence` says which match. A newline matches a line break of the paragraph.", &[]),
            ("occurrence", Number, false, "Which match of `find` to use, counted from 1.", &[]),
            ("start", Number, false, "The first character of the range, as an offset in the Final text. Not with `find`.", &[]),
            ("end", Number, false, "One past the last character of the range, as an offset in the Final text. Not with `find`.", &[]),
        ],
    }
    Row {
        name: "row",
        summary: "Inserts a table row, or deletes one.",
        trackable: true,
        reversible: true,
        one_of: [],
        example: "{\"op\":\"row\",\"ref\":\"r17\",\"action\":\"delete\"}",
        fields: [
            ("ref", Ref, true, "The row.", &[]),
            ("action", Choice, true, "Whether to insert a row next to this one or delete it. Next to a row of a repeating section's item, the new row is a new item of its own, before or after that item. Tracked, a row before the section's first item goes above the section as a plain row instead, with a `row_outside_repeating_section` warning, because Word's Reject All of a tracked first item removes the whole section. A tracked deletion of the first item's first row, with other rows of the section left, warns `repeating_section_unwrapped_by_word`: Word's Accept All removes the section's control around those rows, though the text and rows come out right; untracked, the section stays. A deleted row takes with it the item whose only row it was, and the repeating section too when it was the last item's.", &["insert", "delete"]),
            ("place", Choice, false, "For an insert, whether the new row goes before or after. After by default.", &["before", "after"]),
            ("cells", List, false, "For an insert, what each cell holds, in order: a text, which is one paragraph where a newline is a line break, or a list of paragraphs in the shape `insert`'s `paragraphs` takes, each a text or `{\"text\": ..., \"style\": ...}` (JSON only; an empty list is one empty paragraph). A cell that continues a merged cell takes \"\", since Word shows only a merge's first cell. In 0.9.5 and before, a cell held one paragraph, and the route to more was two calls: insert the row, view the result, then `insert` the other paragraphs after the new cell's paragraph by its ref. That route still works.", &[]),
            ("as", Text, false, "For an insert, a batch-local name for the new row, which a later operation of the same batch names as `$name`. A paragraph of a cell given as an object takes its own `as`. See [batch-local names](#batch-local-names).", &[]),
        ],
    }
    Xref {
        name: "xref",
        summary: "Inserts a cross-reference to a paragraph: a REF field, which Word recomputes when it updates fields, in place of some text or at an offset.",
        trackable: true,
        reversible: true,
        one_of: ["find", "at"],
        example: "{\"op\":\"xref\",\"ref\":\"p42\",\"find\":\"4.2\",\"to\":\"p17\"}",
        fields: [
            ("ref", Ref, true, "The citing paragraph.", &[]),
            ("to", Ref, true, "The paragraph the cross-reference points at, in the body. A hidden `_Ref` bookmark around its content (around its label when the label is typed) names it: one that is already there is used, and otherwise one is added with a new name. A bookmark is not a revision, in Word either, so it is added untracked in a tracked edit, and rejecting the edit leaves it; it holds no text and nothing else names it. Adding it changes the target, so a scope must hold the target unless the bookmark is already there.", &[]),
            ("find", Text, false, "The text the cross-reference replaces, such as a typed `4.2`. It must match once, or `occurrence` says which match. Tracked, the text is deleted and the field inserted, both as revisions; with manual markup the text is struck through and the field underlined after it. Not with `at`.", &[]),
            ("occurrence", Number, false, "Which match of `find` to use, counted from 1.", &[]),
            ("at", Number, false, "The offset in the Final text where the cross-reference goes, replacing nothing. Not with `find`.", &[]),
            ("show", Choice, false, "What the field shows, as Word's Cross-reference dialog names it. `number` (the default) is the clause number in relative context (`\\r`): the levels the citing paragraph shares with the target are left out, so 4.2(a) cited from inside 4.2 reads (a). `number-full-context` is the number with every level above it (`\\w`), and `number-no-context` the number of the target's own level (`\\n`). A number drops its trailing period, as Word's does. `text` is the target's text. The stored result is computed from the clause numbers, so it reads right before Word updates fields. A number needs a clause number: a paragraph Word numbers, or one whose label is typed, for which the field shows the typed label (`number-full-context` only when the label is the whole full label).", &["number", "number-full-context", "number-no-context", "text"]),
            ("link", Bool, false, "Whether the field is a hyperlink to the target (`\\h`), as Word inserts it by default. True by default.", &[]),
        ],
    }
    Comment {
        name: "comment",
        summary: "Adds a comment anchored to a range, or to the whole paragraph.",
        trackable: false,
        reversible: false,
        one_of: [],
        example: "{\"op\":\"comment\",\"ref\":\"p42\",\"find\":\"Losses\",\"text\":\"Check this against schedule 2.\"}",
        fields: [
            ("ref", Ref, true, "The paragraph.", &[]),
            ("text", Text, true, "The text of the comment. A newline is a paragraph break of the comment, which has no line break inside a paragraph.", &[]),
            ("initials", Text, false, "The initials shown with the comment. By default the first letters of the author's words.", &[]),
            ("find", Text, false, "The text to find in the paragraph's Final text. It must match once, or `occurrence` says which match. A newline matches a line break of the paragraph.", &[]),
            ("occurrence", Number, false, "Which match of `find` to use, counted from 1.", &[]),
            ("start", Number, false, "The first character of the range, as an offset in the Final text. Not with `find`.", &[]),
            ("end", Number, false, "One past the last character of the range, as an offset in the Final text. Not with `find`.", &[]),
        ],
    }
    Reply {
        name: "reply",
        summary: "Replies to a comment thread.",
        trackable: false,
        reversible: false,
        one_of: [],
        example: "{\"op\":\"reply\",\"comment\":\"c3\",\"text\":\"Agreed.\"}",
        fields: [
            ("comment", Ref, true, "Any comment of the thread, such as `c3`.", &[]),
            ("text", Text, true, "The text of the reply. A newline is a paragraph break.", &[]),
        ],
    }
    Resolve {
        name: "resolve",
        summary: "Resolves a comment thread, or reopens it.",
        trackable: false,
        reversible: false,
        one_of: [],
        example: "{\"op\":\"resolve\",\"comment\":\"c3\"}",
        fields: [
            ("comment", Ref, true, "Any comment of the thread.", &[]),
            ("reopen", Bool, false, "Reopen the thread instead of resolving it.", &[]),
        ],
    }
    EditComment {
        name: "edit-comment",
        summary: "Replaces the text of one of the author's own comments.",
        trackable: false,
        reversible: false,
        one_of: [],
        example: "{\"op\":\"edit-comment\",\"comment\":\"c3\",\"text\":\"Checked.\"}",
        fields: [
            ("comment", Ref, true, "The comment.", &[]),
            ("text", Text, true, "The new text. A newline is a paragraph break.", &[]),
        ],
    }
    DeleteComment {
        name: "delete-comment",
        summary: "Deletes one of the author's own comments, with its replies.",
        trackable: false,
        reversible: false,
        one_of: [],
        example: "{\"op\":\"delete-comment\",\"comment\":\"c3\"}",
        fields: [
            ("comment", Ref, true, "The comment.", &[]),
        ],
    }
    DeleteNote {
        name: "delete-note",
        summary: "Deletes a footnote or endnote, with its reference.",
        trackable: true,
        reversible: true,
        one_of: [],
        example: "{\"op\":\"delete-note\",\"note\":\"fn3\"}",
        fields: [
            ("note", Ref, true, "The note, such as `fn3` or `en2`: its kind and its ordinal.", &[]),
        ],
    }
    Accept {
        name: "accept",
        summary: "Accepts revisions: applies them.",
        trackable: false,
        reversible: false,
        one_of: ["all", "author", "ids"],
        example: "{\"op\":\"accept\",\"author\":\"JD\"}",
        fields: [
            ("all", Bool, false, "Every revision in the document as the batch's earlier operations left it, the revisions they made included.", &[]),
            ("author", Text, false, "Every revision of this author, by name or by the short code the view shows. The author is looked up in the document as the batch's earlier operations left it, so a batch can resolve the revisions it made itself, and a code keeps the meaning the view of the input gave it, unless the batch's own author has that code as their full name, in which case the batch's author wins.", &[]),
            ("ids", NumberList, false, "The revisions with these ids, the numbers after `#` in the view, looked up in the document as the batch's earlier operations left it. A change is resolved whole.", &[]),
        ],
    }
    Reject {
        name: "reject",
        summary: "Rejects revisions: undoes them.",
        trackable: false,
        reversible: false,
        one_of: ["all", "author", "ids"],
        example: "{\"op\":\"reject\",\"ids\":[7,8]}",
        fields: [
            ("all", Bool, false, "Every revision in the document as the batch's earlier operations left it, the revisions they made included.", &[]),
            ("author", Text, false, "Every revision of this author, by name or by the short code the view shows. The author is looked up in the document as the batch's earlier operations left it, so a batch can resolve the revisions it made itself, and a code keeps the meaning the view of the input gave it, unless the batch's own author has that code as their full name, in which case the batch's author wins.", &[]),
            ("ids", NumberList, false, "The revisions with these ids, the numbers after `#` in the view, looked up in the document as the batch's earlier operations left it. A change is resolved whole.", &[]),
        ],
    }
}
