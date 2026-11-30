//! `xref` through `Document` (decision 0025): the `REF` field it writes for each `show`, with and without `\h`, tracked,
//! untracked and as manual markup; the `_Ref` bookmark it adds or reuses; the result it stores; the reference graph and the
//! view that read it back; and each refusal.

use super::tests_edit::{batch, fails, final_text, run, stamp, text};
use super::*;
use crate::api::edit::Edit;
use crate::api::error::ErrorCode;
use crate::api::lookup::Hit;
use crate::api::options::Markup;
use crate::api::receipt::Receipt;
use crate::api::view::{Mode, ViewSpec};
use crate::index::testing::{Fixture, W, p, px, r};

/// A paragraph of the list at a level.
fn item(level: u32, text: &str) -> String {
    format!(
        "<w:p><w:pPr><w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"1\"/></w:numPr></w:pPr>{}</w:p>",
        r(text)
    )
}

/// One list: `1.`, then `1.1`, then `(a)`, as a contract numbers its clauses.
fn numbering() -> String {
    let lvl = |i: u32, fmt: &str, text: &str| {
        format!(
            "<w:lvl w:ilvl=\"{i}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{fmt}\"/><w:lvlText w:val=\"{text}\"/></w:lvl>"
        )
    };
    format!(
        "<w:numbering xmlns:w=\"{W}\"><w:abstractNum w:abstractNumId=\"0\"><w:multiLevelType w:val=\"multilevel\"/>{}{}{}</w:abstractNum>\
         <w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num></w:numbering>",
        lvl(0, "decimal", "%1."),
        lvl(1, "decimal", "%1.%2"),
        lvl(2, "lowerLetter", "(%3)")
    )
}

const PAGE: &str = r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>7</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>"#;

/// p1 `1.` Definitions, p2 `1.1` Scope, p3 `1.1(a)`, p4 `1.1(b)` (which cites 4.2), p5 `1.2` Payments, p6 a plain paragraph
/// after the list, p7 a clause whose label 4.2 is typed, p8 a paragraph with no label, p9 one with a PAGE field, p10 one that
/// another author deleted, p11 after it, then the table t1 and a footnote. `p5_inner` is the content of p5.
fn document_with(p5_inner: &str) -> Document {
    let deleted = "<w:p><w:pPr><w:rPr><w:del w:id=\"50\" w:author=\"Opposing\" w:date=\"2026-01-01T00:00:00Z\"/></w:rPr></w:pPr>\
                   <w:del w:id=\"51\" w:author=\"Opposing\" w:date=\"2026-01-01T00:00:00Z\"><w:r><w:delText>Gone.</w:delText></w:r></w:del></w:p>";
    let body = [
        item(0, "Definitions"),
        item(1, "Scope"),
        item(2, "first limb"),
        item(2, "second limb, see 4.2 here"),
        format!("<w:p><w:pPr><w:numPr><w:ilvl w:val=\"1\"/><w:numId w:val=\"1\"/></w:numPr></w:pPr>{p5_inner}</w:p>"),
        p("See clause 4.2 for details."),
        p("4.2 Typed clause"),
        px(&format!(
            "{}<w:r><w:footnoteReference w:id=\"1\"/></w:r>",
            r("No label here.")
        )),
        px(&format!("{}{PAGE}", r("Page "))),
        deleted.to_string(),
        p("After the deleted one."),
        "<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"4000\"/></w:tblGrid><w:tr><w:tc><w:tcPr/><w:p><w:r><w:t>cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl>".to_string(),
        p("The end."),
    ]
    .concat();
    let bytes = Fixture::new(&body)
        .part("numbering", "word/numbering.xml", numbering())
        .footnotes(&format!(
            "<w:footnote w:id=\"1\">{}</w:footnote>",
            p("A note.")
        ))
        .bytes();
    Document::open(bytes, &OpenOptions::default()).unwrap()
}

fn document() -> Document {
    document_with(&r("Payments"))
}

fn body_xml(doc: &Document) -> String {
    let view = doc.state.parts();
    let id = view.id("word/document.xml").unwrap();
    String::from_utf8(view.tree(id).unwrap().serialize()).unwrap()
}

