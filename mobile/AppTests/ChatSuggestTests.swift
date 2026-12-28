import Testing
import UIKit

@testable import Moonship
@testable import MoonshipBridge

/// What a chat's field offers for the word being written: the files of its
/// workspace after "@", its commands after "/".
@MainActor @Suite(.serialized) struct ChatSuggestTests {
    /// A chat in sight, in a workspace of these files; nil: their list does
    /// not come.
    private func chat(_ files: [String]?) async throws -> ScriptedChat {
        let talk = try await ScriptedChat()
        talk.computer.files = files
        try await talk.appear()
        return talk
    }

    @Test func aFileIsOfferedHoweverItsNameIsWritten() async throws {
        let talk = try await chat(["docs/ışık.png", "docs/Şema.md", "İçerik.md"])
        defer { talk.end() }
        for (typed, path) in [
            ("@içerik", "İçerik.md"), ("@icerik", "İçerik.md"), ("@isik", "docs/ışık.png"), ("@IŞIK", "docs/ışık.png"),
            ("@sema", "docs/Şema.md"),
        ] {
            talk.feed.write(typed)
            try await talk.press("suggest-" + path)
            #expect(talk.feed.draft == "@" + path + " ")
            // The next is pressed in its own list, not in this one as it goes.
            try await talk.until { !talk.shows("suggest-" + path) }
        }
    }

