import Testing
import UIKit
import XCTest

@testable import Moonship

/// A field that opens with words in it is written on at their end, not where SwiftUI says a caret is that
/// nobody has put there yet.
@MainActor @Suite(.serialized) struct FieldCaretTests {
    private func write(_ words: String, into talk: ScriptedChat, at caret: Int? = nil) async throws {
        try await talk.until { talk.field != nil }
        let field = try #require(talk.field)
        #expect(field.becomeFirstResponder())
        try await Task.sleep(for: .milliseconds(300))
        if let caret { field.selectedRange = NSRange(location: caret, length: 0) }
        try await Task.sleep(for: .milliseconds(100))
        field.insertText(words)
        try await Task.sleep(for: .milliseconds(100))
    }

    @Test func aChatThatOpensWithADraftIsWrittenOnAtItsEnd() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.feed.change(to: "Mend")
        try await talk.appear()
        try await write(" the lock", into: talk)
        #expect(talk.feed.draft == "Mend the lock")
    }

    @Test func aDraftThatComesLaterIsWrittenOnAtItsEnd() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        try await Task.sleep(for: .milliseconds(200))
        talk.feed.write("Mend")
        try await Task.sleep(for: .milliseconds(200))
        try await write(" the lock", into: talk)
        #expect(talk.feed.draft == "Mend the lock")
        // Where the person puts the caret it stays, and there one writes, and talks.
        let field = try #require(talk.field)
        field.selectedRange = NSRange(location: 4, length: 0)
        try await talk.until { talk.feed.spoken.selection == 4..<4 }
        field.insertText(" all of")
        try await talk.until { talk.feed.draft == "Mend all of the lock" }
        #expect(talk.feed.spoken.selection == 11..<11)
    }

    /// Other words came into the field, as from another computer: where one was in the old ones says nothing.
    @Test func otherWordsAreWrittenOnAtTheirEnd() async throws {
        for leaves in [false, true] {
            let talk = try await ScriptedChat()
            defer { talk.end() }
            try await talk.appear()
            try await write("Mend", into: talk)
            #expect(talk.feed.draft == "Mend")
            if leaves { _ = talk.field?.resignFirstResponder() }
            try await Task.sleep(for: .milliseconds(200))
            talk.feed.write("Draw less in the list")
            try await Task.sleep(for: .milliseconds(200))
            try await write(" now", into: talk)
            #expect(talk.feed.draft == "Draw less in the list now", "leaves: \(leaves)")
        }
    }
}

/// The same in the field of new work.
@MainActor final class StartFieldCaretTests: XCTestCase {
    func testNewWorkThatOpensWithADraftIsWrittenOnAtItsEnd() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        let (fleet, words) = (stage.fleet, "Mend")
        fleet.startDraft.words = words
        fleet.startWorkspace()
        try await stage.until("There is no field") { stage.area(words) != nil }
        let field = try XCTUnwrap(stage.area(words))
        if !field.isFirstResponder { XCTAssertTrue(field.becomeFirstResponder()) }
        try await Task.sleep(for: .milliseconds(400))
        field.insertText(" the lock")
        try await stage.until("It was not written at the end: \(fleet.startDraft.words)") {
            fleet.startDraft.words == "Mend the lock"
        }
        XCTAssertEqual(fleet.startDraft.spoken.selection, 13..<13)
        // Other words are written on at their end, too.
        // Not in the very moment in which one still types.
        try await Task.sleep(for: .milliseconds(300))
        fleet.startDraft.words = "Draw less in the long list"
        try await stage.until("The field does not have the other words: \(field.text ?? "")") {
            field.text == "Draw less in the long list"
        }
        try await Task.sleep(for: .milliseconds(200))
        field.insertText(" now")
        try await stage.until("Other words were not written on at their end: \(fleet.startDraft.words)") {
            fleet.startDraft.words == "Draw less in the long list now"
        }
    }
}
