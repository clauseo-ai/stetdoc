//! What to say when the first word is not a command. Agents that have not read the skill guess commands from habit
//! (`read`, `cat`, `find`, `grep`), and clap's nearest-spelling tip points them the wrong way (`read` to `replace`). The
//! likely guesses are refused with the exact command to run instead, built from the words they typed, so the next call
//! succeeds and each task keeps one command. Any other word gets the short list of commands.
//!
//! They are refusals and not hidden aliases: an alias would teach the agent a command that the skill, the reference and
//! the MCP tools never name, and `find` would hide how `view --find` pages and reports matches.

use crate::output::Failure;

/// The line that ends every refusal here.
const LEARN: &str = "Learn the loop: stetdoc skills get core";

/// Each command, with one line on what it is for. A test checks that it lists every command and nothing else.
pub const COMMANDS: &[(&str, &str)] = &[
    (
        "view",
        "read a document: an outline, a range, a clause, a search (--find), the revisions, the comments",
    ),
    (
        "lookup",
        "find a defined term, a cross-reference, or what refers to a clause",
    ),
    (
        "inspect",
        "the formatting of a block, or the styles, lists or sections",
    ),
    ("replace", "replace text in one step, as tracked changes"),
    ("comment", "comment on text in one step"),
    ("edit", "apply a batch of operations"),
    ("check", "validate, and show every revision by author"),
    (
        "compare",
        "write a redline of two documents as tracked changes",
    ),
    (
        "unpack",
        "write a working copy of a .docx to edit as text files",
    ),
    ("pack", "write a working copy back into the .docx"),
    ("skills", "print the agent skill: stetdoc skills get core"),
    ("init", "install the skill for your agents"),
    ("capabilities", "list the operations and refusal codes"),
    ("mcp", "serve the commands as MCP tools"),
];

/// The refusal for `word`, the first argument, which is not a command. `rest` are the arguments after it.
pub fn refusal(word: &str, rest: &[String]) -> Failure {
    let lower = word.to_ascii_lowercase();
    let positional: Vec<&String> = rest.iter().filter(|a| !a.starts_with('-')).collect();
    let file = positional
        .iter()
        .find(|a| is_document(a))
        .map_or_else(|| "FILE.docx".to_string(), |a| quote(a));
    let text = positional
        .iter()
        .find(|a| !is_document(a))
        .map_or_else(|| "TEXT".to_string(), |a| quote(a));
    match lower.as_str() {
        "read" | "cat" | "show" | "open" | "print" | "dump" | "display" | "text" | "get" => {
            Failure::usage(
                format!("stetdoc has no `{word}` command. To read a document, use `view`."),
                format!(
                    "Run: stetdoc view {file}\nIt shows the document, or an outline of a long one; then add --range p40..p60, \
                 --clause 4.2 or --find TEXT.\n{LEARN}"
                ),
            )
        }
        "find" | "search" | "grep" | "rg" | "locate" | "query" => Failure::usage(
            format!("stetdoc has no `{word}` command. To find text, use `view --find`."),
            format!(
                "Run: stetdoc view {file} --find {text}\nFor a defined term or a cross-reference, run: stetdoc lookup \
                 {file} {text}\n{LEARN}"
            ),
        ),
        "diff" | "redline" => Failure::usage(
            format!("stetdoc has no `{word}` command. To compare two documents, use `compare`."),
            format!("Run: stetdoc compare OLD.docx NEW.docx -o REDLINE.docx\n{LEARN}"),
        ),
        "validate" | "verify" | "lint" | "status" => Failure::usage(
            format!(
                "stetdoc has no `{word}` command. To validate and see the revisions, use `check`."
            ),
            format!("Run: stetdoc check {file}\n{LEARN}"),
        ),
        "help" => Failure::usage(
            "stetdoc has no `help` command.",
            format!("Run: stetdoc --help, or stetdoc COMMAND --help.\n{LEARN}"),
        ),
        _ if is_document(word) => Failure::usage(
            format!("`{word}` is a file, not a command. To read it, use `view`."),
            format!("Run: stetdoc view {}\n{LEARN}", quote(word)),
        ),
        _ => Failure::usage(format!("stetdoc has no `{word}` command."), list()),
    }
}

/// The commands, one line each, then how to learn the loop.
fn list() -> String {
    let width = COMMANDS
        .iter()
        .map(|(name, _)| name.len())
        .max()
        .unwrap_or(0);
    let mut out = String::from("The commands:\n");
    for (name, what) in COMMANDS {
        out.push_str(&format!("  {name:width$}  {what}\n"));
    }
    out.push_str(LEARN);
    out
}

/// Whether an argument names a Word document or a working copy.
fn is_document(arg: &str) -> bool {
    let lower = arg.to_ascii_lowercase();
    let lower = lower.trim_end_matches(['/', '\\']);
    [".docx", ".docm", ".dotx", ".dotm", ".stet"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

/// An argument as a shell reads it back: bare when it is plain, else in single quotes.
fn quote(arg: &str) -> String {
    let plain = !arg.is_empty()
        && arg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_./-:@%+=,".contains(c));
    if plain {
        arg.to_string()
    } else {
        format!("'{}'", arg.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::{COMMANDS, quote, refusal};
    use crate::cli::Cli;
    use clap::CommandFactory;

    fn next(word: &str, rest: &[&str]) -> String {
        let rest: Vec<String> = rest.iter().map(|s| (*s).to_string()).collect();
        let failure = refusal(word, &rest);
        let error = failure.error();
        format!("{} | {}", error.message(), error.next())
    }

    #[test]
    fn the_list_names_every_command_once() {
        let mut real: Vec<String> = Cli::command()
            .get_subcommands()
            .map(|s| s.get_name().to_string())
            .collect();
        let mut listed: Vec<String> = COMMANDS.iter().map(|(n, _)| (*n).to_string()).collect();
        real.sort();
        listed.sort();
        assert_eq!(real, listed);
    }

    #[test]
    fn a_guess_names_the_command_to_run_with_the_words_given() {
        let read = next("read", &["/w/Supply Agreement.docx"]);
        assert!(
            read.contains("Run: stetdoc view '/w/Supply Agreement.docx'"),
            "{read}"
        );
        let find = next("find", &["60 days", "/w/Supply Agreement.docx"]);
        assert!(
            find.contains("Run: stetdoc view '/w/Supply Agreement.docx' --find '60 days'"),
            "{find}"
        );
        assert!(
            find.contains("stetdoc lookup '/w/Supply Agreement.docx' '60 days'"),
            "{find}"
        );
        assert!(next("GREP", &[]).contains("stetdoc view FILE.docx --find TEXT"));
        assert!(next("a.docx", &[]).contains("Run: stetdoc view a.docx"));
    }

    #[test]
    fn the_help_starts_with_the_loop() {
        for help in [
            Cli::command().render_help().to_string(),
            Cli::command().render_long_help().to_string(),
        ] {
            let top: Vec<&str> = help.lines().take(5).collect();
            assert_eq!(
                top.first(),
                Some(&"Start here: read, edit, check."),
                "{help}"
            );
            assert!(
                top.iter().any(|l| l.contains("stetdoc view FILE.docx")),
                "{help}"
            );
            assert!(help.contains("stetdoc skills get core"), "{help}");
        }
    }

    #[test]
    fn quoting_reads_back_as_the_same_word() {
        assert_eq!(quote("a.docx"), "a.docx");
        assert_eq!(quote("it's.docx"), r"'it'\''s.docx'");
        assert_eq!(quote(""), "''");
    }
}
