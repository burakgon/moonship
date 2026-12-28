import Foundation
import SwiftUI
import Testing
import UIKit

@testable import Moonship
@testable import MoonshipBridge

/// The files that were sent with a message, and those of a computer that a chat brings to this phone.
@MainActor @Suite(.serialized) struct ChatFetchedTests {
    private static let report = Data("%PDF-1.7 orbit".utf8)

    private static func message(_ files: [[String: Any]], _ text: String = "") -> [String: Any] {
        ["id": "u", "kind": "user", "at": 1, "text": text, "state": "sent", "files": files]
    }

    /// A computer that is there and never answers.
    private final class Still: FileSession {
        let account = SSHSession.Account(user: "ada", fingerprint: "SHA256:test")
        let active = true
        func openFilePipe() async throws -> any FilePipe {
            try await Task.sleep(for: .seconds(60))
            throw BridgeFailure.disconnected
        }
    }

    /// As a chat that is in sight has them.
    private static func fetched(_ files: (any FileSession)?) -> ChatFetched {
        let fetched = ChatFetched()
        fetched.line = { files }
        fetched.pages = 1
        return fetched
    }

    private func until(_ what: () -> Bool) async { for _ in 0..<500 where !what() { try? await Task.sleep(for: .milliseconds(4)) } }

