import Foundation
import Testing
import UIKit

@testable import Moonship
@testable import MoonshipBridge

/// What this device keeps of a chat stands there before its computer answers.
@MainActor @Suite(.serialized) struct KeptChatsTests {
    init() { ChatKeeping.soon = .milliseconds(30) }

    private static let said: [[String: Any]] = [
        ["id": "u", "kind": "user", "text": "Which colour is it?"], ["id": "t", "kind": "turn", "began": 1000, "ms": 9000, "end": "done"],
        ["id": "a", "kind": "text", "turn": "t", "text": "It is blue."],
    ]

    /// Until the copy of it says these words.
    private func kept(_ talk: ScriptedChat, _ words: String, _ place: SourceLocation = #_sourceLocation) async throws {
        for _ in 0..<500 {
            let kept = await KeptChats.shared.read(talk.chat, on: talk.host.id)
            if kept?.items.contains(where: { $0.text.contains(words) }) == true { return }
            try await Task.sleep(for: .milliseconds(10))
        }
        Issue.record("Nothing is kept of it", sourceLocation: place)
    }

    private func store() throws -> (chats: KeptChats, folder: URL) {
        let folder = URL.temporaryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
        return (KeptChats(folder: folder, keyName: "chats-key.test"), folder)
    }

    private func copy(_ words: String, at: Date = .now) throws -> ChatKept {
        let chat = ChatSession(terminal: 5, app: "test", by: "Test")
        for line: [String: Any] in [
            ["hello": 1, "chat": "c", "epoch": "e"], ["n": 1, "set": [["id": "a", "kind": "text", "at": 1, "text": words]]],
            ["n": 1, "ready": true],
        ] { chat.apply(ChatValue(line).object ?? [:]) }
        return try #require(chat.kept(at: at))
    }

    // MARK: On the disk

    @Test func itIsSealedOneThatIsTornGoesAndAllGoesWithItsComputer() async throws {
        let (chats, folder) = try store(), home = UUID(), other = UUID()
        defer { try? FileManager.default.removeItem(at: folder) }
        #expect(!chats.holds("talk", on: home))
        #expect(await chats.read("talk", on: home) == nil)
        for host in [home, other] { #expect(await chats.keep(try copy("The key is under the mat."), of: "talk", on: host)) }
        let kept = await chats.read("talk", on: home)
        #expect(chats.holds("talk", on: home) && kept?.items.first?.text == "The key is under the mat.")
        // Neither its words nor its name are on the disk to be read.
        let files = FileManager.default.enumerator(at: folder, includingPropertiesForKeys: nil)?.allObjects as? [URL] ?? []
        let said = try #require(files.first { $0.lastPathComponent == "said" && $0.path.contains(home.uuidString) })
        #expect(try Data(contentsOf: said).range(of: Data("mat".utf8)) == nil && !files.contains { $0.path.contains("talk") })
        // Another conversation's file in its place is not taken for it.
        let elsewhere = folder.appending(path: home.uuidString).appending(path: KeptChats.name("other"))
        try FileManager.default.createDirectory(at: elsewhere, withIntermediateDirectories: true)
        try FileManager.default.copyItem(at: said, to: elsewhere.appending(path: "said"))
        #expect(await chats.read("other", on: home) == nil)
        // As the app ended while it was written.
        try Data(contentsOf: said).dropLast(9).write(to: said)
        #expect(await chats.read("talk", on: home) == nil)
        #expect(!chats.holds("talk", on: home))

        await chats.keep(try copy("Again."), of: "talk", on: home)
        try await chats.forget(home)
        #expect(!chats.holds("talk", on: home) && chats.holds("talk", on: other))
        // Nor does what is written late bring anything back.
        #expect(await chats.keep(try copy("Late."), of: "talk", on: home) == false)
        #expect(!FileManager.default.fileExists(atPath: folder.appending(path: home.uuidString).path))
    }

    @Test func thoseLookedAtLongestAgoGoFirst() async throws {
        let (chats, folder) = try store(), home = UUID()
        defer { try? FileManager.default.removeItem(at: folder) }
        for k in 0..<(KeptChats.chats + 5) {
            await chats.keep(try copy("Said \(k)."), of: "talk\(k)", on: home)
            await chats.stands("talk\(k)", on: home, at: Date(timeIntervalSince1970: 1_798_000_000 + Double(k)))
        }
        await chats.tidy()
        let left = (0..<(KeptChats.chats + 5)).filter { chats.holds("talk\($0)", on: home) }
        #expect(left == Array(5..<(KeptChats.chats + 5)))
        // Nothing changed in it since: so much is known of then, too.
        let kept = await chats.read("talk64", on: home)
        #expect(try #require(kept).at >= Date(timeIntervalSince1970: 1_798_000_064))
    }

    // MARK: In the chat

    @Test func afterARestartItStandsThereWithItsComputerAwayAndNothingToPress() async throws {
        let talk = try await ScriptedChat(follows: true)
        defer { talk.end() }
        talk.begin(with: Self.said)
        try await talk.appear()
        _ = try await talk.ask([
            "id": "q", "of": "command", "title": "Run it?", "choices": [["id": "yes", "name": "Allow", "kind": "allow"]],
        ])
        try await kept(talk, "It is blue.")
        await talk.feed.keeping.settled()
        talk.startAnew()
        let feed = talk.feed
        try await talk.until { !feed.items.isEmpty }
        #expect(feed.items.map(\.id) == ["u", "t", "a", "q"] && feed.agentName == "Claude Code")
        #expect(feed.keeping.isCopy && feed.keeping.asOf != nil && !feed.ready)
        // Whether that is still asked nobody knows now.
        #expect(feed.asked == nil && feed.phase == "quiet")
        try await talk.appear(ready: false)
        try await talk.until { talk.reads("It is blue.") }
        #expect(!talk.shows("ask-yes") && talk.shows("chat-connect"))
        // It is paler after a moment.
        try await talk.until { feed.keeping.isPale }
        #expect(!feed.keeping.isLate)

        try await talk.reach()
        #expect(!feed.keeping.isCopy && !feed.keeping.isPale && feed.keeping.asOf == nil)
        #expect(feed.asked?.id == "q" && feed.items.map(\.id) == ["u", "t", "a", "q"])
    }

    @Test func onlyWhatChangedSinceIsAskedFor() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(with: Self.said)
        try await talk.appear()
        try await kept(talk, "It is blue.")
        #expect(talk.computer.written[5]?.contains("since") == false)
        talk.startAnew()
        try await talk.reach()
        #expect(talk.computer.written[5]?.contains(#""since":{"#) == true)
        #expect(talk.computer.written[5]?.contains(talk.chat) == true)
    }

