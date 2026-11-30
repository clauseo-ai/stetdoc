//! The run formatting of text that `insert` writes (issue #33, decision 0028). After a paragraph whose mark has no run
//! properties, the new text takes those of the paragraph's last run, as Word types after Enter there. An anchor whose mark has
//! properties keeps the mark's rule, and so does an insertion before a paragraph.

use super::tests_edit_field_ranges::{edit, main_xml, open};

const BOLD_MARK: &str = r#"<w:p><w:pPr><w:rPr><w:b/></w:rPr></w:pPr><w:r><w:rPr><w:i/></w:rPr><w:t>Bold mark, italic text.</w:t></w:r></w:p>"#;
const PLAIN_MARK: &str = r#"<w:p><w:r><w:t xml:space="preserve">Plain start, </w:t></w:r><w:r><w:rPr><w:b/><w:color w:val="FF0000"/></w:rPr><w:t>bold red end.</w:t></w:r></w:p>"#;
const AFTER: &str = r#"<w:p><w:r><w:t>Last.</w:t></w:r></w:p>"#;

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
fn text_after_a_paragraph_with_an_empty_mark_takes_its_last_runs_formatting() {
    let ops = r#"{"op":"insert","ref":"p1","place":"after","paragraphs":["New one.","New two."]}"#;
    for tracked in [false, true] {
        let mut doc = open(&format!("{PLAIN_MARK}{AFTER}"));
        edit(&mut doc, ops, tracked).unwrap();
        assert!(doc.check().ok, "{:?}", doc.check());
        if tracked {
            edit(&mut doc, r#"{"op":"accept","all":true}"#, true).unwrap();
        }
        let xml = main_xml(&doc);
        for text in ["New one.", "New two."] {
            assert_eq!(
                rpr_of(&xml, text),
                r#"<w:b/><w:color w:val="FF0000"/>"#,
                "tracked={tracked} {text}: {xml}"
            );
        }
    }
    // Rejected, the source comes back.
    let mut doc = open(&format!("{PLAIN_MARK}{AFTER}"));
    let source = main_xml(&doc);
    edit(&mut doc, ops, true).unwrap();
    edit(&mut doc, r#"{"op":"reject","all":true}"#, true).unwrap();
    assert_eq!(main_xml(&doc), source);
}

#[test]
fn an_anchor_whose_mark_has_properties_keeps_the_marks_rule() {
    for tracked in [false, true] {
        let mut doc = open(&format!("{BOLD_MARK}{AFTER}"));
        edit(
            &mut doc,
            r#"{"op":"insert","ref":"p1","place":"after","paragraphs":["New."]}"#,
            tracked,
        )
        .unwrap();
        assert_eq!(
            rpr_of(&main_xml(&doc), "New."),
            "<w:b/>",
            "tracked={tracked}"
        );
    }
}

#[test]
fn an_insertion_before_a_paragraph_keeps_the_marks_rule() {
    let mut doc = open(&format!("{PLAIN_MARK}{AFTER}"));
    edit(
        &mut doc,
        r#"{"op":"insert","ref":"p1","place":"before","paragraphs":["New."]}"#,
        false,
    )
    .unwrap();
    assert_eq!(rpr_of(&main_xml(&doc), "New."), "");
}
