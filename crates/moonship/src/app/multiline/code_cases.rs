//! What blocks of code do under Return, Tab and Shift+Tab, case by case.
//!
//! T3 Code's cases, under the MIT License (see LICENSE-T3CODE), and some more.

use super::*;

/// `~|` is where the caret is, in what is given and in what comes of it.
fn placed(text: &str) -> (String, usize) {
    (text.replacen("~|", "", 1), text.find("~|").unwrap_or_else(|| panic!("no caret in {text:?}")))
}

fn apply(text: &str, edit: &Edit) -> String {
    let mut after = text.to_owned();
    after.replace_range(edit.cut.clone(), &edit.text);
    after
}

fn entered(text: &str) -> Option<String> {
    let (text, at) = placed(text);
    let edit = goes_on(&text, at, at)?;
    let mut after = apply(&text, &edit);
    after.insert_str(edit.to, "~|");
    Some(after)
}

#[test]
fn a_return_behind_the_row_that_opens_a_block_makes_the_one_that_closes_it() {
    for (text, after) in [
        ("```ts~|", "```ts\n~|\n```"),
        ("~~~py~|", "~~~py\n~|\n~~~"),
        ("`````~|", "`````\n~|\n`````"),
        // What was written under it stays under it.
        ("```~|\nLook at this.", "```\n~|\n```\nLook at this."),
        ("Look at this:\n```~|\n\n```rust\nlet a = 1;\n```", "Look at this:\n```\n~|\n```\n\n```rust\nlet a = 1;\n```"),
        ("```~|\n\n```\nlet a = 1;\n```", "```\n~|\n```\n\n```\nlet a = 1;\n```"),
        // One that is closed already gets a line.
        ("```rust~|\nlet a = 1;\n```", "```rust\n~|\nlet a = 1;\n```"),
        ("```rust~|\nlet a = 1;\n```\n```py\nunfinished", "```rust\n~|\nlet a = 1;\n```\n```py\nunfinished"),
        // In an item of a list it is set in as the item's words are.
        ("1. Look:\n   ```~|", "1. Look:\n   ```\n   ~|\n   ```"),
        ("- ```js~|", "- ```js\n  ~|\n  ```"),
    ] {
        assert_eq!(entered(text).as_deref(), Some(after), "{text:?}");
    }
    // Ticks in the words, two of them, or none.
    for text in ["```code```~|", "``~|", "words~|", "~|```ts", "    ```~|"] {
        assert_eq!(entered(text), None, "{text:?}");
    }
}

#[test]
fn a_return_in_a_block_begins_a_line_set_in_as_the_one_before() {
    for (text, after) in [
        ("```\nfunction f() {\n  body()~|", "```\nfunction f() {\n  body()\n  ~|"),
        ("```\n\tbo~|dy()\n```", "```\n\tbo\n\t~|dy()\n```"),
        ("```\n- a~|\n```", "```\n- a\n~|\n```"),
        // A row of the other kind, or a shorter one, is code.
        ("````\n```~|", "````\n```\n~|"),
        ("~~~\n```~|", "~~~\n```\n~|"),
    ] {
        assert_eq!(entered(text).as_deref(), Some(after), "{text:?}");
    }
    assert_eq!(entered("```\na\n```\nwords~|"), None);
    assert_eq!(entered("```\na\n```~|"), None);
}

#[test]
fn two_empty_lines_at_its_end_leave_a_block() {
    let mut text = "```\nflush()~|\n```".to_owned();
    for after in ["```\nflush()\n~|\n```", "```\nflush()\n\n~|\n```", "```\nflush()\n```\n~|"] {
        text = entered(&text).unwrap();
        assert_eq!(text, after);
    }
    for (text, after) in [
        // One that is not closed yet is.
        ("```\nflush()\n\n~|", "```\nflush()\n```\n~|"),
        // An empty line that is there is the one it goes to.
        ("```\na\n\n~|\n```\n\nand then", "```\na\n```\n~|\nand then"),
        ("```\na\n\n~|\n```\nand then", "```\na\n```\n~|\nand then"),
        // Two in the middle are code.
        ("```\na\n\n~|\nb\n```", "```\na\n\n\n~|\nb\n```"),
    ] {
        assert_eq!(entered(text).as_deref(), Some(after), "{text:?}");
    }
}

