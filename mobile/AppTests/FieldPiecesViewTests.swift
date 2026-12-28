import SwiftUI
import Testing
import UIKit

@testable import Moonship

/// The things in the words of a field, in the field itself: how each is drawn, passed, taken away and opened.
@MainActor @Suite(.serialized) struct FieldPiecesViewTests {
    private func chat(_ files: [String]) async throws -> ScriptedChat {
        let talk = try await ScriptedChat()
        talk.computer.files = files
        try await talk.appear()
        return talk
    }

    /// Puts the words into the field and the caret where "|" stands in them, and waits for what they name.
    private func writing(_ text: String, in talk: ScriptedChat, names: Int = 1) async throws -> UITextView {
        let words = text.replacing("|", with: "")
        talk.feed.write(words)
        let field = try #require(talk.field)
        if !field.isFirstResponder { #expect(field.becomeFirstResponder()) }
        try await talk.until { talk.caret != nil && field.text == words && drawn(in: field).names == names }
        let at = text.utf16.firstIndex(of: UInt16(of: "|")) ?? text.endIndex
        field.selectedRange = NSRange(location: text.utf16.distance(from: text.startIndex, to: at), length: 0)
        return field
    }

    private func written(_ field: UITextView) -> String {
        ((field.text ?? "") as NSString).replacingCharacters(
            in: NSRange(location: field.selectedRange.location, length: 0), with: "|")
    }

    /// What the lines of a field show for its words, and how many things there are in them.
    private func drawn(in field: UITextView) -> (words: String, names: Int) {
        guard let layout = field.textLayoutManager else { return ("", 0) }
        var (words, names) = ("", 0)
        layout.enumerateTextLayoutFragments(from: layout.documentRange.location, options: [.ensuresLayout]) { part in
            if let shown = (part.textElement as? NSTextParagraph)?.attributedString {
                words += shown.string.replacing("\u{2060}", with: "")
                shown.enumerateAttribute(
                    .init("moonship.field-piece"), in: NSRange(location: 0, length: shown.length)
                ) { mark, _, _ in if mark != nil { names += 1 } }
            }
            return true
        }
        return (words, names)
    }

    private func pieces(of field: UITextView) throws -> FieldPieces {
        try #require(field.gestureRecognizers?.lazy.compactMap { $0.delegate as? FieldPieces }.first)
    }

    @Test func aFileInTheWordsIsDrawnAsItsNameAndStaysAsItWasWritten() async throws {
        let talk = try await chat(["src/app/feed.rs", "README.md"])
        defer { talk.end() }
        let field = try await writing("Look at @src/app/feed.rs, then @README.md now|", in: talk, names: 2)
        #expect(drawn(in: field).words == "Look at \u{a0}feed.rs, then \u{a0}README.md now")
        // What is copied, and what goes to the agent, are the words.
        #expect(field.text == "Look at @src/app/feed.rs, then @README.md now" && talk.feed.draft == field.text)
        field.selectAll(nil)
        #expect(field.selectedTextRange.flatMap(field.text(in:)) == talk.feed.draft)
        // One that is not there, and what is in code, are only words.
        #expect(try await drawn(in: writing("@src/none.rs and `@README.md` now|", in: talk, names: 0)).names == 0)
        // While it is written it is none; once something stands behind it, it is.
        let next = try await writing("See @README.md|", in: talk, names: 0)
        next.insertText(" ")
        try await talk.until { drawn(in: next).names == 1 }
    }

    @Test func oneBackspaceTakesAllOfItAndACaretGoesOverIt() async throws {
        let talk = try await chat(["src/app/feed.rs"])
        defer { talk.end() }
        let field = try await writing("Look at @src/app/feed.rs| now", in: talk)
        field.deleteBackward()
        try await talk.until { talk.feed.draft == "Look at  now" && written(field) == "Look at | now" }
        // One step back brings all of it again.
        field.undoManager?.undo()
        try await talk.until { talk.feed.draft == "Look at @src/app/feed.rs now" }
        // A step into it from either side leads over it.
        _ = try await writing("Look at |@src/app/feed.rs now", in: talk)
        try await Task.sleep(for: .milliseconds(60))
        field.selectedRange = NSRange(location: 9, length: 0)
        try await talk.until { written(field) == "Look at @src/app/feed.rs| now" }
        field.selectedRange = NSRange(location: 23, length: 0)
        try await talk.until { written(field) == "Look at |@src/app/feed.rs now" }
    }

    /// The first press in a field is for its keyboard; one on a file or a conversation opens it then.
    @Test func aPressOpensItWhereOneWritesAlready() async throws {
        let talk = try await chat(["src/app/feed.rs"])
        defer { talk.end() }
        let field = try await writing("Look at @src/app/feed.rs:12 now|", in: talk)
        let pieces = try pieces(of: field)
        var opened = [FieldOpens]()
        pieces.leads = { what in { opened.append(what) } }
        func middle(_ at: Int, _ long: Int) throws -> CGPoint {
            let start = try #require(field.position(from: field.beginningOfDocument, offset: at))
            let end = try #require(field.position(from: start, offset: long))
            let box = field.firstRect(for: try #require(field.textRange(from: start, to: end)))
            return CGPoint(x: box.midX, y: box.midY)
        }
        let place = try middle(8, 19)
        let open = try #require(pieces.opens(at: place))
        open()
        #expect(opened == [.file(ChatLink(path: "src/app/feed.rs", line: 12))])
        #expect(try pieces.opens(at: middle(0, 7)) == nil && pieces.opens(at: middle(28, 3)) == nil)
        field.resignFirstResponder()
        #expect(pieces.opens(at: place) == nil)
    }

    /// The row is as high as its lines: it is measured with each as wide as it is drawn.
    @Test(arguments: [180, 240, 320, 700] as [CGFloat]) func theLinesAreAsManyAsAreMeasured(width: CGFloat) async throws
    {
        let files = [
            "src/app/feed.rs", "docs/a-very-long-name-of-a-page-that-has-no-room-in-one-line-of-a-phone.md",
            "my notes.md", "mobil/ışık şeması.md",
        ]
        let names = FieldNames(files: await ChatFiles.of(files), commands: ["/tidy": true])
        for words in [
            "Look at @src/app/feed.rs, @src/app/feed.rs and @src/app/feed.rs:12-30 (@src/app/feed.rs) once more.",
            "@docs/a-very-long-name-of-a-page-that-has-no-room-in-one-line-of-a-phone.md and the rest of it",
            "Then @\"my notes.md\", /tidy, @\"mobil/ışık şeması.md\" and “Mend the parser of the notes” (moonship chat read claude:3f2a9c1e) x",
            "First\n@src/app/feed.rs \nand @src/app/feed.rs @src/app/feed.rs @src/app/feed.rs @src/app/feed.rs @src/app/feed.rs",
        ] {
            let field = UITextView(usingTextLayoutManager: true)
            (field.textContainerInset, field.textContainer.lineFragmentPadding) = (.zero, 0)
            field.frame = CGRect(x: 0, y: 0, width: width, height: 800)
            field.font = .systemFont(ofSize: 17)
            field.text = words
            let pieces = FieldPieces()
            pieces.know(names)
            pieces.draw(in: field)
            field.layoutIfNeeded()
            #expect(drawn(in: field).names > 0, "\(words)")
            let high = field.sizeThatFits(CGSize(width: width, height: .greatestFiniteMagnitude)).height
            let measured = UIHostingController(rootView: Text(pieces.sized(words, 17)).font(.system(size: 17)))
                .sizeThatFits(in: CGSize(width: width, height: .greatestFiniteMagnitude)).height
            let line = UIFont.systemFont(ofSize: 17).lineHeight
            #expect((high / line).rounded() == (measured / line).rounded(), "\(width): \(words)")
        }
    }

    /// A name that was cut as its field was narrow for a moment is whole again once there is room.
    @Test func aNameIsWholeAgainInAWiderField() async throws {
        let field = UITextView(usingTextLayoutManager: true)
        field.frame = CGRect(x: 0, y: 0, width: 100, height: 200)
        (field.font, field.text) = (.systemFont(ofSize: 17), "In @src/application.rs now")
        let pieces = FieldPieces()
        pieces.know(FieldNames(files: await ChatFiles.of(["src/application.rs"])))
        pieces.draw(in: field)
        #expect(drawn(in: field).words.contains("…"))
        field.frame.size.width = 300
        field.layoutIfNeeded()
        pieces.draw(in: field)
        #expect(drawn(in: field).words == "In \u{a0}application.rs now")
    }

    /// Another conversation of the same computer is offered by its name, past a blank too, and stands in the words
    /// with the command that reads it.
    @Test func anotherConversationIsNamedInAMessage() async throws {
        let talk = try await FieldOthersTests.talking()
        defer { talk.end() }
        talk.computer.files = ["README.md"]
        try await talk.appear()
        talk.feed.write("As in ")
        let field = try #require(talk.field)
        #expect(field.becomeFirstResponder())
        try await talk.until { talk.caret == 6 }
        for letter in "@rain" { field.insertText(String(letter)) }
        try await talk.until { talk.shows("suggest-Rain by the hour") }
        for letter in " by" { field.insertText(String(letter)) }
        try await Task.sleep(for: .milliseconds(60))
        try await talk.press("suggest-Rain by the hour")
        let words = "As in “Rain by the hour” (moonship chat read codex:bb2) "
        try await talk.until { talk.feed.draft == words && drawn(in: field).names == 1 }
        #expect(drawn(in: field).words == "As in \u{a0}Rain\u{a0}by\u{a0}the\u{a0}hour ")
        field.deleteBackward()
        field.deleteBackward()
        try await talk.until { talk.feed.draft == "As in " }
    }
}