    @Test func aSentFileSaysWhatItIs() throws {
        let item = try #require(ChatItem(json: Self.message([
            ["name": "report.pdf", "type": "application/pdf", "bytes": 1_240_000, "path": "/shop/sent/1/report.pdf"],
            ["name": "map.png", "type": "image/png", "bytes": 900, "w": 8, "h": 8, "path": "/shop/sent/1/map.png"],
            ["name": "Makefile", "bytes": 300, "path": "/shop/sent/1/Makefile"], ["name": "old.zip"], ["name": ""],
        ])))
        let files = ChatSentFile.of(item)
        // A picture that is seen in the message is none of them.
        #expect(files.map(\.name) == ["report.pdf", "Makefile", "old.zip"])
        #expect(files.map(\.about) == ["PDF · " + FileWords.size(1_240_000), "300 B", "ZIP"])
        #expect(files.map(\.symbol) == ["doc.richtext", "doc.text", "doc.zipper"])
        #expect(files.map(\.path) == ["/shop/sent/1/report.pdf", "/shop/sent/1/Makefile", nil])
    }

    @Test func aPressBringsItOnceAndTheSystemShowsIt() async throws {
        let there = ScriptedFiles(home: "/home/ada", ["/shop/sent/1/7f-report.pdf": Self.report, "a.txt": Data("A".utf8)])
        let fetched = Self.fetched(there)
        let file = ChatSentFile(name: "report.pdf", bytes: Self.report.count, path: "/shop/sent/1/7f-report.pdf")
        fetched.press(file)
        await until { fetched.looking != nil }
        let here = try #require(fetched.looking)
        // By the name it was sent with, however its computer keeps it.
        #expect(here.lastPathComponent == "report.pdf" && (try? Data(contentsOf: here)) == Self.report)
        #expect(fetched.coming.isEmpty && fetched.lost.isEmpty)
        // At the next press it is there, whatever became of it meanwhile.
        fetched.looking = nil
        there.put("/shop/sent/1/7f-report.pdf", Data())
        fetched.press(file, .share)
        await until { fetched.sharing != nil }
        #expect(fetched.sharing?.source == here && fetched.looking == nil)
    }

    /// What an answer names may have been written anew since: it is brought as it is now.
    @Test func whatALinkLeadsToIsBroughtAtEachPress() async throws {
        let there = ScriptedFiles(home: "/home/ada", ["a.txt": Data("A".utf8)])
        let fetched = Self.fetched(there)
        // One that is named from the home folder is asked for from there, as its server has it.
        try await fetched.open("~/a.txt")
        let first = try #require(fetched.looking)
        #expect((try? Data(contentsOf: first)) == Data("A".utf8))
        there.put("a.txt", Data("B".utf8))
        try await fetched.open("~/a.txt")
        let second = try #require(fetched.looking)
        #expect((try? Data(contentsOf: second)) == Data("B".utf8) && fetched.coming.isEmpty && fetched.pressed == nil)
        // The one before is let go of.
        #expect(!FileManager.default.fileExists(atPath: first.path))
        // Once no page shows the chat, what comes stays behind what is in front by then.
        (fetched.looking, fetched.pages) = (nil, 0)
        try await fetched.open("~/a.txt")
        #expect(fetched.looking == nil)
    }

    /// The same link pressed once more while its file comes: the later press counts, and the first says nothing.
    @Test func aLinkPressedAgainWhileItsFileComesOpensIt() async throws {
        let fetched = Self.fetched(Still())
        let first = Task { try await fetched.open("/shop/a.txt") }
        await until { !fetched.coming.isEmpty }
        #expect(fetched.pressed != nil)
        let there = ScriptedFiles(home: "/home/ada", ["/shop/a.txt": Data("A".utf8)])
        fetched.line = { there }
        first.cancel()
        try await fetched.open("/shop/a.txt")
        #expect(fetched.looking?.lastPathComponent == "a.txt")
        try await first.value
        #expect(fetched.coming.isEmpty && fetched.pressed == nil)
    }

    /// A second press stops what is on its way, and so does the end of its chat.
    @Test func oneOnItsWayIsStopped() async throws {
        let fetched = Self.fetched(Still())
        let film = ChatSentFile(name: "film.mov", bytes: 14, path: "/shop/film.mov")
        fetched.press(film)
        await until { !fetched.coming.isEmpty }
        #expect(fetched.coming["/shop/film.mov"]?.total == 14)
        fetched.press(film)
        await until { fetched.coming.isEmpty }
        #expect(fetched.coming.isEmpty && fetched.lost.isEmpty && fetched.looking == nil)
        fetched.press(film)
        await until { !fetched.coming.isEmpty }
        #expect(!fetched.coming.isEmpty)
        fetched.end()
        await until { fetched.coming.isEmpty }
        #expect(fetched.coming.isEmpty && fetched.lost.isEmpty)
    }

    @Test func whyOneDoesNotComeStandsOnItsCard() async throws {
        let there = ScriptedFiles(home: "/home/ada")
        let fetched = Self.fetched(there)
        let gone = ChatSentFile(name: "report.pdf", bytes: 14, path: "/shop/report.pdf")
        fetched.press(gone)
        await until { !fetched.lost.isEmpty }
        #expect(fetched.lost == ["/shop/report.pdf": String(localized: "This file is no longer there.")] && fetched.looking == nil)
        // It is asked for again at the next press.
        there.put("/shop/report.pdf", Self.report)
        fetched.press(gone)
        await until { fetched.looking != nil }
        #expect(fetched.lost.isEmpty && fetched.looking != nil)
        // One that is too large is not asked for.
        let large = ChatSentFile(name: "film.mov", bytes: ChatFetched.most + 1, path: "/shop/film.mov")
        fetched.press(large)
        await until { !fetched.lost.isEmpty }
        #expect(fetched.lost["/shop/film.mov"] == String(localized: "This file is too large to open here."))
        // Nor is one of which only its computer knows how large it is.
        let whole = there.reads.withLock { $0 }
        there.put("/shop/backup.zip", Data(count: ChatFetched.most + 1))
        await #expect(throws: ChatFailure.refused(String(localized: "This file is too large to open here."))) {
            try await fetched.open("/shop/backup.zip")
        }
        #expect(there.reads.withLock { $0 } == whole)
        // That its computer is away is said for as long as it is.
        let alone = Self.fetched(nil)
        alone.press(gone)
        await until { !alone.lost.isEmpty }
        #expect(alone.lost == ["/shop/report.pdf": String(localized: "The computer is not connected.")])
        alone.back()
        #expect(alone.lost.isEmpty)
        // A link says it itself, where it was pressed.
        await #expect(throws: ChatFailure.refused(String(localized: "There is no file at this path."))) { try await fetched.open("/shop/none.pdf") }
        let away = Self.fetched(nil)
        await #expect(throws: ChatFailure.refused(String(localized: "The computer is not connected."))) { try await away.open("/shop/report.pdf") }
        #expect(away.pressed == nil && away.lost.isEmpty)
    }

    /// The system knows nothing of most code, and takes TypeScript for a film.
    @Test func wordsOfAKindTheSystemDoesNotKnowAreShownAsWords() throws {
        func seen(_ name: String, _ bytes: Data) throws -> String {
            let file = try PassingFile.write(bytes, named: name)
            defer { PassingFile.remove(file) }
            let seen = ChatFetched.seen(file)
            #expect((try? Data(contentsOf: seen)) == bytes)
            return seen.lastPathComponent
        }
        let words = Data("fn main() {}".utf8)
        #expect(try seen("main.zig", words) == "main.zig.txt" && seen("app.ts", words) == "app.ts.txt" && seen("notes.txt", words) == "notes.txt")
        #expect(try seen("report.pdf", Self.report) == "report.pdf" && seen("data.qqq", Data([1, 0, 2])) == "data.qqq")
    }

    @Test func whereALinkLeadsIsKnownFromTheFolderOfTheConversation() throws {
        func whole(_ target: String) -> String? { ChatLink(target)?.whole(from: "/shop/web") }
        #expect(whole("out/report.pdf") == "/shop/web/out/report.pdf" && whole("../server/a.py") == "/shop/server/a.py")
        #expect(whole("/private/tmp/report.pdf") == "/private/tmp/report.pdf" && whole("~/Desktop/a.png") == "~/Desktop/a.png")
    }

    /// The conversation of a Terminal may end in sight and another begin in the same page: that one's files come then.
    @Test func thePageOfAChatThatEndedBringsThoseOfTheNext() async throws {
        let chat = try await ScriptedChat()
        defer { chat.end() }
        chat.host.testFiles = ScriptedFiles(home: "/home/ada")
        let scene = try #require(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        let (first, second) = (ChatFetched(), ChatFetched())
        let page = UIHostingController(rootView: Color.clear.modifier(ChatFetchedShown(files: first, host: chat.host)))
        let window = UIWindow(windowScene: scene)
        window.rootViewController = page
        window.isHidden = false
        defer { window.isHidden = true }
        await until { first.pages == 1 }
        #expect(first.pages == 1 && first.line() != nil)
        page.rootView = Color.clear.modifier(ChatFetchedShown(files: second, host: chat.host))
        await until { second.pages == 1 }
        #expect(first.pages == 0 && second.pages == 1 && second.line() != nil)
    }

    @Test func itsCardOpensIt() async throws {
        let chat = try await ScriptedChat()
        defer { chat.end() }
        chat.host.testFiles = ScriptedFiles(home: "/home/ada", ["/shop/sent/report.pdf": Self.report])
        chat.begin(with: [Self.message([["name": "report.pdf", "type": "application/pdf", "bytes": Self.report.count, "path": "/shop/sent/report.pdf"]])])
        try await chat.appear()
        try await chat.until { chat.shows("chat-file") }
        #expect(chat.label("chat-file")?.contains("report.pdf") == true && chat.label("chat-file")?.contains("PDF · 14 B") == true)
        try await chat.press("chat-file")
        try await chat.until { chat.feed.fetched.looking != nil }
        chat.feed.fetched.looking = nil
    }
}
