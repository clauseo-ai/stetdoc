//! Batch-local names (issue #36, decision 0030): an operation that creates blocks names them with `as`, and a later operation
//! of the same batch names them as `$name`. A name is bound to its block, so later inserts and splits do not move it.

use super::tests_edit::{batch, stamp};
use super::tests_edit_field_ranges::{edit, main_xml, open};
use crate::api::edit::Edit;
use crate::api::error::ErrorCode;

fn para(text: &str) -> String {
    format!(r#"<w:p><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#)
}

fn three() -> String {
    format!("{}{}{}", para("One."), para("Two."), para("Three."))
}

/// The `w:rPr` of the run that holds `text`, or "" for none.
fn rpr_of(xml: &str, text: &str) -> String {
    let at = xml
        .find(&format!(">{text}</w:t>"))
        .unwrap_or_else(|| panic!("no {text}: {xml}"));
    let run = xml[..at].rfind("<w:r>").unwrap();
    let head = &xml[run..at];
    match (head.find("<w:rPr>"), head.find("</w:rPr>")) {
        (Some(a), Some(b)) => head[a + "<w:rPr>".len()..b].to_string(),
        _ => String::new(),
    }
}

#[test]
fn inserted_paragraphs_are_formatted_one_by_one_in_the_same_batch() {
    let ops = concat!(
        r#"{"op":"insert","ref":"p1","place":"after","paragraphs":[{"text":"Bold one.","as":"first"},"Plain.",{"text":"Italic one.","as":"third"}]},"#,
        r#"{"op":"insert","ref":"$first","place":"before","paragraphs":["Before them."]},"#,
        r#"{"op":"format","ref":"$first","bold":true},"#,
        r#"{"op":"format","ref":"$third","italic":true}"#,
    );
    for tracked in [false, true] {
        let mut doc = open(&three());
        let receipt = edit(&mut doc, ops, tracked).unwrap();
        let xml = main_xml(&doc);
        assert!(rpr_of(&xml, "Bold one.").contains("<w:b/>"), "{xml}");
        assert!(rpr_of(&xml, "Italic one.").contains("<w:i/>"), "{xml}");
        assert_eq!(rpr_of(&xml, "Plain."), "", "{xml}");
        assert_eq!(rpr_of(&xml, "Before them."), "", "{xml}");
        // The receipt gives each name the ref its block got, and the text says so.
        let names = &receipt.operations[0].names;
        assert_eq!(names.len(), 2);
        let first = names["first"].clone().unwrap();
        assert!(
            receipt.text.contains(&format!("$first is {first}")),
            "{}",
            receipt.text
        );
        assert!(super::tests_edit::final_text(&doc, &first).starts_with("Bold one."));
        assert!(doc.check().ok, "{:?}", doc.check());
    }
}

#[test]
fn a_split_names_the_new_paragraph_at_offset_0_in_the_middle_and_at_the_end() {
    for (at, named, kept) in [(0, "", "One."), (3, ".", "One"), (4, "", "One.")] {
        let mut doc = open(&three());
        let ops = format!(
            r#"{{"op":"split","ref":"p1","at":{at},"as":"cut"}},{{"op":"paragraph","ref":"$cut","align":"center"}}"#
        );
        let receipt = edit(&mut doc, &ops, false).unwrap();
        let cut = receipt.operations[0].names["cut"].clone().unwrap();
        assert_eq!(super::tests_edit::final_text(&doc, &cut), named, "at {at}");
        assert_eq!(super::tests_edit::final_text(&doc, "p1"), kept, "at {at}");
        let xml = main_xml(&doc);
        assert_eq!(xml.matches(r#"<w:jc w:val="center"/>"#).count(), 1, "{xml}");
    }
}

#[test]
fn a_new_row_and_the_paragraphs_of_its_cells_take_names() {
    let cell = |t: &str| {
        format!(
            r#"<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr>{}</w:tc>"#,
            para(t)
        )
    };
    let body = format!(
        r#"{}<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid><w:tr>{}{}</w:tr></w:tbl>{}"#,
        para("Before."),
        cell("A1"),
        cell("B1"),
        para("After.")
    );
    let ops = concat!(
        r#"{"op":"row","ref":"r1","action":"insert","as":"row","cells":[[{"text":"Head.","as":"head"},"Body."],"x"]},"#,
        r#"{"op":"format","ref":"$head","bold":true},"#,
        r#"{"op":"set","ref":"$row","props":[{"name":"cantSplit"}]}"#,
    );
    let mut doc = open(&body);
    let receipt = edit(&mut doc, ops, true).unwrap();
    let xml = main_xml(&doc);
    assert!(rpr_of(&xml, "Head.").contains("<w:b/>"), "{xml}");
    assert_eq!(rpr_of(&xml, "Body."), "", "{xml}");
    assert!(xml.contains("<w:cantSplit/>"), "{xml}");
    let names = &receipt.operations[0].names;
    assert!(
        names["row"].as_deref().is_some_and(|r| r.starts_with('r')),
        "{names:?}"
    );
    assert!(doc.check().ok, "{:?}", doc.check());
}

#[test]
fn a_name_must_be_declared_once_before_it_is_used_and_spelt_as_a_name() {
    let doc = open(&three());
    for (ops, said) in [
        (
            r#"{"op":"format","ref":"$later","bold":true},{"op":"insert","ref":"p1","place":"after","paragraphs":[{"text":"x","as":"later"}]}"#,
            "no earlier operation",
        ),
        (
            r#"{"op":"insert","ref":"p1","place":"after","paragraphs":[{"text":"x","as":"a"},{"text":"y","as":"a"}]}"#,
            "declared twice",
        ),
        (
            r#"{"op":"insert","ref":"p1","place":"after","paragraphs":[{"text":"x","as":"Bad Name"}]}"#,
            "is not a name",
        ),
        (
            r#"{"op":"insert","ref":"p1","place":"after","paragraphs":[{"text":"x","as":"$a"}]}"#,
            "is not a name",
        ),
        (
            r#"{"op":"split","ref":"p1","at":1,"as":"s"},{"op":"format","ref":"$s","bold":true},{"op":"split","ref":"p2","at":1,"as":"s"}"#,
            "declared twice",
        ),
        (
            r#"{"op":"insert","ref":"p1","place":"after","paragraphs":[{"text":"x","sa":"a"}]}"#,
            "",
        ),
    ] {
        let json = format!(r#"{{"base":"{}","ops":[{ops}]}}"#, doc.base());
        let error = crate::api::batch::Batch::parse(&json, &crate::api::limits::Limits::default())
            .err()
            .unwrap_or_else(|| panic!("{ops} was accepted"));
        assert_eq!(error.code(), ErrorCode::InvalidPayload, "{ops}: {error}");
        assert!(error.message().contains(said), "{ops}: {error}");
    }
}

#[test]
fn a_name_whose_block_was_removed_is_stale() {
    let mut doc = open(&three());
    let error = edit(
        &mut doc,
        r#"{"op":"insert","ref":"p1","place":"after","paragraphs":[{"text":"Gone.","as":"gone"}]},{"op":"delete","ref":"$gone"},{"op":"format","ref":"$gone","bold":true}"#,
        false,
    )
    .err()
    .unwrap();
    assert_eq!(error.code(), ErrorCode::StaleRef, "{error}");
    assert_eq!(error.op_index(), Some(2));
}

#[test]
fn a_scope_admits_the_blocks_its_operations_named_and_no_name_itself() {
    let ops = r#"{"op":"insert","ref":"p1","place":"after","paragraphs":[{"text":"New.","as":"new"}]},{"op":"format","ref":"$new","bold":true},{"op":"accept","all":true}"#;
    let mut doc = open(&three());
    let b = batch(&doc, ops);
    doc.edit(Edit::ops(b, stamp()).scope(vec!["p1".to_string()]))
        .unwrap();
    assert!(rpr_of(&main_xml(&doc), "New.").contains("<w:b/>"));
    // An input block outside the scope is still refused.
    let mut doc = open(&three());
    let b = batch(
        &doc,
        r#"{"op":"insert","ref":"p1","place":"after","paragraphs":[{"text":"New.","as":"new"}]},{"op":"format","ref":"p3","bold":true}"#,
    );
    let error = doc
        .edit(Edit::ops(b, stamp()).scope(vec!["p1".to_string()]))
        .err()
        .unwrap();
    assert_eq!(error.code(), ErrorCode::ScopeViolation, "{error}");
    // A scope names the input, never a name of the batch.
    let mut doc = open(&three());
    let b = batch(
        &doc,
        r#"{"op":"insert","ref":"p1","place":"after","paragraphs":[{"text":"New.","as":"new"}]}"#,
    );
    let error = doc
        .edit(Edit::ops(b, stamp()).scope(vec!["$new".to_string()]))
        .err()
        .unwrap();
    assert_eq!(error.code(), ErrorCode::InvalidPayload, "{error}");
}

#[test]
fn a_dry_run_lists_the_names_without_refs() {
    let mut doc = open(&three());
    let b = batch(
        &doc,
        r#"{"op":"insert","ref":"p1","place":"after","paragraphs":[{"text":"New.","as":"new"}]},{"op":"format","ref":"$new","bold":true}"#,
    );
    let receipt = doc.edit(Edit::ops(b, stamp()).dry_run()).unwrap();
    assert_eq!(receipt.operations[0].names["new"], None);
    assert!(receipt.text.contains("$new is new"), "{}", receipt.text);
}

#[test]
fn a_cell_given_as_an_empty_list_still_takes_its_place_in_the_order_of_names() {
    let cell = |t: &str| {
        format!(
            r#"<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr>{}</w:tc>"#,
            para(t)
        )
    };
    let body = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid><w:tr>{}{}</w:tr></w:tbl>{}"#,
        cell("A1"),
        cell("B1"),
        para("After.")
    );
    let mut doc = open(&body);
    edit(
        &mut doc,
        r#"{"op":"row","ref":"r1","action":"insert","cells":[[],[{"text":"Second.","as":"second"}]]},{"op":"format","ref":"$second","bold":true}"#,
        false,
    )
    .unwrap();
    assert!(rpr_of(&main_xml(&doc), "Second.").contains("<w:b/>"));
}
