import Testing

@testable import Moonship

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
        }
    }

    @Test func filesWhoseNamesBeginSoComeFirst() async {
        let files = await ChatFiles.of(["a/string.c", "docs/Ring.md", "ring.ml", "ring/notes.md", "spring.txt"])
        #expect(files.named("ring") == ["ring.ml", "docs/Ring.md", "a/string.c", "spring.txt", "ring/notes.md"])
        #expect(files.named("ring/") == ["ring/notes.md"] && files.named("ring", most: 1) == ["ring.ml"])
        #expect(files.named("", most: 2) == ["ring.ml", "a/string.c"] && files.named("box").isEmpty)
    }

    /// Of two as near to what was typed the agent's own is first, however
    /// long its path; a nearer one of another repository stands before it.
    @Test func theAgentsOwnFilesComeBeforeThoseOfOtherRepositories() async {
        let files = await ChatFiles.of([
            "../api/ring.ml", "../api/a.c", "src/deep/below/ring.ml", "src/spring.txt", "src/spring.txt",
        ])
        #expect(files.named("ring") == ["src/deep/below/ring.ml", "../api/ring.ml", "src/spring.txt"])
        #expect(files.named("", most: 3) == ["src/spring.txt", "src/deep/below/ring.ml", "../api/a.c"])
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
        #expect(talk.reads(String(localized: "Reading the workspace’s files…")))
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
        try await talk.until { talk.reads(String(localized: "The workspace’s files could not be read.")) }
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
        let none = String(localized: "The workspace’s files could not be read.")
        try await talk.until { !talk.shows("suggest-bench.ml") && talk.reads(none) }
        try await Task.sleep(for: .milliseconds(100))
        #expect(!talk.shows("suggest-bench.ml"))
    }

    @Test func aCommandIsOfferedHoweverItIsWritten() {
        let list = [("/ring", "Isıt"), ("/plan", "Önce işi böl"), ("/işle", "")].map {
            ChatSlash(name: $0.0, about: $0.1, hint: "", run: .words)
        }
        // Those that begin so come first.
        #expect(ChatSlash.filter(list, "İŞ").map(\.name) == ["/işle", "/ring", "/plan"])
        #expect(ChatSlash.filter(list, "once").map(\.name) == ["/plan"] && ChatSlash.filter(list, "").count == 3)
    }
}
