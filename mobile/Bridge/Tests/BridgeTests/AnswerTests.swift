import Testing

@testable import MoonshipBridge

/// What is read of an answer beside its blocks: the file a fence names, a table to copy, the
/// colours of code, and the quotes that a message begins with.
@Suite struct AnswerTests {
    @Test func aFenceNamesItsFileAsAgentsWriteIt() {
        for (info, file) in [
            ("rust title=\"src/render.rs\"", "src/render.rs"), ("rust:src/a.rs", "src/a.rs"), ("src/a.rs", "src/a.rs"),
            ("ts file=web/app.tsx", "web/app.tsx"), ("rust", ""), ("sh", ""), ("", ""), ("diff --git", ""),
        ] {
            #expect(ChatMarkdown.file(info) == file, "\(info)")
        }
        #expect(
            ChatMarkdown.blocks("```rust:src/a.rs\nfn a() {}\n```")
                == [.code(lang: "rust:src/a.rs", text: "fn a() {}", open: false, file: "src/a.rs")])
    }

    @Test func aTableIsCopiedWholeAsMarkdownCSVAndForASpreadsheet() throws {
        let source = "| Name | Note |\n|:--|--:|\n| a, b | say \"hi\" |\n| c\\|d | 3 |"
        guard case .table(let align, let head, let rows)? = ChatMarkdown.blocks(source).first else {
            Issue.record("no table")
            return
        }
        let copies = ChatTableCopies(align: align, head: head, rows: rows)
        #expect(copies.markdown == "| Name | Note |\n| :--- | ---: |\n| a, b | say \"hi\" |\n| c\\|d | 3 |\n")
        #expect(copies.csv == "Name,Note\r\n\"a, b\",\"say \"\"hi\"\"\"\r\nc|d,3\r\n")
        #expect(copies.cells == "Name\tNote\na, b\tsay \"hi\"\nc|d\t3\n")
    }

    /// The pieces that have a colour, each with the first letter of its tone.
    private func colours(_ lang: String, _ code: String) -> [String] {
        let bytes = Array(code.utf8)
        return (CodeWords(lang)?.runs(code) ?? []).map { run in
            "\("\(run.tone)".prefix(1)) " + String(decoding: bytes[run.range], as: UTF8.self)
        }
    }

    @Test func codeHasTheColoursOfItsLanguage() {
        #expect(
            colours("rust", "fn at<'a>(s: &'a str) -> u8 { s.len() } // é 'x'\nlet c = '\\n'; let n = 0xff; Rgb(1..=2)")
                == ["w fn", "c // é 'x'", "w let", "t '\\n'", "w let", "n 0xff", "t Rgb", "n 1", "n 2"])
        #expect(
            colours("swift", "/* two\nlines */ let s = \"a \\\" b\" + \"\"\"\nmore\n\"\"\"")
                == ["c /* two\nlines */", "w let", "t \"a \\\" b\"", "t \"\"\"\nmore\n\"\"\""])
        #expect(colours("py", "x = f'{a}'  # don't\nif None: pass") == ["t '{a}'", "c # don't", "w if None", "w pass"])
        #expect(colours("sh", "echo \"$HOME\" $# # said\nfor i in 1 2; do x; done") == ["t \"$HOME\"", "c # said", "w for", "w in", "n 1 2", "w do", "w done"])
        #expect(colours("json", "{\"a\": [1.5, true]}") == ["t \"a\"", "n 1.5", "w true"])
        #expect(colours("yaml", "a: don't # why\nb: 'x'") == ["c # why", "t 'x'"])
        #expect(colours("sql", "select 'it' FROM t -- all") == ["w select", "t 'it'", "w FROM", "c -- all"])
        #expect(
            colours("html", "<a href=\"x\">don't</a><!-- no -->") == ["w a", "t href", "t \"x\"", "w a", "c <!-- no -->"])
        #expect(
            colours("css", ".a { color: #fff; width: 12px } @media (x) {}") == ["t color", "n #fff", "t width", "n 12px", "w @media"])
        #expect(CodeWords("text") == nil && CodeWords("") == nil)
        // A text that ends in the middle of anything is read to its end.
        for code in ["\"", "'", "/*", "\"\"\"a", "a\\", "'\\", "<a href=\"", "<!--", "é"] {
            for lang in ["rust", "swift", "ts", "py", "sh", "yaml", "sql", "html", "css", "json"] { _ = colours(lang, code) }
        }
    }

    @Test func aMessageIsTakenApartIntoItsQuotesAndItsOwnWords() throws {
        let sent = "> **Claude Code**\n>\n> **One** of them.\n> Two.\n\n> **src/a.rs:1-2**\n> ```rust\n> let a = 1;\n> ```\n\nWhy?\n> not this"
        let parts = try #require(ChatQuote.parts(of: sent))
        #expect(parts.words == "Why?\n> not this")
        #expect(parts.quotes.map(\.from) == ["Claude Code", "src/a.rs:1-2"])
        #expect(parts.quotes[0].text == "**One** of them.\nTwo." && parts.quotes[0].line == "One of them.")
        #expect(parts.quotes[1].text == "let a = 1;" && parts.quotes[1].code == "rust" && parts.quotes[1].line == "let a = 1;")
        // One with nothing beside its quote, and one that quotes in another way, stay as they were written.
        for whole in ["> **Claude Code**\n> One.", "> One.\n\nWhy?", "Why? > no", ""] { #expect(ChatQuote.parts(of: whole) == nil) }
    }
}