/// The instruction texts of the body, in order.
fn instructions(doc: &Document) -> Vec<String> {
    let xml = body_xml(doc);
    xml.split("<w:instrText xml:space=\"preserve\">")
        .skip(1)
        .filter_map(|s| s.split("</w:instrText>").next())
        .map(str::to_string)
        .filter(|s| s.contains("REF"))
        .collect()
}

/// The names of the bookmarks of the body.
fn bookmarks(doc: &Document) -> Vec<String> {
    body_xml(doc)
        .split("<w:bookmarkStart ")
        .skip(1)
        .filter_map(|s| s.split("w:name=\"").nth(1))
        .filter_map(|s| s.split('"').next())
        .map(str::to_string)
        .collect()
}

/// The bookmark a `REF` instruction names.
fn named(instr: &str) -> String {
    instr.split_whitespace().nth(1).unwrap().to_string()
}

fn edit_with(doc: &mut Document, ops: &str, how: impl Fn(Edit) -> Edit) -> Receipt {
    let b = batch(doc, ops);
    doc.edit(how(Edit::ops(b, stamp()))).unwrap()
}

#[test]
fn a_tracked_xref_replaces_the_typed_number_with_a_ref_field_and_bookmarks_the_target() {
    let mut doc = document();
    let receipt = run(
        &mut doc,
        r#"{"op":"xref","ref":"p4","find":"4.2","to":"p3"}"#,
    );
    // Cited from inside 1.1, the relative number leaves out what the two share.
    assert_eq!(final_text(&doc, "p4"), "second limb, see (a) here");
    assert_eq!(
        text(&doc, "p4", Mode::Original),
        "second limb, see 4.2 here"
    );
    let instr = instructions(&doc);
    assert_eq!(instr.len(), 1);
    assert!(instr[0].ends_with(" \\r \\h "), "{instr:?}");
    let name = named(&instr[0]);
    assert!(name.starts_with("_Ref") && name.len() == 13, "{name}");
    assert_eq!(bookmarks(&doc), vec![name.clone()]);
    let xml = body_xml(&doc);
    // The field is one insertion, after the deletion of the typed number, and its runs are Word's five.
    let ins = xml.split("<w:ins ").nth(1).unwrap();
    assert!(ins.contains("w:author=\"Clauseo\""), "{ins}");
    for part in [
        "fldCharType=\"begin\"",
        "REF",
        "fldCharType=\"separate\"",
        "<w:t>(a)</w:t>",
        "fldCharType=\"end\"",
    ] {
        assert!(
            ins.split("</w:ins>").next().unwrap().contains(part),
            "{part} in {ins}"
        );
    }
    assert!(xml.find("4.2</w:delText>").unwrap() < xml.find("<w:ins ").unwrap());
    // The bookmark spans the content of p3, after its properties, and is no revision.
    let p3 = xml.split("first limb").next().unwrap();
    assert!(
        p3.rsplit("<w:p>")
            .next()
            .unwrap()
            .contains("</w:pPr><w:bookmarkStart"),
        "{p3}"
    );
    assert!(receipt.revisions.iter().any(|a| a.author == "Clauseo"));
}

