//! Which scripts open a pull request, and which only write of one: Orca's
//! cases, under the MIT License (see LICENSE-ORCA).

use super::{Pull, opened};

const URL: &str = "https://github.com/stablyai/orca/pull/42";

const OPENS: [(&str, &str); 13] = [
    ("a create chained on a heredoc declaration line", "cat <<'EOF' > body.md && gh pr create --body-file body.md\nFixes #12\nEOF"),
    ("a create after a <<< here-string", "cat <<<EOF\ngh pr create --fill"),
    ("a create after a quoted <<EOF", "git commit -m \"fix <<EOF handling\"\ngh pr create --fill"),
    ("a create after a commented <<EOF", "# document <<EOF syntax\ngh pr create --fill"),
    ("a create after a CRLF-terminated heredoc", "cat <<'EOF' > body.md\r\nFixes #12\r\nEOF\r\ngh pr create --body-file body.md"),
    (
        "a create whose quoted $(cat <<EOF) body has an odd quote and names gh pr list",
        "gh pr create --title \"Fix\" --body \"$(cat <<'EOF'\n## Summary\n- Supports 6\" screens\n- Reads gh pr list output\nEOF\n)\"",
    ),
    (
        "a create whose quoted $(cat <<'PR-BODY') body has an odd quote and names gh pr list",
        "gh pr create --title \"Fix\" --body \"$(cat <<'PR-BODY'\n- Supports 6\" screens\n- Reads gh pr list output\nPR-BODY\n)\"",
    ),
    (
        "a create whose quoted $(cat <<\\EOF) body has an odd quote and names gh pr list",
        "gh pr create --title \"Fix\" --body \"$(cat <<\\EOF\n- Supports 6\" screens\n- Reads gh pr list output\nEOF\n)\"",
    ),
    ("a create after a hyphenated heredoc", "cat <<PR-BODY > body.md\nReads gh pr list\nPR-BODY\ngh pr create --body-file body.md"),
    ("a create chained on a double-quoted hyphenated heredoc declaration line", "cat <<\"PR-BODY\" > body.md && gh pr create --body-file body.md\nReads gh pr list\nPR-BODY"),
    ("a create chained on a tab-stripped hyphenated heredoc declaration line", "cat <<-'END-OF-BODY' > body.md && gh pr create --body-file body.md\n\tReads gh pr list\n\tEND-OF-BODY"),
    ("a create after arithmetic (( 1 << $n )), $((1 << $n)) and $[1 << $n] shifts", "n=2\n(( mask = 1 << $n ))\nmask=$((1 << $n))\nmask=$[1 << $n]\ngh pr create --fill"),
    ("a create after a heredoc opened inside backticks", "notes=`cat <<EOF`\nReads gh pr list\nEOF\ngh pr create --fill"),
];

const WRITES: [&str; 3] = ["cat <<'EOF' > notes.md\ngh pr create --fill\nEOF", "cat <<'PR-BODY' > notes.md\ngh pr create --fill\nPR-BODY", "cat <<\\EOF > notes.md\ngh pr create --fill\nEOF"];

#[test]
fn every_script_that_opens_a_pull_request_is_known_and_none_that_writes_of_one() {
    for (name, script) in OPENS {
        assert_eq!(opened(script, URL), [Pull::at(URL).unwrap()], "{name}");
    }
    for script in WRITES {
        assert_eq!(opened(script, URL), [], "{script}");
    }
}
