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

    @Test func aCommandIsOfferedHoweverItIsWritten() {
        let list = [("/ring", "Isıt"), ("/plan", "Önce işi böl"), ("/işle", "")].map {
            ChatSlash(name: $0.0, about: $0.1, hint: "", run: .words)
        }
        // Those that begin so come first.
        #expect(ChatSlash.filter(list, "İŞ").map(\.name) == ["/işle", "/ring", "/plan"])
        #expect(ChatSlash.filter(list, "once").map(\.name) == ["/plan"] && ChatSlash.filter(list, "").count == 3)
    }
}