#[test]
fn each_show_stores_the_number_word_would_show() {
    let cases = [
        // (citing, target, show, result, switch)
        ("p4", "p3", "number", "(a)", Some("\\r")),
        ("p6", "p3", "number", "1.1(a)", Some("\\r")),
        ("p5", "p3", "number", "1.1(a)", Some("\\r")),
        ("p4", "p2", "number", "1.1", Some("\\r")),
        ("p6", "p3", "number-full-context", "1.1(a)", Some("\\w")),
        ("p4", "p3", "number-full-context", "1.1(a)", Some("\\w")),
        ("p6", "p3", "number-no-context", "(a)", Some("\\n")),
        // A number drops its trailing period.
        ("p6", "p1", "number-no-context", "1", Some("\\n")),
        ("p6", "p1", "number", "1", Some("\\r")),
        ("p6", "p2", "text", "Scope", None),
    ];
    for (citing, target, show, result, switch) in cases {
        let mut doc = document();
        run(
            &mut doc,
            &format!(r#"{{"op":"xref","ref":"{citing}","at":0,"to":"{target}","show":"{show}"}}"#),
        );
        assert!(
            final_text(&doc, citing).starts_with(result),
            "{citing} -> {target} {show}: {}",
            final_text(&doc, citing)
        );
        let instr = instructions(&doc);
        let want = match switch {
            Some(s) => format!(" REF {} {s} \\h ", named(&instr[0])),
            None => format!(" REF {} \\h ", named(&instr[0])),
        };
        assert_eq!(instr, vec![want], "{citing} -> {target} {show}");
    }
}

#[test]
fn link_false_leaves_out_the_hyperlink_switch() {
    let mut doc = document();
    run(
        &mut doc,
        r#"{"op":"xref","ref":"p6","find":"4.2","to":"p3","show":"number-full-context","link":false}"#,
    );
    let instr = instructions(&doc);
    assert_eq!(instr, vec![format!(" REF {} \\w ", named(&instr[0]))]);
    assert_eq!(final_text(&doc, "p6"), "See clause 1.1(a) for details.");
}

#[test]
fn an_untracked_xref_writes_no_revision() {
    let mut doc = document();
    let receipt = edit_with(
        &mut doc,
        r#"{"op":"xref","ref":"p6","find":"4.2","to":"p3"}"#,
        Edit::untracked,
    );
    assert_eq!(final_text(&doc, "p6"), "See clause 1.1(a) for details.");
    assert_eq!(
        text(&doc, "p6", Mode::Original),
        "See clause 1.1(a) for details."
    );
    let xml = body_xml(&doc);
    assert!(!xml.contains("Clauseo"), "{xml}");
    assert_eq!(instructions(&doc).len(), 1);
    assert!(receipt.revisions.iter().all(|a| a.author != "Clauseo"));
}

#[test]
fn manual_markup_strikes_the_typed_number_and_underlines_the_field() {
    let mut doc = document();
    edit_with(
        &mut doc,
        r#"{"op":"xref","ref":"p6","find":"4.2","to":"p3"}"#,
        |e| e.untracked().markup(Markup::Manual),
    );
    assert_eq!(final_text(&doc, "p6"), "See clause 4.21.1(a) for details.");
    let xml = body_xml(&doc);
    assert!(!xml.contains("Clauseo"), "no revision: {xml}");
    assert!(xml.contains("<w:strike/>"), "{xml}");
    assert!(xml.contains("<w:u w:val=\"single\"/>"), "{xml}");
    assert_eq!(instructions(&doc).len(), 1);
}

#[test]
fn at_inserts_the_field_and_deletes_nothing() {
    let mut doc = document();
    run(
        &mut doc,
        r#"{"op":"xref","ref":"p8","at":14,"to":"p5","show":"number-full-context"}"#,
    );
    assert_eq!(final_text(&doc, "p8"), "No label here.1.2\u{2}");
    assert_eq!(
        body_xml(&doc).matches("</w:delText>").count(),
        1,
        "only the other author's deletion"
    );
}

#[test]
fn an_existing_ref_bookmark_around_the_content_is_used_and_the_target_is_left_alone() {
    let marked = format!(
        "<w:bookmarkStart w:id=\"90\" w:name=\"_Ref555\"/>{}<w:bookmarkEnd w:id=\"90\"/>",
        r("Payments")
    );
    let mut doc = document_with(&marked);
    let before = body_xml(&doc);
    let p5 = |xml: &str| {
        xml.split("Payments")
            .next()
            .unwrap()
            .rsplit("<w:p>")
            .next()
            .unwrap()
            .to_string()
    };
    let b = batch(&doc, r#"{"op":"xref","ref":"p6","find":"4.2","to":"p5"}"#);
    // The target is not changed, so a scope of the citing paragraph is enough.
    doc.edit(Edit::ops(b, stamp()).scope(vec!["p6".to_string()]))
        .unwrap();
    assert_eq!(
        instructions(&doc),
        vec![" REF _Ref555 \\r \\h ".to_string()]
    );
    assert_eq!(bookmarks(&doc), vec!["_Ref555".to_string()]);
    assert_eq!(p5(&body_xml(&doc)), p5(&before));
    assert_eq!(final_text(&doc, "p6"), "See clause 1.2 for details.");
}

#[test]
fn a_new_bookmark_puts_the_target_in_the_scope() {
    let mut doc = document();
    let b = batch(&doc, r#"{"op":"xref","ref":"p6","find":"4.2","to":"p5"}"#);
    let e = doc
        .edit(Edit::ops(b, stamp()).scope(vec!["p6".to_string()]))
        .unwrap_err();
    assert_eq!(e.code(), ErrorCode::ScopeViolation);
    let b = batch(&doc, r#"{"op":"xref","ref":"p6","find":"4.2","to":"p5"}"#);
    doc.edit(Edit::ops(b, stamp()).scope(vec!["p5..p6".to_string()]))
        .unwrap();
}

#[test]
fn two_xrefs_to_one_target_share_one_bookmark() {
    let mut doc = document();
    run(
        &mut doc,
        r#"{"op":"xref","ref":"p6","find":"4.2","to":"p3"},{"op":"xref","ref":"p8","at":0,"to":"p3","show":"text"}"#,
    );
    let instr = instructions(&doc);
    assert_eq!(instr.len(), 2);
    assert_eq!(named(&instr[0]), named(&instr[1]));
    assert_eq!(bookmarks(&doc).len(), 1);
    assert!(final_text(&doc, "p8").starts_with("first limbNo label"));
}

#[test]
fn a_typed_label_is_cited_by_a_bookmark_around_the_label() {
    let mut doc = document();
    run(
        &mut doc,
        r#"{"op":"xref","ref":"p6","find":"4.2","to":"p7","show":"number-full-context"}"#,
    );
    let instr = instructions(&doc);
    assert_eq!(instr, vec![format!(" REF {} \\h ", named(&instr[0]))]);
    assert_eq!(final_text(&doc, "p6"), "See clause 4.2 for details.");
    let xml = body_xml(&doc);
    let p7 = xml
        .split("Typed clause")
        .next()
        .unwrap()
        .rsplit("<w:p>")
        .next()
        .unwrap();
    assert!(p7.contains("<w:bookmarkStart"), "{p7}");
    assert!(
        p7.contains("4.2</w:t></w:r><w:bookmarkEnd"),
        "the bookmark ends after the label: {p7}"
    );
}

#[test]
fn the_new_ref_is_in_the_reference_graph_and_the_view() {
    let mut doc = document();
    run(
        &mut doc,
        r#"{"op":"xref","ref":"p6","find":"4.2","to":"p3"}"#,
    );
    let found = doc.lookup("p3").unwrap();
    let inbound = found
        .hits
        .iter()
        .find_map(|h| match h {
            Hit::Block { block, inbound, .. } if block == "p3" => Some(inbound.clone()),
            _ => None,
        })
        .unwrap();
    assert!(
        inbound
            .iter()
            .any(|r| r.from == "p6" && r.to.as_deref() == Some("p3") && r.text.contains("REF")),
        "{inbound:?}"
    );
    let view = doc.view(&ViewSpec::default()).unwrap().text;
    assert!(view.contains("{field REF \"1.1(a)\" ->p3}"), "{view}");
}

#[test]
fn a_saved_and_reopened_xref_reads_the_same() {
    let mut doc = document();
    run(
        &mut doc,
        r#"{"op":"xref","ref":"p4","find":"4.2","to":"p3"},{"op":"xref","ref":"p6","at":0,"to":"p7"}"#,
    );
    let view = doc.view(&ViewSpec::default()).unwrap().text;
    let again = Document::open(doc.save().unwrap().bytes, &OpenOptions::default()).unwrap();
    assert_eq!(
        again
            .view(&ViewSpec::default())
            .unwrap()
            .text
            .replace(&again.base(), ""),
        view.replace(&doc.base(), "")
    );
}

#[test]
fn rejecting_the_xref_gives_back_the_text_and_leaves_only_the_hidden_bookmark() {
    let mut doc = document();
    let before = final_text(&doc, "p6");
    run(
        &mut doc,
        r#"{"op":"xref","ref":"p6","find":"4.2","to":"p3"}"#,
    );
    run(&mut doc, r#"{"op":"reject","author":"Clauseo"}"#);
    assert_eq!(final_text(&doc, "p6"), before);
    assert!(instructions(&doc).is_empty());
    assert_eq!(bookmarks(&doc).len(), 1);
}

#[test]
fn each_refusal_says_what_to_do_instead() {
    let cases = [
        // A table is no paragraph.
        (
            r#"{"op":"xref","ref":"p6","at":0,"to":"t1"}"#,
            ErrorCode::CrossBlock,
            "points at a paragraph",
        ),
        // No clause number to show.
        (
            r#"{"op":"xref","ref":"p6","at":0,"to":"p8"}"#,
            ErrorCode::InvalidPayload,
            "no clause number",
        ),
        // A paragraph cannot cite itself.
        (
            r#"{"op":"xref","ref":"p3","at":0,"to":"p3"}"#,
            ErrorCode::InvalidPayload,
            "cannot cite itself",
        ),
        // A deleted target.
        (
            r#"{"op":"xref","ref":"p6","at":0,"to":"p10","show":"text"}"#,
            ErrorCode::ReadonlyRegion,
            "deleted by a tracked change",
        ),
        // A field's result is read-only.
        (
            r#"{"op":"xref","ref":"p9","find":"7","to":"p3"}"#,
            ErrorCode::ReadonlyRegion,
            "field",
        ),
        // `find` and `at` together, and neither.
        (
            r#"{"op":"xref","ref":"p6","find":"4.2","at":0,"to":"p3"}"#,
            ErrorCode::InvalidPayload,
            "exactly one of",
        ),
        (
            r#"{"op":"xref","ref":"p6","to":"p3"}"#,
            ErrorCode::InvalidPayload,
            "exactly one of",
        ),
        // A typed label has no full label of its own to show when it sits under another, and here the label is all of it,
        // so the refusal for a full number is tested on a paragraph with no label at all.
        (
            r#"{"op":"xref","ref":"p6","at":0,"to":"p8","show":"number-full-context"}"#,
            ErrorCode::InvalidPayload,
            "no clause number",
        ),
    ];
    for (ops, code, says) in cases {
        let mut doc = document();
        let before = body_xml(&doc);
        let json = format!(r#"{{"base":"{}","ops":[{ops}]}}"#, doc.base());
        let e = match crate::api::batch::Batch::parse(&json, &crate::api::limits::Limits::default())
        {
            Ok(_) => fails(&mut doc, ops),
            Err(e) => e,
        };
        assert_eq!(e.code(), code, "{ops}: {e}");
        assert!(e.to_string().contains(says), "{ops}: {e}");
        assert_eq!(body_xml(&doc), before, "{ops} changed nothing");
    }
}

#[test]
fn a_target_outside_the_body_is_refused() {
    let mut doc = document();
    let note = (1..40)
        .map(|n| format!("p{n}"))
        .find(|t| {
            doc.state.resolve(crate::refs::Claim::Implied, t).is_ok()
                && final_text(&doc, t).contains("A note.")
        })
        .unwrap();
    let e = fails(
        &mut doc,
        &format!(r#"{{"op":"xref","ref":"p6","at":0,"to":"{note}","show":"text"}}"#),
    );
    assert_eq!(e.code(), ErrorCode::InvalidPayload);
    assert!(e.to_string().contains("of the body"), "{e}");
}

#[test]
fn a_ref_field_follows_its_target_through_a_renumbering_and_is_no_drift() {
    let mut doc = document();
    run(
        &mut doc,
        r#"{"op":"xref","ref":"p6","find":"4.2","to":"p3","show":"number-full-context"}"#,
    );
    // A new 1.2 after 1.1 makes the old 1.1(a) the limb of the new clause: the field is bound to p3 by its bookmark.
    let receipt = run(
        &mut doc,
        r#"{"op":"insert","ref":"p2","place":"after","paragraphs":["A new clause"]}"#,
    );
    assert!(receipt.ref_drift.is_empty(), "{:?}", receipt.ref_drift);
    let found = doc.lookup("p6").unwrap();
    let outbound = found
        .hits
        .iter()
        .find_map(|h| match h {
            Hit::Block {
                block, outbound, ..
            } if block == "p6" => Some(outbound.clone()),
            _ => None,
        })
        .unwrap();
    assert!(
        outbound
            .iter()
            .any(|r| r.to.as_deref() == Some("p3") && r.text.starts_with("REF")),
        "{outbound:?}"
    );
}