    @Test func whatIsCalledSoComesFirstThenNamesThatBeginSoThenThoseThatHoldIt() async {
        let files = await ChatFiles.of([
            "a/string.c", "docs/Ring.md", "ring.ml", "ring/notes.md", "ringer.ml", "spring.txt",
        ])
        #expect(
            files.named("ring") == [
                "ring.ml", "docs/Ring.md", "ring/", "ringer.ml", "a/string.c", "spring.txt", "ring/notes.md",
            ])
        #expect(files.named("ring/") == ["ring/", "ring/notes.md"] && files.named("ring", most: 1) == ["ring.ml"])
        #expect(files.named("", most: 2) == ["ring.ml", "ringer.ml"] && files.named("box").isEmpty)
        // Its letters in their order, from three on; with a "/" those of the whole path.
        #expect(files.named("rgr") == ["ringer.ml"] && files.named("rr").isEmpty)
        #expect(files.named("r/nts") == ["ring/notes.md"] && files.named("docs/ring.md") == ["docs/Ring.md"])
        // What was used lately is first among those as near, and what is there no more is not offered.
        #expect(
            files.named("", lately: ["spring.txt", "gone.ml", "ring/notes.md", "spring.txt"], most: 3)
                == ["spring.txt", "ring/notes.md", "ring.ml"])
        #expect(files.named("ring", lately: ["ringer.ml"]).first == "ring.ml")
        #expect(await ChatFiles.of((0..<40).map { "src/part\($0).ml" }).named("part").count == 12)
        let (folder, file) = (ChatFiles.parts("src/app/talk/"), ChatFiles.parts("a.md"))
        #expect(folder.name == "talk/" && folder.folder == "src/app" && file.name == "a.md" && file.folder.isEmpty)
    }

    @Test func theFilesUsedLatelyAreThoseOpenedHereAndThoseTheConversationIsAbout() throws {
        var opened = OpenedFiles()
        for file in ["/work/web/a.ts", "/work/web/src/b.ts", "/work/api/c.rs", "/home/me/d.md", "/work/web/a.ts"] {
            opened.opens(file)
        }
        #expect(opened.from("/work/web/") == ["a.ts", "../api/c.rs", "src/b.ts"])
        let items = try [
            ["id": "u", "kind": "user", "text": "See @src/a.rs, and @b.md (@c) or @"],
            ["id": "s", "kind": "step", "verb": "run", "what": "ls"],
            ["id": "r", "kind": "step", "verb": "read", "what": "src/main.rs"],
            ["id": "e", "kind": "step", "verb": "edit", "what": "docs/x.md"],
        ].map { try #require(ChatItem(json: $0)) }
        #expect(ChatFeed.used(in: items) == ["docs/x.md", "src/main.rs", "c", "b.md", "src/a.rs"])
    }

    @Test func aWordWhoseListWasClosedStaysAsItIsUntilItsSignIsWrittenAnew() {
        let draft = StartDraft()
        draft.words = "Look at @ri"
        #expect(draft.mention?.typed == "ri")
        draft.shutMention()
        draft.words += "ng"
        #expect(draft.mention == nil)
        draft.words += " and @ri"
        #expect(draft.mention?.typed == "ri")
    }

    /// Of two as near to what was typed the agent's own is first, however
    /// long its path; a nearer one of another repository stands before it.
    @Test func theAgentsOwnFilesComeBeforeThoseOfOtherRepositories() async {
        let files = await ChatFiles.of([
            "../api/ring.ml", "../api/a.c", "src/deep/below/ring.ml", "src/spring.txt", "src/spring.txt",
        ])
        #expect(files.named("ring") == ["src/deep/below/ring.ml", "../api/ring.ml", "src/spring.txt"])
        #expect(
            files.named("") == [
                "src/spring.txt", "src/deep/below/ring.ml", "src/", "src/deep/", "src/deep/below/", "../api/a.c",
                "../api/ring.ml", "../api/",
            ])
    }

    /// A Mac may keep the syllables of a name in several pieces.
    @Test func aFileIsFoundHoweverItsNameIsKept() async {
        let path = "docs/한글.md".decomposedStringWithCanonicalMapping
        let files = await ChatFiles.of(["한.md", path])
        #expect(files.named("한글") == [path] && files.named("글".decomposedStringWithCanonicalMapping) == [path])
        #expect(files.named("한").count == 2 && files.named("docs/한글.md") == [path] && files.named("하").isEmpty)
    }

    /// "+" begins one there too.
    @Test func aFileIsOfferedOnALineOfItsOwn() async throws {
        let talk = try await chat(["docs/ring.md", "ring.ml"])
        defer { talk.end() }
        talk.feed.write("Look at  these:\n@ring")
        try await talk.press("suggest-ring.ml")
        #expect(talk.feed.draft == "Look at  these:\n@ring.ml ")
    }

    /// The first list does not come, or has not the file the agent makes
    /// after it.
    @Test(arguments: [nil, ["ring.ml"]] as [[String]?]) func theFilesAreAskedForAnewForEachOne(
        first: [String]?
    ) async throws {
        let talk = try await chat(first)
        defer { talk.end() }
        talk.feed.write("@")
        try await talk.until { talk.computer.listings == 1 }
        try await Task.sleep(for: .milliseconds(100))
        talk.feed.write("")
        try await Task.sleep(for: .milliseconds(100))
        talk.computer.files = ["plan.md", "ring.ml"]
        talk.feed.write("@plan")
        try await talk.press("suggest-plan.md")
        #expect(talk.feed.draft == "@plan.md ")
    }

    /// Where none can be offered yet the field says that they are on their way,
    /// and nothing more once they are here, also of a name that none has.
    @Test func thatTheFilesAreOnTheirWayIsSaidUntilTheyAreHere() async throws {
        let talk = try await chat(["ring.ml"])
        defer { talk.end() }
        talk.computer.holdsFiles = true
        talk.feed.write("@")
        try await talk.until { talk.shows("suggest-note") }
        #expect(talk.reads(String(localized: "Reading the files…")))
        talk.computer.tellFiles()
        try await talk.until { talk.shows("suggest-ring.ml") }
        #expect(!talk.shows("suggest-note"))
        talk.feed.write("@box")
        try await talk.until { !talk.shows("suggest-ring.ml") }
        #expect(!talk.shows("suggest-note"))
    }

    /// And that they did not come, until the next time they are asked for.
    @Test func filesThatCannotBeReadAreSaid() async throws {
        let talk = try await chat(nil)
        defer { talk.end() }
        talk.feed.write("@")
        try await talk.until { talk.reads(String(localized: "The files could not be read.")) }
        talk.feed.write("Look")
        try await talk.until { !talk.shows("suggest-note") }
        talk.computer.files = ["ring.ml"]
        talk.feed.write("Look @")
        try await talk.until { talk.shows("suggest-ring.ml") }
        #expect(!talk.shows("suggest-note"))
    }

    /// The Terminal may go on with another agent's conversation.
    @Test func theCommandsOfferedAreThoseOfTheConversationThatIsThere() async throws {
        let talk = try await ScriptedChat(follows: true)
        defer { talk.end() }
        talk.answers["commands"] = #""commands":[{"name":"/bench","about":"Measures it"}]"#
        try await talk.appear()
        talk.feed.write("/")
        try await talk.until { talk.shows("suggest-/bench") }
        talk.answers["commands"] = #""commands":[{"name":"/ring","about":"Draws it"}]"#
        talk.helloAgain()
        try await talk.until { talk.shows("suggest-/ring") }
        #expect(!talk.shows("suggest-/bench") && talk.asked("commands").count == 2)
        #expect(ChatSlash.names("/ring", feed: talk.feed) && !ChatSlash.names("/bench", feed: talk.feed))
    }

    /// And in another folder, which can't be listed here.
    @Test func theFilesOfTheFolderBeforeAreNotOffered() async throws {
        let talk = try await ScriptedChat(follows: true)
        defer { talk.end() }
        talk.computer.files = ["bench.ml"]
        try await talk.appear()
        talk.feed.write("@")
        try await talk.until { talk.shows("suggest-bench.ml") }
        talk.computer.files = nil
        talk.helloAgain()
        try await talk.until { talk.computer.listings == 2 }
        // They leave the plane, which says what became of the others.
        let none = String(localized: "The files could not be read.")
        try await talk.until { !talk.shows("suggest-bench.ml") && talk.reads(none) }
        try await Task.sleep(for: .milliseconds(100))
        #expect(!talk.shows("suggest-bench.ml"))
    }

    @Test func aCommandIsOfferedHoweverItIsWritten() {
        let list = [("/ring", "Ölç"), ("/plan", "Önce işi böl"), ("/işle", "")].map {
            ChatSlash(name: $0.0, about: $0.1, hint: "", run: .words)
        }
        // What it does is looked through from three letters on: two stand in almost every line.
        #expect(ChatSlash.filter(list, "İŞ").map(\.name) == ["/işle"])
        #expect(ChatSlash.filter(list, "işi").map(\.name) == ["/plan"])
        #expect(ChatSlash.filter(list, "once").map(\.name) == ["/plan"] && ChatSlash.filter(list, "").count == 3)
    }

    /// The nearest name first, then what a command does; and of two as near the one that stands first.
    @Test func theNearestCommandStandsFirst() {
        func found(_ typed: String, about: Bool = true) -> [String] {
            let list = [
                ("/compact", "Makes room"), ("/preview", "Shows a page"), ("/orbit:review", "Looks at a branch"),
                ("/review-pull", "Looks at a pull request"), ("/review", "Looks at the changes"),
                ("/tidy", "Puts a review in order"),
            ].map { ChatSlash(name: $0.0, about: $0.1, hint: "", run: .words) }
            return ChatSlash.filter(list, typed, about: about).map(\.name)
        }
        #expect(found("review") == ["/review", "/review-pull", "/orbit:review", "/preview", "/tidy"])
        #expect(found("rvw") == ["/review", "/preview", "/review-pull", "/orbit:review"])
        #expect(found("rv").isEmpty && found("looks").count == 3 && found("review", about: false).count == 3)
    }

    // MARK: Where one writes

    /// The chat's field with these words, and the caret where "|" stands in them.
    private func writing(_ text: String, in talk: ScriptedChat) async throws -> UITextView {
        let words = text.replacing("|", with: "")
        talk.feed.write(words)
        let field = try #require(talk.field)
        if !field.isFirstResponder { #expect(field.becomeFirstResponder()) }
        try await talk.until { talk.caret != nil && field.text == words }
        let at = text.utf16.firstIndex(of: UInt16(of: "|")) ?? text.endIndex
        field.selectedRange = NSRange(location: text.utf16.distance(from: text.startIndex, to: at), length: 0)
        return field
    }

    /// The words of the field with a "|" where the caret is.
    private func written(_ talk: ScriptedChat) -> String {
        guard let field = talk.field, let words = field.text else { return "" }
        return (words as NSString).replacingCharacters(in: NSRange(location: field.selectedRange.location, length: 0), with: "|")
    }

    @Test func aFileTakesThePlaceOfItsOwnWordWhereverThatStands() async throws {
        let talk = try await chat(["docs/ring.md", "ring.ml", "my notes.md"])
        defer { talk.end() }
        _ = try await writing("Look at @ri| and say why", in: talk)
        try await talk.press("suggest-ring.ml")
        try await talk.until { written(talk) == "Look at @ring.ml |and say why" }
        #expect(talk.feed.draft == "Look at @ring.ml and say why")
        // One with a blank stands there in quotes, and goes on past it as it is typed.
        let field = try await writing("See @my|, please", in: talk)
        try await talk.until { talk.shows("suggest-my notes.md") }
        for letters in [" ", "no"] {
            field.insertText(letters)
            try await Task.sleep(for: .milliseconds(60))
        }
        try await talk.until { talk.feed.draft == "See @my no, please" }
        try await talk.press("suggest-my notes.md")
        try await talk.until { written(talk) == "See @\"my notes.md\"|, please" }
        // What is whole, and what only follows it, is not asked for again.
        try await talk.until { !talk.shows("suggest-ring.ml") && !talk.shows("suggest-my notes.md") }
    }

    /// What it was given by files can be named to the agent anywhere; the chat's own two are done at once.
    @Test func aSkillIsNamedWithinAMessageAndAModelChosenThere() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.options = [
            [
                "id": "model", "name": "Model", "value": "opus", "shown": "Opus",
                "choices": [["id": "opus", "name": "Opus"], ["id": "haiku", "name": "Haiku"]],
            ]
        ]
        talk.answers["commands"] = """
            "commands":[{"name":"/tidy","about":"Puts it in order","from":"project"},\
            {"name":"/bench","about":"Measures it","from":"agent"}]
            """
        talk.begin(with: [])
        try await talk.appear()
        _ = try await writing("Mend it, then /| it", in: talk)
        try await talk.until { talk.shows("suggest-/tidy") }
        #expect(talk.shows("suggest-/model") && !talk.shows("suggest-/bench") && !talk.shows("suggest-/compact"))
        try await talk.press("suggest-/tidy")
        try await talk.until { written(talk) == "Mend it, then /tidy |it" }
        _ = try await writing("Mend it /mod| today", in: talk)
        try await talk.press("suggest-/model")
        try await talk.until { talk.feed.sheet != nil }
        #expect(talk.feed.draft == "Mend it today")
    }

    /// A command that is put before words that stand there is begun with them, and nothing is done yet.
    @Test func aCommandBeforeWordsIsBegunAndNotDone() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.can += ["compact"]
        talk.begin(with: [])
        try await talk.appear()
        _ = try await writing("/com|keep the names", in: talk)
        try await talk.press("suggest-/compact")
        try await talk.until { written(talk) == "/compact |keep the names" }
        #expect(talk.asked("compact").isEmpty)
    }

    @Test func aReturnInAListGoesOnWithIt() async throws {
        let talk = try await chat([])
        defer { talk.end() }
        let field = try await writing("Two things:\n1. the ring|\nThanks", in: talk)
        field.insertText("\n")
        try await talk.until { written(talk) == "Two things:\n1. the ring\n2. |\nThanks" }
        #expect(talk.feed.draft == "Two things:\n1. the ring\n2. \nThanks")
        // On an item without words the list ends.
        field.insertText("\n")
        try await talk.until { written(talk) == "Two things:\n1. the ring\n|\nThanks" }
        // A line as any other.
        field.insertText("and")
        field.insertText("\n")
        try await talk.until { written(talk) == "Two things:\n1. the ring\nand\n|\nThanks" }
    }
}
