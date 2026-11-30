//! The receipt of an edit of a .docx whose written file numbers its blocks again: no base, a `next` step that says to view the
//! file, and none of the refs minted before the write, for the blocks it added (#38) and for the batch's names (decision 0030).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use stetdoc_testkit::fixtures::contract;

fn stetdoc(cwd: &Path, args: &[&str], stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_stetdoc"))
        .args(args)
        .current_dir(cwd)
        .env("STETDOC_DATE", "2026-10-06T09:30:00")
        .env("STETDOC_AUTHOR", "Clauseo")
        .env("XDG_CONFIG_HOME", cwd.join("no-config"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run stetdoc");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// The base token of a view's head line.
fn base(cwd: &Path, doc: &str) -> String {
    let view = stetdoc(cwd, &["view", doc, "--range", "p1..p1"], "");
    let head = text(&view.stdout);
    let at = head.find("base=").unwrap() + 5;
    head[at..].split_whitespace().next().unwrap().to_string()
}

fn with_contract() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join("contract.docx"), contract::package()).unwrap();
    tmp
}

/// The base on the head line of a receipt, if it has one.
fn receipt_base(receipt: &str) -> Option<String> {
    let head = receipt.lines().next()?;
    head.rsplit_once(". base ")
        .map(|(_, b)| b.trim().to_string())
}

#[test]
fn a_written_file_that_numbers_its_blocks_again_gets_no_base_and_a_next_step() {
    let tmp = with_contract();
    let cwd = tmp.path();
    let batch = format!(
        "base: {}\n---\n@insert\nref: p4\nplace: after\nparagraphs: A new clause.\n",
        base(cwd, "contract.docx")
    );
    let out = stetdoc(
        cwd,
        &["--json", "edit", "contract.docx", "-o", "edited.docx"],
        &batch,
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(json["receipt"]["base"].is_null(), "{json}");
    assert!(
        json["next"]
            .as_str()
            .unwrap()
            .starts_with("stetdoc view edited.docx ("),
        "{json}"
    );
    // The refs minted before the write name other blocks in the written file, so the receipt does not carry them (#38).
    assert_eq!(json["receipt"]["added"], serde_json::json!([]), "{json}");
    assert_eq!(json["receipt"]["added_count"], 1, "{json}");
    assert_eq!(
        json["receipt"]["operations"][0]["added"],
        serde_json::json!([]),
        "{json}"
    );
    assert!(
        json["receipt"]["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["ref"].is_null()),
        "{json}"
    );
    let receipt =
        text(&stetdoc(cwd, &["edit", "contract.docx", "-o", "again.docx"], &batch).stdout);
    assert_eq!(receipt_base(&receipt), None, "{receipt}");
    assert!(receipt.contains("\n0 insert p4: "), "{receipt}");
    assert!(receipt.contains("\nnew: "), "{receipt}");
    assert!(
        receipt.contains("\nnext: stetdoc view again.docx ("),
        "{receipt}"
    );
}

#[test]
fn a_written_file_that_numbers_its_blocks_again_keeps_the_batchs_names_without_refs() {
    // Decision 0030: a name's ref is minted before the write, so it is dropped as `added` is (#38).
    let tmp = with_contract();
    let cwd = tmp.path();
    let batch = format!(
        "base: {}\n---\n@split\nref: p4\nat: 3\nas: cut\n---\n@paragraph\nref: $cut\nalign: center\n",
        base(cwd, "contract.docx")
    );
    let out = stetdoc(
        cwd,
        &["--json", "edit", "contract.docx", "-o", "edited.docx"],
        &batch,
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(json["receipt"]["base"].is_null(), "{json}");
    assert!(
        json["receipt"]["operations"][0]["names"]["cut"].is_null(),
        "{json}"
    );
    assert!(
        json["receipt"]["text"]
            .as_str()
            .unwrap()
            .contains("$cut is new"),
        "{json}"
    );
}