#[test]
fn a_closing_row_that_is_typed_takes_the_place_of_the_one_made() {
    for (text, gone) in [
        ("```\nconst a = 1\n```~|\n```", Some("\n```")),
        ("```\nconst a = 1\n```~|\n\n```\nand then", Some("\n\n```")),
        ("```\na\n```~|\n```\nand then\n```js\nb\n```", Some("\n```")),
        ("```\nconst a = 1\n```~|", Some("")),
        ("```\nconst a = 1\n```~|\nand then", Some("")),
        // The next block is another.
        ("```\na\n```~|\n```js\nb", Some("")),
        ("```\na\n```~|\n```\nb\n```", Some("")),
        ("```~|", None),
        ("```\n``~|\n```", None),
        ("~~~\n```~|\n~~~", None),
    ] {
        let (text, at) = placed(text);
        assert_eq!(closed(&text, at).map(|gone| text[gone].to_owned()).as_deref(), gone, "{text:?}");
    }
}

#[test]
fn tab_sets_the_lines_of_code_in_and_shift_tab_out() {
    let held = |code: &str, from: usize, to: usize, out: bool| {
        let text = format!("```\n{code}\n```");
        let edit = moves(&text, from + 4, to + 4, out).unwrap();
        let after = apply(&text, &edit);
        (after.strip_prefix("```\n").and_then(|code| code.strip_suffix("\n```")).unwrap().to_owned(), edit.from - 4, edit.to - 4)
    };
    assert_eq!(held("one\ntwo\nthree", 1, 9, false), ("  one\n  two\n  three".into(), 3, 15));
    assert_eq!(held("  one\n  two", 2, 9, true), ("one\ntwo".into(), 0, 5));
    // A line that has nothing stays so.
    assert_eq!(held("a\n\nb", 0, 4, false).0, "  a\n\n  b");
    // What is out already stays, and the key is the block's all the same.
    assert_eq!(held("one\ntwo", 0, 7, true), ("one\ntwo".into(), 0, 7));
    assert_eq!(held("  a\n  b", 2, 5, true), ("a\nb".into(), 0, 2));
    assert_eq!(held("one\ntwo", 0, 7, false), ("  one\n  two".into(), 2, 11));
    assert_eq!(held("\tone", 2, 2, true), ("one".into(), 1, 1));
    // With nothing chosen it is two blanks at the caret.
    assert_eq!(held("let a", 3, 3, false), ("let   a".into(), 5, 5));
    // A line that is chosen to its end, its break with it, is that line.
    assert_eq!(held("one\ntwo", 0, 4, false), ("  one\ntwo".into(), 2, 6));
    assert_eq!(held("one", 0, 4, false).0, "  one");
    let text = "words\n```\na\n```\nmore";
    assert_eq!(moves(text, 2, 2, false), None);
    assert_eq!(moves(text, 11, text.len(), false), None);
}

#[test]
fn the_blocks_of_a_text_are_found_with_what_is_in_them() {
    let text = "a\n```rs\nlet a;\n```\nb\n~~~\n```\n~~~\n- c\n  ```\n  d\ne\n```\nf";
    let found: Vec<_> = blocks(text).iter().map(|block| (text[block.opens.clone()].trim(), &text[block.code.clone()], block.closes.is_some())).collect();
    assert_eq!(found, [("```rs", "\nlet a;", true), ("~~~", "\n```", true), ("```", "\n  d", false), ("```", "\nf", false)]);
    assert!(inside(text, text.find("let").unwrap()) && !inside(text, text.find("b\n").unwrap()));
}

/// What is chosen may end in any letter, one of several bytes as well.
#[test]
fn tab_sets_in_what_is_chosen_whatever_letter_it_ends_with() {
    for end in ["sayacı", "boş", "dağ", "café", "“so”", "a → b", "…", "🙂", "e\u{301}", "b"] {
        let line = format!("let x = 1; // {end}");
        let text = format!("```\n{line}\n{line}\n```\nçok");
        for (from, to) in [(4, 4 + line.len()), (5, 4 + line.len()), (4, 5 + 2 * line.len()), (4 + line.len() - end.len(), 5 + 2 * line.len())] {
            let two = to > 4 + line.len();
            let edit = moves(&text, from, to, false).unwrap();
            let set_in = apply(&text, &edit);
            assert_eq!(set_in, format!("```\n  {line}\n{}{line}\n```\nçok", if two { "  " } else { "" }), "{end}");
            let back = moves(&set_in, edit.from, edit.to, true).unwrap();
            assert_eq!((apply(&set_in, &back), back.from, back.to), (text.clone(), from, to), "{end}");
        }
    }
}
