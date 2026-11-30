//! A simple field with no text (issue #46): `<w:fldSimple w:instr=" PAGE "/>`, or one that holds only an empty run
//! (`<w:r><w:t/></w:r>`). A range, paragraph or row deletion that holds it removes it, as it removes a simple field with a
//! result. Tracked, the field is written as a complex field whose runs are all deleted, with the empty run between its
//! separator and its end: accepting removes the field, and rejecting gives back that complex field. Each edit is checked
//! tracked and accepted, tracked and rejected, and untracked.

use super::tests_edit::*;
use super::tests_edit_field_ranges::{edit, every_way_rejecting_to, main_xml, open, shape, wr};

const SELF_CLOSING: &str = r#"<w:fldSimple w:instr=" PAGE "/>"#;
const EMPTY_RUN: &str = r#"<w:fldSimple w:instr=" PAGE "><w:r><w:t/></w:r></w:fldSimple>"#;

/// The complex field a tracked deletion of `field` gives back once rejected: begin, code, separator, the field's content and
/// end, each in a run of its own.
fn unfolded(field: &str) -> String {
    let content = if field == EMPTY_RUN {
        "<w:r><w:t/></w:r>"
    } else {
        ""
    };
    format!(
        concat!(
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> PAGE </w:instrText></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>{}<w:r><w:fldChar w:fldCharType="end"/></w:r>"#
        ),
        content
    )
}

/// `Lead.` (`p1`), `Target {field} end.` (`p2`), `Tail.` (`p3`), a table of `Target {field} end.` (`r1`, `p4`) above
/// `Other.` (`r2`, `p5`), then `Last.` (`p6`) and `Final {field} end.` (`p7`), the body's last paragraph.
fn fixture(field: &str, unfolded_in: Option<usize>) -> String {
    let target = |n: usize| {
        let f = if unfolded_in == Some(n) {
            unfolded(field)
        } else {
            field.to_string()
        };
        format!(
            "{}{f}{}",
            wr(if n == 7 { "Final " } else { "Target " }),
            wr(" end.")
        )
    };
    let row = |inner: &str| format!("<w:tr><w:tc><w:tcPr/><w:p>{inner}</w:p></w:tc></w:tr>");
    format!(
        r#"<w:p>{}</w:p><w:p>{}</w:p><w:p>{}</w:p><w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>{}{}</w:tbl><w:p>{}</w:p><w:p>{}</w:p>"#,
        wr("Lead."),
        target(2),
        wr("Tail."),
        row(&target(4)),
        row(&wr("Other.")),
        wr("Last."),
        target(7),
    )
}

#[test]
fn a_deletion_that_holds_a_simple_field_with_no_text_removes_it() {
    for field in [SELF_CLOSING, EMPTY_RUN] {
        let body = fixture(field, None);
        let kept = "{=PAGE|}";
        let target = format!("Target {kept} end.");
        let last = format!("Final {kept} end.");
        for (ops, at, want) in [
            (
                r#"{"op":"delete","ref":"p2"}"#,
                2,
                format!("Lead. / Tail. / {target} / Other. / Last. / {last}"),
            ),
            (
                r#"{"op":"delete","ref":"p2","start":0,"end":12}"#,
                2,
                format!("Lead. /  / Tail. / {target} / Other. / Last. / {last}"),
            ),
            (
                r#"{"op":"delete","ref":"p2","start":3,"end":9}"#,
                2,
                format!("Lead. / Tarnd. / Tail. / {target} / Other. / Last. / {last}"),
            ),
            (
                r#"{"op":"row","ref":"r1","action":"delete"}"#,
                4,
                format!("Lead. / Target {kept} end. / Tail. / Other. / Last. / {last}"),
            ),
            (
                r#"{"op":"delete","ref":"p7"}"#,
                7,
                format!("Lead. / {target} / Tail. / {target} / Other. / Last."),
            ),
        ] {
            let label = format!("{field}: {ops}");
            let doc = every_way_rejecting_to(&body, &fixture(field, Some(at)), ops, &want);
            // Tracked, the deleted field is a complex field in a deletion, and accepting removes it.
            let xml = main_xml(&doc);
            assert_eq!(xml.matches("<w:fldSimple").count(), 2, "{label}: {xml}");
            assert_eq!(xml.matches("<w:delInstrText").count(), 1, "{label}: {xml}");
            let mut accepted = open(&body);
            edit(&mut accepted, ops, true).unwrap();
            run(&mut accepted, r#"{"op":"accept","all":true}"#);
            let xml = main_xml(&accepted);
            assert!(
                !xml.contains("fldChar"),
                "{label}: the deleted field is left after accepting: {xml}"
            );
            assert_eq!(shape(&accepted), want, "{label}");
        }
    }
}
