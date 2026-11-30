//! The receipt of a command that writes a .docx (`edit -o`, `edit --in-place`, `compare`), told for the written file.
//!
//! A saved file opens in a new ref namespace (`GLOSSARY.md`, Ref namespace), so the base the edit ended at is not valid for
//! it. Opening the written bytes gives the base that the next open of that file will have, but refs are assigned again in
//! document order there, so the receipt's refs hold only when the edit added and retired no block. The two documents' readable
//! files say whether they do: when they are the same apart from the base, the receipt carries the written file's base and an
//! agent can chain the next batch from it; otherwise it carries no base, `next` says to view the written file, and it drops
//! the refs it minted for new blocks, which name other blocks in the written file (issue #38).

use crate::output::{Failure, to_json};
use std::collections::HashSet;
use std::path::Path;
use stetdoc_core::{Document, OpenOptions, Receipt};

/// The text and the JSON of a receipt, for the file it wrote.
pub struct Written {
    /// The receipt's text, its head line holding the written file's base or none, then `wrote` and any `next`.
    pub text: String,
    /// The receipt as JSON, with `base` and `text` for the written file. `base` is null when the refs changed.
    pub receipt: serde_json::Value,
    /// The `next` step, when there is one.
    pub next: Option<String>,
}

/// Retells `receipt`, which `session` produced, for `bytes` saved at `path`. `hint` is a `next` step to add even when the
/// base carries over, such as listing the revisions of a redline.
pub fn retell(
    session: &Document,
    receipt: &Receipt,
    bytes: &[u8],
    path: &Path,
    hint: Option<String>,
) -> Result<Written, Failure> {
    let reopened = Document::open(bytes.to_vec(), &OpenOptions::default())?;
    let kept = same_refs(session, &reopened)?;
    let old = format!(". base {}", receipt.base);
    let told = crate::output::receipt_text(receipt);
    let (told, json_receipt) = if kept {
        (told, receipt.clone())
    } else {
        without_new_refs(receipt, told)
    };
    let mut json = to_json(&json_receipt)?;
    let (head, next) = if kept {
        let base = reopened.base();
        json["base"] = serde_json::Value::String(base.clone());
        (told.replacen(&old, &format!(". base {base}"), 1), hint)
    } else {
        json["base"] = serde_json::Value::Null;
        let why = "the written file numbers its blocks again, so take the next base from a view";
        let view = hint.unwrap_or_else(|| format!("stetdoc view {}", path.display()));
        (told.replacen(&old, ".", 1), Some(format!("{view} ({why})")))
    };
    json["text"] = serde_json::Value::String(head.clone());
    let mut text = format!("{}\nwrote {}\n", head.trim_end(), path.display());
    if let Some(next) = &next {
        text.push_str(&format!("next: {next}\n"));
    }
    Ok(Written {
        text,
        receipt: json,
        next,
    })
}

/// The receipt and its text without the refs minted for the blocks the edit added (issue #38). Those refs are in the numbering
/// before the write, and the written file numbers its blocks again, so the same ref names another block there: an agent that
/// sent it in the next batch would edit that block without a word. The new blocks are shown as `new:`, and `added_count` still
/// says how many there are.
fn without_new_refs(receipt: &Receipt, told: String) -> (String, Receipt) {
    let mut r = receipt.clone();
    let minted: HashSet<String> = r
        .added
        .iter()
        .chain(r.operations.iter().flat_map(|o| o.added.iter()))
        .cloned()
        .collect();
    let mut text = told;
    for op in &mut r.operations {
        if op.added.is_empty() {
            continue;
        }
        let named = |refs: Vec<&String>| -> String {
            if refs.is_empty() {
                String::new()
            } else {
                format!(
                    " {}",
                    refs.iter()
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
        };
        let was = format!(
            "{} {}{}",
            op.index,
            op.op,
            named(op.blocks.iter().chain(op.added.iter()).collect())
        );
        let now = format!(
            "{} {}{}",
            op.index,
            op.op,
            named(op.blocks.iter().collect())
        );
        text = replace_line_start(&text, &format!("{was}:"), &format!("{now}:"));
        text = replace_line_start(&text, &format!("{was} ("), &format!("{now} ("));
        op.added.clear();
    }
    // A name's ref is minted too: the name stays, as new (decision 0030).
    for op in &mut r.operations {
        for (name, shown) in op.names.iter_mut() {
            if let Some(was) = shown.take() {
                text = text.replacen(&format!("${name} is {was}"), &format!("${name} is new"), 1);
            }
        }
    }
    r.added.clear();
    for block in &mut r.blocks {
        let Some(name) = block.r#ref.clone().filter(|n| minted.contains(n)) else {
            continue;
        };
        let prefix = format!("{name} ");
        if let Some(rest) = block.text.strip_prefix(&prefix) {
            let shown = format!("new: {rest}");
            text = replace_line_start(&text, &block.text, &shown);
            block.text = shown;
        }
        block.r#ref = None;
    }
    (text, r)
}

/// `text` with the first line that starts with `from` starting with `to` instead.
fn replace_line_start(text: &str, from: &str, to: &str) -> String {
    if let Some(rest) = text.strip_prefix(from) {
        return format!("{to}{rest}");
    }
    match text.split_once(&format!("\n{from}")) {
        Some((before, after)) => format!("{before}\n{to}{after}"),
        None => text.to_string(),
    }
}

/// Whether two documents give every block the same ref: their readable files are the same once each one's base is taken out.
fn same_refs(a: &Document, b: &Document) -> Result<bool, Failure> {
    let (fa, fb) = (a.files()?, b.files()?);
    if fa.files.len() != fb.files.len() {
        return Ok(false);
    }
    Ok(fa.files.iter().zip(&fb.files).all(|((na, ta), (nb, tb))| {
        na == nb && ta.replace(&fa.base, "") == tb.replace(&fb.base, "")
    }))
}
