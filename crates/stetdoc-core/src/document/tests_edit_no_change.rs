//! An operation on properties that changes nothing says so (issue #31): a `format`, `paragraph` or `set` that leaves the package
//! byte-identical reports `changed: false` with the `no_change` warning, as an identity `replace` does, and a `clear` entry that
//! names no property of the target is refused, naming the entry.

use super::tests_edit_field_ranges::{edit, open};
use super::*;
use crate::api::error::ErrorCode;
use crate::api::receipt::Receipt;
use crate::api::view::WarningCode;

/// `p1` one run, bold and underlined; `p2` plain, with a bold paragraph mark.
fn marks() -> Document {
    open(concat!(
        r#"<w:p><w:r><w:rPr><w:b/><w:u w:val="single"/></w:rPr><w:t xml:space="preserve">First paragraph.</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:jc w:val="center"/><w:rPr><w:b/></w:rPr></w:pPr><w:r><w:t xml:space="preserve">Second paragraph.</w:t></w:r></w:p>"#,
    ))
}

fn package(doc: &Document) -> Vec<u8> {
    doc.save().unwrap().bytes
}

/// Runs `ops` tracked and untracked; each run must leave the package as it was and say that nothing changed.
fn unchanged(ops: &str) {
    for tracked in [true, false] {
        let mut doc = marks();
        let before = package(&doc);
        let receipt: Receipt = edit(&mut doc, ops, tracked).unwrap();
        assert_eq!(
            package(&doc),
            before,
            "{ops} tracked={tracked} changed the package"
        );
        let op = &receipt.operations[0];
        assert!(!op.changed, "{ops} tracked={tracked}: {}", receipt.text);
        assert!(
            op.warnings.iter().any(|w| w.code == WarningCode::NoChange),
            "{ops}: {:?}",
            op.warnings
        );
        assert!(
            receipt.text.contains("none changed the document"),
            "{ops}: {}",
            receipt.text
        );
        assert!(
            !receipt.text.contains("resolved by a later operation")
                && !receipt.text.contains("applied directly"),
            "{ops}: {}",
            receipt.text
        );
    }
}

#[test]
fn a_property_operation_that_changes_nothing_says_so() {
    for ops in [
        r#"{"op":"format","ref":"p1","bold":true}"#,
        r#"{"op":"format","ref":"p1","bold":true,"underline":"single"}"#,
        r#"{"op":"format","ref":"p1","find":"First","bold":true}"#,
        r#"{"op":"format","ref":"p2","clear":["b"]}"#,
        r#"{"op":"format","ref":"p2","clear":["bold"]}"#,
        r#"{"op":"paragraph","ref":"p2","align":"center"}"#,
        r#"{"op":"paragraph","ref":"p1","clear":["align"]}"#,
        r#"{"op":"set","ref":"p2","target":"paragraph","props":[{"name":"jc","val":"center"}]}"#,
        r#"{"op":"set","ref":"p2","target":"mark","props":[{"name":"b"}]}"#,
    ] {
        unchanged(ops);
    }
}

#[test]
fn an_operation_that_changes_something_still_says_so() {
    let mut doc = marks();
    let receipt = edit(
        &mut doc,
        r#"{"op":"format","ref":"p1","clear":["b"]},{"op":"format","ref":"p1","bold":true,"underline":"single"}"#,
        true,
    )
    .unwrap();
    assert!(receipt.operations[0].changed, "{}", receipt.text);
    assert!(!receipt.text.contains("none changed"), "{}", receipt.text);
}

#[test]
fn a_clear_entry_that_names_no_property_of_the_target_is_refused() {
    for (ops, named) in [
        (
            r#"{"op":"format","ref":"p1","clear":["zzzNotAProperty"]}"#,
            "zzzNotAProperty",
        ),
        (
            r#"{"op":"format","ref":"p1","clear":["b","zzzNotAProperty"]}"#,
            "zzzNotAProperty",
        ),
        (r#"{"op":"format","ref":"p1","clear":["jc"]}"#, "jc"),
        (r#"{"op":"paragraph","ref":"p2","clear":["b"]}"#, "`b`"),
        (r#"{"op":"paragraph","ref":"p2","clear":["bold"]}"#, "bold"),
    ] {
        let mut doc = marks();
        let before = package(&doc);
        let error = edit(&mut doc, ops, true).err().unwrap();
        assert_eq!(error.code(), ErrorCode::InvalidPayload, "{ops}: {error}");
        assert!(error.message().contains(named), "{ops}: {error}");
        assert_eq!(package(&doc), before);
    }
}