    private func apply(_ feed: ChatFeed, _ lines: [String: Any]...) {
        for line in lines { feed.session.apply(ChatValue(line).object ?? [:]) }
    }

    private func item(_ id: String, _ at: Int, _ words: String) -> [String: Any] {
        ["id": id, "kind": "text", "at": at, "text": words]
    }

    /// Its program started anew: what stands there stays until all of the new beginning is here.
    @Test func anotherBeginningTakesItsPlaceOnceAllOfItIsHere() {
        let feed = ChatFeed(terminal: 5, home: UUID())
        feed.goOn(with: "talk")
        apply(feed, ["hello": 1, "chat": "p1", "epoch": "p1"], ["n": 1, "set": [item("a", 1, "Blue"), item("b", 2, "Red")]], ["ready": true, "n": 1])
        #expect(feed.items.count == 2 && feed.ready)
        // The stream ended with it, and another is opened.
        feed.session.disconnect()
        apply(feed, ["hello": 1, "chat": "p2", "epoch": "p2"], ["n": 1, "set": [item("a", 1, "Blue")]])
        #expect(feed.items.map(\.id) == ["a", "b"])
        apply(feed, ["n": 1, "set": [item("c", 3, "Green")]], ["ready": true, "n": 1])
        #expect(feed.items.map(\.id) == ["a", "c"] && feed.ready)
        // Another conversation is no beginning of this one.
        feed.goOn(with: "another")
        feed.session.disconnect()
        apply(feed, ["hello": 1, "chat": "p3", "epoch": "p3"], ["n": 1, "set": [item("z", 1, "Else")]])
        #expect(feed.items.map(\.id) == ["z"])
    }

    @Test func whatIsKeptOfOneIsNotShownForAnother() async throws {
        let home = UUID()
        await KeptChats.shared.keep(try copy("The one before."), of: "before", on: home)
        let feed = ChatFeed(terminal: 5, home: home)
        feed.goOn(with: "before")
        await feed.keeping.reading?.value
        #expect(feed.items.map(\.text) == ["The one before."])
        feed.goOn(with: "after")
        #expect(feed.items.isEmpty && !feed.keeping.isCopy && feed.hello == nil)
        try await KeptChats.shared.forget(home)
    }

