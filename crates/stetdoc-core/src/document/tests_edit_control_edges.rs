//! An insertion at the start or the end of a read-only inline content control (locked against editing, bound to data or
//! showing its placeholder) lands outside the control, before or after it, tracked and then accepted, and untracked, as beside
//! an unlocked control (issue #26), and a split there cuts outside it (decision 0021). An insertion strictly inside such a control, and an edit of its text, stay
//! `readonly_region`, but for an untracked replacement of exactly a placeholder, which fills it (decision 0029). This is the
//! edge rule fields and simple fields follow (`Compiler::check_gap`).

use super::tests_edit_field_ranges::{every_way, refused_both_ways, wr};

/// The properties of each kind of control, after its id: unlocked, then the read-only kinds. A control is bound to data by
/// `w:dataBinding`, which Word 2007 writes, or by `w15:dataBinding`, which Word 2013 and later write (issue #47).
const KINDS: [(&str, &str); 6] = [
    ("unlocked", ""),
    ("placeholder", "<w:showingPlcHdr/>"),
    (
        "data-bound",
        r#"<w:dataBinding w:xpath="/root/value" w:storeItemID="{00000000-0000-0000-0000-000000000001}"/>"#,
    ),
    ("data-bound w15", W15_BINDING),
    ("contentLocked", r#"<w:lock w:val="contentLocked"/>"#),
    ("sdtContentLocked", r#"<w:lock w:val="sdtContentLocked"/>"#),
];

/// A `w15:dataBinding`, declaring its own prefix.
const W15_BINDING: &str = concat!(
    r#"<w15:dataBinding xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml" w:xpath="/root/value" "#,
    r#"w:storeItemID="{00000000-0000-0000-0000-000000000001}"/>"#
);

/// `Lead [Value] tail`, `Value` (offsets 5 to 10) an inline content control with the properties `props`.
fn fixture(props: &str) -> String {
    // The schema puts `w:id` before `w:lock`, `w:showingPlcHdr` and `w:dataBinding`.
    format!(
        r#"<w:p>{}<w:sdt><w:sdtPr><w:id w:val="5"/>{props}</w:sdtPr><w:sdtContent>{}</w:sdtContent></w:sdt>{}</w:p>"#,
        wr("Lead "),
        wr("Value"),
        wr(" tail")
    )
}

fn insert(at: usize) -> String {
    format!(r#"{{"op":"replace","ref":"p1","start":{at},"end":{at},"with":"X"}}"#)
}

#[test]
fn an_insertion_at_a_read_only_controls_start_or_end_lands_outside_it() {
    for (_, props) in KINDS {
        let body = fixture(props);
        for (at, want) in [
            (5, "Lead X[Value] tail"),
            (10, "Lead [Value]X tail"),
            (11, "Lead [Value] Xtail"),
        ] {
            every_way(&body, &insert(at), want);
        }
        // A replacement that starts right after the control, or ends right before it.
        every_way(
            &body,
            r#"{"op":"replace","ref":"p1","start":10,"end":15,"with":" end"}"#,
            "Lead [Value] end",
        );
        every_way(
            &body,
            r#"{"op":"replace","ref":"p1","start":0,"end":5,"with":"First "}"#,
            "First [Value] tail",
        );
    }
}

#[test]
fn an_edit_inside_a_read_only_control_stays_refused() {
    let exact = r#"{"op":"replace","ref":"p1","start":5,"end":10,"with":"Q"}"#;
    for (kind, props) in KINDS.iter().skip(1) {
        let body = fixture(props);
        refused_both_ways(&body, &insert(7));
        if *kind == "placeholder" {
            // An untracked replacement of exactly the placeholder fills it (decision 0029); tracked it stays refused.
            let mut doc = super::tests_edit_field_ranges::open(&body);
            let e = super::tests_edit_field_ranges::edit(&mut doc, exact, true)
                .err()
                .unwrap();
            assert_eq!(e.code(), crate::api::error::ErrorCode::ReadonlyRegion);
            super::tests_edit_field_ranges::edit(&mut doc, exact, false).unwrap();
        } else {
            refused_both_ways(&body, exact);
        }
        refused_both_ways(
            &body,
            r#"{"op":"replace","ref":"p1","start":4,"end":11,"with":"Q"}"#,
        );
    }
}

/// Decision 0021: `split` cuts at the start or the end of a read-only control, outside it, tracked and untracked, and rejecting
/// gives the paragraph back. A cut strictly inside stays refused.
#[test]
fn a_split_at_a_read_only_controls_start_or_end_cuts_outside_it() {
    use super::tests_edit::run;
    use super::tests_edit_field_ranges::{edit, main_xml, merged, open};
    for (_, props) in KINDS.iter().skip(1) {
        let body = fixture(props);
        for before in ["Value", " tail"] {
            let ops = format!(r#"{{"op":"split","ref":"p1","before":"{before}"}}"#);
            for tracked in [true, false] {
                let mut doc = open(&body);
                edit(&mut doc, &ops, tracked).unwrap_or_else(|e| panic!("{ops}: {e}"));
                assert!(doc.check().ok, "{ops}: {:?}", doc.check());
                let xml = main_xml(&doc);
                assert_eq!(
                    xml.matches("<w:p>").count() + xml.matches("<w:p ").count(),
                    2,
                    "{xml}"
                );
                assert_eq!(xml.matches("<w:sdt>").count(), 1, "{xml}");
                if tracked {
                    run(&mut doc, r#"{"op":"reject","all":true}"#);
                    assert_eq!(merged(&main_xml(&doc)), merged(&main_xml(&open(&body))));
                }
            }
        }
        refused_both_ways(&body, r#"{"op":"split","ref":"p1","before":"lue"}"#);
    }
}

/// A block control and a control in a table row, bound by `w15:dataBinding`, are read-only as one bound by `w:dataBinding`
/// is: their text, the format of their runs and paragraphs, the paragraph and the row are refused, and `view` counts the
/// paragraph as read-only and marks the inline control as bound (issue #47). The row is refused tracked.
#[test]
fn a_control_bound_by_w15_data_binding_is_read_only() {
    use super::tests_edit_field_ranges::open;
    use crate::api::view::ViewSpec;
    for binding in [KINDS[2].1, W15_BINDING] {
        let control = |content: &str| {
            format!(
                r#"<w:sdt><w:sdtPr><w:id w:val="10"/>{binding}</w:sdtPr><w:sdtContent>{content}</w:sdtContent></w:sdt>"#
            )
        };
        let block = format!(
            "<w:p>{}</w:p>{}<w:p>{}</w:p>",
            wr("Lead."),
            control(&format!("<w:p>{}</w:p>", wr("Bound block."))),
            wr("Tail.")
        );
        for ops in [
            r#"{"op":"replace","ref":"p2","start":0,"end":5,"with":"Edited"}"#,
            r#"{"op":"format","ref":"p2","bold":true}"#,
            r#"{"op":"paragraph","ref":"p2","align":"center"}"#,
            r#"{"op":"delete","ref":"p2"}"#,
        ] {
            refused_both_ways(&block, ops);
        }
        let view = open(&block).view(&ViewSpec::default()).unwrap().text;
        assert!(view.contains("1 read-only paragraph"), "{view}");

        let inline = format!(
            "<w:p>{}{}{}</w:p>",
            wr("Lead "),
            control(&wr("Bound")),
            wr(" tail.")
        );
        refused_both_ways(
            &inline,
            r#"{"op":"format","ref":"p1","start":5,"end":10,"bold":true}"#,
        );
        let view = open(&inline).view(&ViewSpec::default()).unwrap().text;
        assert!(view.contains(r#"{ctl rich bound "Bound"}"#), "{view}");

        let cell = |content: &str| {
            format!(
                "<w:tc><w:tcPr><w:tcW w:w=\"4800\" w:type=\"dxa\"/></w:tcPr><w:p>{content}</w:p></w:tc>"
            )
        };
        let table = format!(
            r#"<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="4800"/></w:tblGrid><w:tr>{}</w:tr><w:tr>{}</w:tr></w:tbl><w:p/>"#,
            cell(&control(&wr("Bound"))),
            cell(&wr("Other."))
        );
        // A tracked deletion of the row is refused. An untracked one removes the row and the control with it, for either
        // binding, as before.
        let mut doc = open(&table);
        let e = super::tests_edit_field_ranges::edit(
            &mut doc,
            r#"{"op":"row","ref":"r1","action":"delete"}"#,
            true,
        )
        .expect_err("a tracked deletion of the row is refused");
        assert_eq!(
            e.code(),
            crate::api::error::ErrorCode::ReadonlyRegion,
            "{e}"
        );
    }
}
