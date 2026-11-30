//! A `set` that only clears (issue #32): `props` may be empty or left out when `clear` names what to remove, for every target,
//! so a paragraph mark's run properties can be emptied and a following `merge` keeps the first paragraph's empty mark.

use super::tests_edit_field_ranges::{edit, main_xml, open};
use super::*;
use crate::api::error::ErrorCode;
use crate::api::view::WarningCode;

/// `p1` with no mark properties, `p2` with a bold mark and centred, then a one-row table whose cell is shaded.
fn marks() -> Document {
    open(concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">Kept paragraph.</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:jc w:val="center"/><w:rPr><w:b/></w:rPr></w:pPr><w:r><w:rPr><w:i/></w:rPr><w:t xml:space="preserve">Joined paragraph.</w:t></w:r></w:p>"#,
        r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/><w:jc w:val="center"/></w:tblPr><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid>"#,
        r#"<w:tr><w:trPr><w:cantSplit/></w:trPr><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/><w:shd w:val="clear" w:fill="FF0000"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t>Cell.</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
        r#"<w:p><w:r><w:t>After.</w:t></w:r></w:p>"#,
    ))
}

#[test]
fn a_set_that_only_clears_empties_a_paragraph_mark() {
    for ops in [
        r#"{"op":"set","ref":"p2","target":"mark","clear":["b"]}"#,
        r#"{"op":"set","ref":"p2","target":"mark","props":[],"clear":["w:b"]}"#,
    ] {
        for tracked in [false, true] {
            let mut doc = marks();
            let receipt = edit(&mut doc, ops, tracked).unwrap();
            assert!(receipt.operations[0].changed, "{}", receipt.text);
            if tracked {
                edit(&mut doc, r#"{"op":"accept","all":true}"#, true).unwrap();
            }
            let xml = main_xml(&doc);
            assert!(!xml.contains("<w:b/>"), "{ops} tracked={tracked}: {xml}");
            assert!(xml.contains(r#"<w:jc w:val="center"/>"#), "{xml}");
            assert!(doc.check().ok, "{:?}", doc.check());
        }
    }
}

#[test]
fn a_merge_after_clearing_the_second_mark_keeps_the_first_paragraphs_empty_mark() {
    let mut doc = marks();
    edit(
        &mut doc,
        r#"{"op":"set","ref":"p2","target":"mark","clear":["b"]},{"op":"merge","ref":"p1"}"#,
        false,
    )
    .unwrap();
    let xml = main_xml(&doc);
    let start = xml.find("<w:body>").unwrap();
    let first = &xml[start..xml[start..].find("</w:p>").unwrap() + start];
    assert!(
        first.contains("Kept paragraph.") && first.contains("Joined paragraph."),
        "{xml}"
    );
    assert!(!first.contains("<w:b/>"), "{first}");
}

#[test]
fn every_target_takes_a_set_that_only_clears() {
    for (ops, gone) in [
        (
            r#"{"op":"set","ref":"p2","clear":["jc"]}"#,
            r#"<w:jc w:val="center"/><w:rPr>"#,
        ),
        (
            r#"{"op":"set","ref":"p2","target":"run","find":"Joined","clear":["i"]}"#,
            "<w:i/></w:rPr><w:t xml:space=\"preserve\">Joined",
        ),
        (
            r#"{"op":"set","ref":"t1","clear":["jc"]}"#,
            r#"<w:jc w:val="center"/></w:tblPr>"#,
        ),
        (
            r#"{"op":"set","ref":"r1","clear":["cantSplit"]}"#,
            "<w:cantSplit/>",
        ),
        (
            r#"{"op":"set","ref":"r1","cell":1,"clear":["shd"]}"#,
            "FF0000",
        ),
    ] {
        let mut doc = marks();
        assert!(main_xml(&doc).contains(gone), "{ops}");
        edit(&mut doc, ops, false).unwrap();
        assert!(!main_xml(&doc).contains(gone), "{ops}: {}", main_xml(&doc));
        assert!(doc.check().ok, "{ops}: {:?}", doc.check());
    }
}

#[test]
fn a_set_that_names_nothing_is_refused_and_a_clear_of_nothing_there_is_no_change() {
    let mut doc = marks();
    for ops in [
        r#"{"op":"set","ref":"p2"}"#,
        r#"{"op":"set","ref":"p2","props":[]}"#,
        r#"{"op":"set","ref":"p2","clear":[]}"#,
    ] {
        let json = format!(r#"{{"base":"{}","ops":[{ops}]}}"#, doc.base());
        let error = crate::api::batch::Batch::parse(&json, &crate::api::limits::Limits::default())
            .err()
            .unwrap();
        assert_eq!(error.code(), ErrorCode::InvalidPayload, "{ops}: {error}");
        assert!(error.message().contains("names no property"), "{error}");
    }
    // A name that is no property of the target is refused, naming it (issue #31).
    for (ops, named) in [
        (
            r#"{"op":"set","ref":"p2","target":"paragraph","clear":["b"]}"#,
            "`b`",
        ),
        (
            r#"{"op":"set","ref":"p2","target":"mark","clear":["jc"]}"#,
            "`jc`",
        ),
    ] {
        let error = edit(&mut doc, ops, true).err().unwrap();
        assert_eq!(error.code(), ErrorCode::InvalidPayload, "{ops}");
        assert!(error.message().contains(named), "{ops}: {error}");
    }
    // Clearing a property that is not there changes nothing, and says so.
    let receipt = edit(
        &mut doc,
        r#"{"op":"set","ref":"p1","target":"mark","clear":["b"]}"#,
        true,
    )
    .unwrap();
    assert!(!receipt.operations[0].changed, "{}", receipt.text);
    assert!(
        receipt.operations[0]
            .warnings
            .iter()
            .any(|w| w.code == WarningCode::NoChange)
    );
}
