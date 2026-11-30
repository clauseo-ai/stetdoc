//! A scope and an `accept` or `reject` in the same batch (issue #29). An in-batch accept by `all` or by author takes every
//! revision that the batch's admitted operations made, on the blocks they created as well, and the scope guard counts only the
//! blocks whose XML changed.

use super::tests_edit::*;
use super::tests_edit_field_ranges::{main_xml, open};
use super::*;
use crate::api::edit::Edit;

fn para(text: &str) -> String {
    format!(r#"<w:p><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#)
}

fn cell(text: &str) -> String {
    format!(
        r#"<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr>{}</w:tc>"#,
        para(text)
    )
}

/// A body paragraph, a 2x2 table, then a paragraph.
fn para_table_para() -> String {
    let row = |a: &str, b: &str| format!("<w:tr>{}{}</w:tr>", cell(a), cell(b));
    format!(
        r#"{}<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>{}{}</w:tbl>{}"#,
        para("Alpha"),
        row("A1", "B1"),
        row("A2", "B2"),
        para("Omega")
    )
}

fn scoped(
    doc: &mut Document,
    scope: &str,
    ops: &str,
) -> Result<crate::api::receipt::Receipt, StetError> {
    let b = batch(doc, ops);
    doc.edit(Edit::ops(b, stamp()).scope(vec![scope.to_string()]))
}

fn revisions(doc: &Document) -> usize {
    doc.revisions(&RevisionFilter::default()).unwrap().len()
}

#[test]
fn an_accept_under_a_scope_takes_the_revisions_on_the_blocks_the_batch_created() {
    for (action, kept) in [("accept", "Beta"), ("reject", "")] {
        let mut doc = open(&para_table_para());
        let receipt = scoped(
            &mut doc,
            "p1",
            &format!(
                r#"{{"op":"insert","ref":"p1","place":"after","paragraphs":["","Beta"]}},{{"op":"{action}","all":true}}"#
            ),
        )
        .unwrap();
        assert_eq!(revisions(&doc), 0, "{action}: {}", receipt.text);
        assert!(
            !receipt.text.contains("resolved nothing"),
            "{}",
            receipt.text
        );
        let xml = main_xml(&doc);
        assert!(
            !xml.contains("<w:ins ") && !xml.contains("<w:del "),
            "{xml}"
        );
        assert_eq!(xml.contains("Beta"), !kept.is_empty(), "{action}: {xml}");
        assert!(doc.check().ok, "{action}");
    }
    // By author, the same.
    let mut doc = open(&para_table_para());
    scoped(
        &mut doc,
        "p1",
        r#"{"op":"insert","ref":"p1","place":"after","paragraphs":["","Beta"]},{"op":"accept","author":"Clauseo"}"#,
    )
    .unwrap();
    assert_eq!(revisions(&doc), 0);
}

#[test]
fn an_accept_under_a_scope_still_leaves_the_revisions_outside_it() {
    let mut doc = open(&format!("{}{}{}", para("One"), para("Two"), para("Three")));
    run(
        &mut doc,
        r#"{"op":"replace","ref":"p3","find":"Three","with":"Third"}"#,
    );
    let receipt = scoped(
        &mut doc,
        "p1",
        r#"{"op":"insert","ref":"p1","place":"after","paragraphs":["Between"]},{"op":"accept","all":true}"#,
    )
    .unwrap();
    // The deletion and the insertion in p3 stay; the batch's own new paragraph is accepted.
    assert_eq!(revisions(&doc), 2, "{}", receipt.text);
    assert!(main_xml(&doc).contains("Between"));
}

#[test]
fn a_deletion_accepted_under_a_scope_is_not_refused_for_the_next_paragraph() {
    let body = format!(
        "{}{}{}{}",
        para("One"),
        para("Two"),
        para("Three"),
        para("Four")
    );
    let mut doc = open(&body);
    let receipt = scoped(
        &mut doc,
        "p2",
        r#"{"op":"delete","ref":"p2"},{"op":"accept","all":true}"#,
    )
    .unwrap();
    assert_eq!(revisions(&doc), 0, "{}", receipt.text);
    let xml = main_xml(&doc);
    assert!(!xml.contains("Two"), "{xml}");
    assert!(xml.contains("Three") && xml.contains("Four"), "{xml}");
    // A batch that does change p3 is still refused.
    let mut doc = open(&body);
    let error = scoped(
        &mut doc,
        "p2",
        r#"{"op":"delete","ref":"p2"},{"op":"replace","ref":"p3","find":"Three","with":"3"}"#,
    )
    .err()
    .unwrap();
    assert_eq!(
        error.code(),
        crate::api::error::ErrorCode::ScopeViolation,
        "{error}"
    );
}

#[test]
fn a_receipt_says_a_later_operation_resolved_revisions_only_when_one_did() {
    // The format of the batch's own new text writes no revision, and nothing after it resolves one.
    let mut doc = open(&format!("{}{}", para("Alpha one"), para("Two")));
    let receipt = run(
        &mut doc,
        r#"{"op":"replace","ref":"p1","find":"Alpha","with":"Beta"},{"op":"format","ref":"p1","find":"Beta","bold":true}"#,
    );
    assert!(
        receipt
            .text
            .contains("1 format p1: changed the document and wrote no revision"),
        "{}",
        receipt.text
    );
    // An accept that takes them is named.
    let mut doc = open(&format!("{}{}", para("Alpha one"), para("Two")));
    let receipt = run(
        &mut doc,
        r#"{"op":"replace","ref":"p1","find":"Alpha","with":"Beta"},{"op":"accept","all":true}"#,
    );
    assert!(
        receipt
            .text
            .contains("0 replace p1: its revisions were resolved by a later operation"),
        "{}",
        receipt.text
    );
}
