//! An insertion at the offset of a field with no width goes after that field, as after any element that ends where it is
//! inserted (issue #45): `Services {empty HYPERLINK}{HYPERLINK|means} the services.`, with a bookmark that starts before the
//! empty field and ends inside it. Inserting `shall mean` at the start of `means` and then deleting `means` leaves the
//! empty field and the bookmark where they were, before the new text, as inserting at its end and deleting does. Replacing
//! exactly the result of `means` stays `readonly_region` (issue #16).

use super::tests_edit::*;
use super::tests_edit_field_ranges::{edit, main_xml, merged, open, refused_both_ways, wr};

/// A complex field with this code and, unless `result` is empty, this result. `inside` goes between its separator and its end.
fn field(code: &str, result: &str, inside: &str) -> String {
    let result = if result.is_empty() {
        String::new()
    } else {
        wr(result)
    };
    format!(
        concat!(
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> {} </w:instrText></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>{}{}<w:r><w:fldChar w:fldCharType="end"/></w:r>"#
        ),
        code, inside, result
    )
}

/// `Services `, a bookmark `Note` that starts there and ends inside an empty HYPERLINK field when `bookmark`, that field,
/// then `means` in a HYPERLINK field when `means`, then ` the services.`
fn fixture(bookmark: bool, means: bool) -> String {
    let (start, end) = if bookmark {
        (
            r#"<w:bookmarkStart w:id="1" w:name="Note"/>"#,
            r#"<w:bookmarkEnd w:id="1"/>"#,
        )
    } else {
        ("", "")
    };
    let means = if means {
        field(r#"HYPERLINK "https://example.com/means""#, "means", "")
    } else {
        String::new()
    };
    format!(
        "<w:p>{}{start}{}{means}{}</w:p>",
        wr("Services "),
        field(r#"HYPERLINK "https://example.com/""#, "", end),
        wr(" the services.")
    )
}

/// The byte offset in `xml` of the first `needle`.
fn at(xml: &str, needle: &str) -> usize {
    xml.find(needle)
        .unwrap_or_else(|| panic!("no {needle} in {xml}"))
}

/// Applies `ops` tracked and accepts everything, and untracked: each time the empty field and the bookmark stay before
/// `text`, the new text. Rejecting everything gives back the source.
fn new_text_after_the_empty_field(body: &str, ops: &str, text: &str) {
    for tracked in [true, false] {
        let mut doc = open(body);
        edit(&mut doc, ops, tracked).unwrap_or_else(|e| panic!("{ops}: {e}"));
        assert!(doc.check().ok, "{ops}: {:?}", doc.check());
        if tracked {
            run(&mut doc, r#"{"op":"accept","all":true}"#);
        }
        let xml = main_xml(&doc);
        let new = at(&xml, &format!(">{text}<"));
        assert!(
            at(&xml, "fldCharType=\"begin\"") < new,
            "{ops}, tracked: {tracked}: {xml}"
        );
        assert!(
            at(&xml, "Services ") < at(&xml, "fldCharType=\"begin\""),
            "{ops}: {xml}"
        );
        if body.contains("bookmarkStart") {
            assert!(
                at(&xml, "<w:bookmarkEnd") < new,
                "{ops}, tracked: {tracked}: {xml}"
            );
            assert!(
                at(&xml, "Services ") < at(&xml, "<w:bookmarkStart"),
                "{ops}: {xml}"
            );
        }
    }
    let mut doc = open(body);
    edit(&mut doc, ops, true).unwrap();
    run(&mut doc, r#"{"op":"reject","all":true}"#);
    assert_eq!(
        merged(&main_xml(&doc)),
        merged(&main_xml(&open(body))),
        "{ops}, then reject"
    );
}

#[test]
fn an_insertion_at_an_empty_field_goes_after_it() {
    for bookmark in [true, false] {
        // Insert at the start of `means`, then delete `means`: the issue's route.
        new_text_after_the_empty_field(
            &fixture(bookmark, true),
            r#"{"op":"replace","ref":"p1","start":9,"end":9,"with":"shall mean"},{"op":"delete","ref":"p1","start":19,"end":24}"#,
            "shall mean",
        );
        // Insert at the end, then delete: the empty field was before the new text already.
        new_text_after_the_empty_field(
            &fixture(bookmark, true),
            r#"{"op":"replace","ref":"p1","start":14,"end":14,"with":"shall mean"},{"op":"delete","ref":"p1","start":9,"end":14}"#,
            "shall mean",
        );
        // An insertion alone, with the field that has a result or without it.
        for means in [true, false] {
            new_text_after_the_empty_field(
                &fixture(bookmark, means),
                r#"{"op":"replace","ref":"p1","start":9,"end":9,"with":"New"}"#,
                "New",
            );
        }
        // Exactly the result of `means` is still read-only, and so is a range whose common prefix leaves exactly it.
        let body = fixture(bookmark, true);
        refused_both_ways(
            &body,
            r#"{"op":"replace","ref":"p1","start":9,"end":14,"with":"shall mean"}"#,
        );
        refused_both_ways(
            &body,
            r#"{"op":"replace","ref":"p1","start":0,"end":14,"with":"Services shall mean"}"#,
        );
    }
}
