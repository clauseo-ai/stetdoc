//! Filling a content control that shows its placeholder (issue #34, decision 0029): an untracked replacement of exactly the
//! placeholder text fills it, and a tracked fill, a partial range, a locked control and a bound control are refused.

use super::tests_edit_field_ranges::{edit, main_xml, open};
use crate::api::edit::Edit;
use crate::api::error::ErrorCode;

const PLACEHOLDER: &str = r#"<w:r><w:rPr><w:rStyle w:val="PlaceholderText"/><w:i/></w:rPr><w:t xml:space="preserve">Click to enter text</w:t></w:r>"#;

fn inline(extra: &str) -> String {
    format!(
        r#"<w:p><w:r><w:t xml:space="preserve">Name: </w:t></w:r><w:sdt><w:sdtPr>{extra}<w:placeholder><w:docPart w:val="DefaultPlaceholder"/></w:placeholder><w:showingPlcHdr/></w:sdtPr><w:sdtContent>{PLACEHOLDER}</w:sdtContent></w:sdt><w:r><w:t>.</w:t></w:r></w:p>"#
    )
}

fn block() -> String {
    format!(
        r#"<w:sdt><w:sdtPr><w:showingPlcHdr/></w:sdtPr><w:sdtContent><w:p>{PLACEHOLDER}</w:p></w:sdtContent></w:sdt><w:p><w:r><w:t>After.</w:t></w:r></w:p>"#
    )
}

#[test]
fn an_untracked_replacement_of_the_placeholder_fills_an_inline_control() {
    for ops in [
        r#"{"op":"replace","ref":"p1","find":"Click to enter text","with":"Jane Doe"}"#,
        r#"{"op":"replace","ref":"p1","start":6,"end":25,"with":"Jane Doe"}"#,
    ] {
        let mut doc = open(&inline(""));
        edit(&mut doc, ops, false).unwrap();
        let xml = main_xml(&doc);
        assert!(
            !xml.contains("showingPlcHdr") && !xml.contains("PlaceholderText"),
            "{xml}"
        );
        assert!(
            xml.contains(r#"<w:docPart w:val="DefaultPlaceholder"/>"#),
            "{xml}"
        );
        assert!(
            xml.contains(
                "<w:sdtContent><w:r><w:rPr><w:i/></w:rPr><w:t>Jane Doe</w:t></w:r></w:sdtContent>"
            ),
            "{xml}"
        );
        assert!(!xml.contains("Click to enter text"), "{xml}");
        assert!(doc.check().ok, "{:?}", doc.check());
        // Once filled, the control's text edits as any control's does, tracked too.
        edit(
            &mut doc,
            r#"{"op":"replace","ref":"p1","find":"Jane","with":"John"}"#,
            true,
        )
        .unwrap();
    }
}

#[test]
fn an_untracked_replacement_of_the_whole_paragraph_fills_a_block_control() {
    let mut doc = open(&block());
    edit(
        &mut doc,
        r#"{"op":"replace","ref":"p1","with":"Filled in."}"#,
        false,
    )
    .unwrap();
    let xml = main_xml(&doc);
    assert!(
        !xml.contains("showingPlcHdr") && xml.contains(">Filled in.<"),
        "{xml}"
    );
    assert!(doc.check().ok, "{:?}", doc.check());
}

#[test]
fn a_tracked_or_manual_fill_says_to_run_it_untracked() {
    let ops = r#"{"op":"replace","ref":"p1","find":"Click to enter text","with":"Jane Doe"}"#;
    let mut doc = open(&inline(""));
    let error = edit(&mut doc, ops, true).err().unwrap();
    assert_eq!(error.code(), ErrorCode::ReadonlyRegion, "{error}");
    assert!(error.next().contains("--no-track"), "{error:?}");
    let b = super::tests_edit::batch(&doc, ops);
    let error = doc
        .edit(Edit::ops(b, super::tests_edit::stamp()).markup(crate::api::options::Markup::Manual))
        .err()
        .unwrap();
    assert_eq!(error.code(), ErrorCode::ReadonlyRegion, "{error}");
}

#[test]
fn a_partial_range_a_locked_control_and_a_bound_control_stay_refused() {
    for (body, ops) in [
        (
            inline(""),
            r#"{"op":"replace","ref":"p1","find":"enter","with":"type"}"#,
        ),
        (
            inline(r#"<w:lock w:val="contentLocked"/>"#),
            r#"{"op":"replace","ref":"p1","find":"Click to enter text","with":"x"}"#,
        ),
        (
            inline(
                r#"<w:dataBinding w:xpath="/a/b" w:storeItemID="{00000000-0000-0000-0000-000000000000}"/>"#,
            ),
            r#"{"op":"replace","ref":"p1","find":"Click to enter text","with":"x"}"#,
        ),
    ] {
        let mut doc = open(&body);
        let error = edit(&mut doc, ops, false).err().unwrap();
        assert_eq!(error.code(), ErrorCode::ReadonlyRegion, "{ops}: {error}");
    }
}
