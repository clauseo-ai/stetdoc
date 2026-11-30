//! A `row` insert whose `cells` entry is a list of paragraphs (issue #35, decision 0027). A bare string keeps its meaning: one
//! paragraph, where a newline is a line break.

use super::tests_edit_field_ranges::{edit, main_xml, open};
use crate::api::error::ErrorCode;

fn cell(text: &str) -> String {
    format!(
        r#"<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p></w:tc>"#
    )
}

fn table() -> String {
    format!(
        r#"<w:p><w:r><w:t>Before.</w:t></w:r></w:p><w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid><w:tr>{}{}</w:tr></w:tbl><w:p><w:r><w:t>After.</w:t></w:r></w:p>"#,
        cell("A1"),
        cell("B1")
    )
}

/// The texts of the paragraphs of each cell of the table's rows, as `A|B` per row and ` / ` between paragraphs.
fn cells(xml: &str) -> Vec<String> {
    let xml = xml.replace("<w:p/>", "<w:p></w:p>");
    let mut rows = Vec::new();
    for row in xml.split("<w:tr>").skip(1) {
        let row = row.split("</w:tr>").next().unwrap();
        let shown: Vec<String> = row
            .split("<w:tc>")
            .skip(1)
            .map(|c| {
                c.split("</w:p>")
                    .filter(|p| p.contains("<w:p"))
                    .map(|p| {
                        p.split("<w:t")
                            .skip(1)
                            .filter_map(|t| t.split_once('>').map(|(_, rest)| rest))
                            .map(|t| t.split('<').next().unwrap())
                            .collect::<String>()
                    })
                    .collect::<Vec<_>>()
                    .join(" / ")
            })
            .collect();
        rows.push(shown.join("|"));
    }
    rows
}

#[test]
fn a_cell_given_as_paragraphs_gets_one_paragraph_for_each() {
    let ops =
        r#"{"op":"row","ref":"r1","action":"insert","cells":[["New A1.","","New A2."],"New B."]}"#;
    for tracked in [false, true] {
        let mut doc = open(&table());
        edit(&mut doc, ops, tracked).unwrap();
        assert!(doc.check().ok, "{:?}", doc.check());
        if tracked {
            edit(&mut doc, r#"{"op":"accept","all":true}"#, true).unwrap();
        }
        assert_eq!(
            cells(&main_xml(&doc)),
            ["A1|B1", "New A1. /  / New A2.|New B."],
            "tracked={tracked}: {}",
            main_xml(&doc)
        );
    }
    // Rejected, the source comes back.
    let mut doc = open(&table());
    let source = main_xml(&doc);
    edit(&mut doc, ops, true).unwrap();
    edit(&mut doc, r#"{"op":"reject","all":true}"#, true).unwrap();
    assert_eq!(main_xml(&doc), source);
}

#[test]
fn a_bare_string_is_still_one_paragraph_with_line_breaks_and_an_empty_list_one_empty_paragraph() {
    let mut doc = open(&table());
    edit(
        &mut doc,
        r#"{"op":"row","ref":"r1","action":"insert","cells":["One\nTwo",[]]}"#,
        false,
    )
    .unwrap();
    let xml = main_xml(&doc);
    assert_eq!(cells(&xml), ["A1|B1", "OneTwo|"], "{xml}");
    assert!(xml.contains("<w:br/>"), "{xml}");
    assert!(doc.check().ok, "{:?}", doc.check());
    // The receipt counts the row and each new paragraph.
    let mut doc = open(&table());
    let receipt = edit(
        &mut doc,
        r#"{"op":"row","ref":"r1","action":"insert","cells":[["a","b"],["c"]]}"#,
        true,
    )
    .unwrap();
    assert_eq!(receipt.operations[0].added_count, 4, "{}", receipt.text);
}

#[test]
fn a_paragraph_of_a_cell_names_a_style_that_exists_or_is_refused() {
    let mut doc = open(&table());
    let error = edit(
        &mut doc,
        r#"{"op":"row","ref":"r1","action":"insert","cells":[[{"text":"x","style":"No Such Style"}]]}"#,
        true,
    )
    .err()
    .unwrap();
    assert_eq!(error.code(), ErrorCode::InvalidPayload, "{error}");
}