    @Test func nothingIsWrittenWhileSomebodyScrolls() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        talk.feed.isScrolled = true
        talk.begin(with: Self.said)
        try await Task.sleep(for: .milliseconds(300))
        let early = await KeptChats.shared.read(talk.chat, on: talk.host.id)
        #expect(early?.items.contains { $0.id == "a" } != true)
        talk.feed.isScrolled = false
        try await kept(talk, "It is blue.")
    }

    /// A connection that is lost says since when: the clock of what goes on stands then, too.
    @Test func whatGoesOnIsCountedUpToWhenItWasLost() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        #expect(talk.feed.keeping.asOf == nil)
        talk.lose()
        let lost = try #require(talk.feed.keeping.asOf)
        #expect(abs(lost.timeIntervalSinceNow) < 5)
        #expect(talk.feed.clock(.now.addingTimeInterval(3600)).timeIntervalSince(lost) < 1)
        #expect(!talk.reads("As of"))
        try await talk.reach()
        #expect(talk.feed.keeping.asOf == nil && talk.feed.clock(.now.addingTimeInterval(3600)) > lost.addingTimeInterval(3000))
    }

    @Test func aTimeIsSaidAsFarAsItNeedsTo() throws {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = try #require(TimeZone(identifier: "Europe/Istanbul"))
        let now = try #require(calendar.date(from: DateComponents(year: 2026, month: 12, day: 28, hour: 9, minute: 5)))
        func when(_ hours: Double) -> String { ChatNetLine.when(now.addingTimeInterval(-hours * 3600), now: now, calendar: calendar) }
        #expect(when(1) == "08:05" && when(12).hasSuffix(" 21:05") && !when(24 * 9).contains(":"))
    }

    // MARK: The tabs

    /// The app opens on the chat that was in front, before its computer tells what is open there.
    @Test func itsTabIsThereBeforeItsComputerAnswers() async throws {
        let talk = try await ScriptedChat(follows: true)
        defer { talk.end() }
        talk.begin(with: Self.said)
        try await talk.appear()
        try await kept(talk, "It is blue.")
        talk.host.facts[5] = {
            var facts = Facts(id: 5)
            (facts.name, facts.program, facts.app, facts.folder) = ("Colours", "claude", "Claude Code", "/orbit")
            return facts
        }()
        let tabs = talk.host.keptTabs
        #expect(tabs.map(\.id) == [5] && tabs.first?.own == false)
        let read = try JSONDecoder().decode(KeptList.self, from: JSONEncoder().encode(KeptList([], tabs: tabs)))
        #expect(read.tabs == tabs)

        var profile = talk.host.profile
        profile.selected = 5
        let fleet = Fleet(windows: ProfileWindows())
        defer { fleet.shutdown() }
        let host = fleet.add(profile)
        host.stands(with: tabs)
        let terminal = try #require(host.selectedTerminal)
        #expect(terminal.id == 5 && terminal.followed && terminal.showsChatView && terminal.menuName == "Colours")
        let feed = terminal.chatFeed()
        await feed.keeping.reading?.value
        #expect(feed.items.map(\.id) == ["u", "t", "a"])
        // It answers: the same tab goes on, and one that was closed meanwhile goes.
        host.accept(talk.host.layout)
        #expect(host.selectedTerminal === terminal)
        var other = Sidebar()
        other.rows = [.terminal(1)]
        host.accept(other)
        #expect(host.terminals[5] == nil && host.selected == 1)
    }

    // MARK: A long one

    private func list(_ view: UIView) -> ChatListView? {
        view as? ChatListView ?? view.subviews.lazy.compactMap { list($0) }.first
    }
    private var list: ChatListView? {
        UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows).lazy
            .compactMap { list($0) }.first
    }

    @Test func whatIsInSightIsThereFirstAndNothingMovesAsTheRestGoesIn() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.part = ["from": 1, "more": false]
        talk.begin(with: (1...600).map { ["id": "a\($0)", "kind": "text", "text": "Said at \($0)."] })
        try await talk.reach()
        var (first, place): (Int?, CGFloat?)
        async let appears: Void = talk.appear()
        for _ in 0..<4_000 where first == nil {
            if let list, !list.shown.isEmpty {
                first = list.shown.count
                place = talk.frame(saying: "Said at 600.")?.minY
            }
            await Task.yield()
        }
        try await appears
        let list = try #require(list)
        #expect(try #require(first) < 100)
        try await talk.until { list.shown.count == 600 }
        let now = try #require(talk.frame(saying: "Said at 600."))
        if let place { #expect(abs(now.minY - place) < 1) }
        #expect(list.shown.first == "a1" && talk.feed.stand.follows)
    }

    // MARK: Pictures

    @Test func aPictureThatWasSeenIsThereAgain() async throws {
        let home = UUID()
        defer { Task { try? await KeptChats.shared.forget(home) } }
        let bytes = try #require(
            UIGraphicsImageRenderer(size: CGSize(width: 40, height: 30)).image { context in
                UIColor.orange.setFill()
                context.fill(CGRect(x: 0, y: 0, width: 40, height: 30))
            }.pngData())
        let said: [String: Any] = ["name": "ring.png", "bytes": bytes.count, "w": 40, "h": 30]
        let item = try #require(ChatItem(json: ["id": "s", "kind": "step", "at": 1, "pictures": [said]]))
        let one = try #require(ChatPicture.of(item).first)
        var asked = 0
        func shelf() -> ChatShelf {
            let shelf = ChatShelf { _, _ in
                asked += 1
                return (bytes, bytes.count, "image/png")
            }
            shelf.kept = ("talk", home)
            return shelf
        }
        func sees(_ shelf: ChatShelf) async throws {
            shelf.want(one)
            for _ in 0..<500 where shelf.tiles[one.id] == nil { try await Task.sleep(for: .milliseconds(10)) }
            #expect(shelf.tiles[one.id] != nil && shelf.files[one.id] != nil)
        }
        try await sees(shelf())
        #expect(asked == 1)
        for _ in 0..<500 where KeptChats.shared.file(of: one.id, in: "talk", on: home) == nil {
            try await Task.sleep(for: .milliseconds(10))
        }
        try await sees(shelf())
        #expect(asked == 1)
    }
}
