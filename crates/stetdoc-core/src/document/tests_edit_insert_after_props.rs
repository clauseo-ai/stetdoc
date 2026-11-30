//! The properties of a paragraph inserted with `place: after` (issue #43): it takes its anchor's `w:pPr`, the section break
//! aside, tracked and untracked, whatever follows the anchor. Tracked after a paragraph that ends a section and that a
//! paragraph follows, the new paragraph stands on its own after the anchor, and its properties are a tracked change from the
//! following paragraph's, so rejecting everything gives back the source and accepting everything leaves the anchor's.

use super::tests_edit::*;
use super::tests_edit_field_ranges::{edit, main_xml, open};

const SECTION: &str = r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr>"#;

fn para(text: &str, ppr: &str) -> String {
    format!(r#"<w:p><w:pPr>{ppr}</w:pPr><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#)
}

/// The `w:pPr` of the paragraph that says `text` in `xml`, without its section break and its mark's properties.
fn ppr_of(xml: &str, text: &str) -> String {
    let at = xml
        .find(&format!(">{text}</w:t>"))
        .unwrap_or_else(|| panic!("no paragraph says {text}:\n{xml}"));
    let start = xml[..at]
        .rfind("<w:p>")
        .or_else(|| xml[..at].rfind("<w:p "))
        .unwrap();
    let p = &xml[start..at];
    let Some(open) = p.find("<w:pPr>") else {
        return String::new();
    };
    let end = p.find("</w:pPr>").unwrap();
    let mut ppr = p[open + "<w:pPr>".len()..end].to_string();
    for (from, to) in [("<w:sectPr>", "</w:sectPr>"), ("<w:rPr>", "</w:rPr>")] {
        if let (Some(a), Some(b)) = (ppr.find(from), ppr.find(to)) {
            ppr.replace_range(a..b + to.len(), "");
        }
    }
    ppr
}

#[test]
fn a_paragraph_inserted_after_a_section_owner_takes_the_anchors_properties() {
    let center = r#"<w:jc w:val="center"/>"#;
    let table = r#"<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="2400"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>Cell.</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/>"#;
    let following = para("Following.", r#"<w:jc w:val="right"/>"#);
    for (label, body) in [
        (
            "section owner, then a paragraph",
            format!(
                "{}{following}",
                para("Section.", &format!("{center}{SECTION}"))
            ),
        ),
        (
            "plain paragraph, then a paragraph",
            format!("{}{following}", para("Section.", center)),
        ),
        (
            "section owner, then a table",
            format!("{}{table}", para("Section.", &format!("{center}{SECTION}"))),
        ),
    ] {
        let ops = r#"{"op":"insert","ref":"p1","place":"after","paragraphs":["New."]}"#;
        let source = main_xml(&open(&body));
        for tracked in [true, false] {
            let mut doc = open(&body);
            edit(&mut doc, ops, tracked).unwrap_or_else(|e| panic!("{label}: {e}"));
            assert!(doc.check().ok, "{label}: {:?}", doc.check());
            if tracked {
                run(&mut doc, r#"{"op":"accept","all":true}"#);
            }
            let xml = main_xml(&doc);
            assert_eq!(
                ppr_of(&xml, "New."),
                center,
                "{label}, tracked: {tracked}:\n{xml}"
            );
            if source.contains(SECTION) {
                let anchor =
                    format!(r#"{SECTION}</w:pPr><w:r><w:t xml:space="preserve">Section.</w:t>"#);
                assert!(
                    xml.contains(&anchor),
                    "{label}: the anchor lost its section break:\n{xml}"
                );
                assert_eq!(xml.matches("<w:sectPr>").count(), 1, "{label}:\n{xml}");
            }
            if tracked {
                let mut doc = open(&body);
                edit(&mut doc, ops, true).unwrap();
                run(&mut doc, r#"{"op":"reject","all":true}"#);
                assert_eq!(
                    main_xml(&doc),
                    source,
                    "{label}: reject all does not give back the source"
                );
            }
        }
    }
}
