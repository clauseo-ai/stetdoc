//! A paragraph whose text an edit changes takes a new `w14:textId` and keeps its `w14:paraId` (issue #30). A paragraph whose
//! text stays the same keeps both, and a document without them gets none.

use super::tests_edit_field_ranges::{edit, main_xml, open};
use super::*;

const W14: &str = r#" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml""#;

fn para(n: u32, text: &str) -> String {
    format!(
        r#"<w:p w14:paraId="1000000{n}" w14:textId="2000000{n}"><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#
    )
}

fn with_ids() -> Document {
    let body = format!(
        "{}{}{}",
        para(1, "First paragraph."),
        para(2, "Second paragraph."),
        para(3, "Third.")
    );
    let xml = stetdoc_testkit::fixtures::parts::Doc::new()
        .root_attrs(W14)
        .body(&body)
        .bytes();
    let package = stetdoc_testkit::fixtures::zip::Zip::new(
        stetdoc_testkit::fixtures::parts::entries_doc(&xml),
    )
    .build();
    Document::open(package, &OpenOptions::default()).unwrap()
}

/// The `textId` of the paragraph whose `paraId` is `para`.
fn text_id(doc: &Document, para: &str) -> String {
    let xml = main_xml(doc);
    let at = xml
        .find(&format!(r#"w14:paraId="{para}""#))
        .unwrap_or_else(|| panic!("no paragraph {para}: {xml}"));
    let rest = &xml[at..];
    let start = rest.find(r#"w14:textId=""#).unwrap() + r#"w14:textId=""#.len();
    rest[start..start + 8].to_string()
}

#[test]
fn a_paragraph_whose_text_changes_takes_a_new_text_id() {
    for tracked in [true, false] {
        let mut doc = with_ids();
        edit(
            &mut doc,
            r#"{"op":"replace","ref":"p1","find":"First","with":"Opening"}"#,
            tracked,
        )
        .unwrap();
        let first = text_id(&doc, "10000001");
        assert_ne!(first, "20000001", "tracked={tracked}");
        assert_eq!(first.len(), 8);
        let n = u32::from_str_radix(&first, 16).unwrap();
        assert!(n > 0 && n < 0x8000_0000, "{first}");
        // The others keep theirs.
        assert_eq!(text_id(&doc, "10000002"), "20000002");
        assert_eq!(text_id(&doc, "10000003"), "20000003");
        assert!(doc.check().ok, "{:?}", doc.check());
        if tracked {
            // Accepting the replacement changes the text again: the deleted text goes.
            edit(&mut doc, r#"{"op":"accept","all":true}"#, true).unwrap();
            let accepted = text_id(&doc, "10000001");
            assert_ne!(accepted, first);
            assert_ne!(accepted, "20000001");
        }
    }
}

#[test]
fn a_paragraph_whose_text_stays_keeps_its_text_id() {
    let mut doc = with_ids();
    edit(&mut doc, r#"{"op":"format","ref":"p2","bold":true}"#, true).unwrap();
    edit(
        &mut doc,
        r#"{"op":"paragraph","ref":"p3","align":"center"}"#,
        false,
    )
    .unwrap();
    assert_eq!(text_id(&doc, "10000002"), "20000002");
    assert_eq!(text_id(&doc, "10000003"), "20000003");
}

#[test]
fn a_document_without_text_ids_gets_none() {
    let mut doc = open(r#"<w:p><w:r><w:t>Plain.</w:t></w:r></w:p>"#);
    edit(
        &mut doc,
        r#"{"op":"replace","ref":"p1","find":"Plain","with":"Simple"}"#,
        true,
    )
    .unwrap();
    assert!(!main_xml(&doc).contains("textId"));
}
