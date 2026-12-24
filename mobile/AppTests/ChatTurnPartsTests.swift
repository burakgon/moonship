import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// What a turn did in the Git repositories of its project, and what becomes
/// of the files of each as a message is gone back to before.
@MainActor @Suite(.serialized) struct ChatTurnPartsTests {
    /// The words of the button under an answer, in either language.
    private func button(_ turn: ChatItem, named: Bool = true) -> String {
        RepositoryWords.files(turn.changed, named: named)
    }

    @Test func theFilesOfAllAreCountedTogether() throws {
        let turn = try Told.turn("turn")
        #expect(turn.parts.map(\.name) == ["web", "server", "docs"])
        #expect(turn.changed == ChatTurnChange(files: 6, added: 51, removed: 9, within: ["web", "server"]))
        // One with no file changed is not named.
        #expect(["6 files in web and server", "web ve server: 6 dosya"].contains(button(turn)))
        #expect(["6 files in 2 repositories", "2 depoda 6 dosya"].contains(button(turn, named: false)))
        // While it runs nothing is counted yet.
        #expect(try Told.turn("running").changed == ChatTurnChange())
        let one = try Told.turn("unkept")
        #expect(one.changed == ChatTurnChange(files: 1, added: 2, removed: 0, within: ["web"]))
        #expect(["1 file in web", "web: 1 dosya"].contains(button(one)))
        // The only repository in a folder without Git says which it is, and
        // is not named.
        let alone = try #require(
            ChatItem(json: [
                "id": "t", "kind": "turn", "files": 4, "add": 2, "del": 1,
                "checkpoint": ["id": "3", "name": "web", "folder": "/w/web"],
            ]))
        #expect(alone.parts.map(\.name) == ["web"])
        #expect(alone.changed == ChatTurnChange(files: 4, added: 2, removed: 1, within: []))
        #expect(["4 files", "4 dosya"].contains(button(alone)))
    }

    /// Three have no room for their names: how many there are stands there.
    @Test func threeAreCounted() throws {
        let whole = try #require(
            ChatItem(json: [
                "id": "t", "kind": "turn", "files": 2, "add": 1, "del": 0,
                "checkpoint": [
                    "id": "1", "name": "web", "folder": "/w/web",
                    "others": [
                        ["id": "2", "name": "server", "folder": "/w/server", "files": 4, "add": 2, "del": 1],
                        ["id": "3", "name": "docs", "folder": "/w/docs", "files": 3, "add": 0, "del": 4],
                    ],
                ],
            ]))
        #expect(["9 files in 3 repositories", "3 depoda 9 dosya"].contains(button(whole)))
        // The second alone changed: it is named, and the sum is its own.
        let second = try #require(
            ChatItem(json: [
                "id": "t", "kind": "turn", "files": 0,
                "checkpoint": ["name": "web", "others": [["name": "server", "files": 4, "add": 2, "del": 1]]],
            ]))
        #expect(["4 files in server", "server: 4 dosya"].contains(button(second)))
        // Two that would read the same where their names are cut do not under
        // an answer either.
        let others = [["name": "customer-payments-service", "files": 4] as [String: Any]]
        let place: [String: Any] = ["name": "customer-notifications-service", "others": others]
        let long = try #require(ChatItem(json: ["id": "t", "kind": "turn", "files": 1, "checkpoint": place]))
        let (one, two) = ("customer-not…rvice", "customer-pay…rvice")
        #expect(["5 files in \(one) and \(two)", "\(one) ve \(two): 5 dosya"].contains(button(long)))
        // A project of one says its files as it did.
        let plain = try #require(ChatItem(json: ["id": "t", "kind": "turn", "files": 4, "add": 2, "del": 1]))
        #expect(["4 files", "4 dosya"].contains(button(plain)) && plain.changed.within.isEmpty)
    }

    /// A chat with a program of its own, whose project has three
    /// repositories: two messages, each with its turn.
    private func chat(in folder: String = "/home/dev/web") async throws -> ScriptedChat {
        try await self.chat(
            in: folder,
            with: [
                ["id": "i1", "kind": "user", "text": "Add a health check", "state": "sent"],
                try Told.said("turn"),
                ["id": "i3", "kind": "user", "text": "And one for the pages", "state": "sent"],
                try Told.said("unkept"),
                try Told.said("unkeptNote"),
            ])
    }

    private func chat(in folder: String, with items: [[String: Any]]) async throws -> ScriptedChat {
        let talk = try await ScriptedChat()
        talk.folder = folder
        talk.begin(with: items)
        try await talk.appear()
        try await talk.until { talk.feed.items.count == items.count }
        return talk
    }

    /// One message whose turn kept the files as `checkpoint` tells.
    private func chat(keeping checkpoint: [String: Any]) async throws -> ScriptedChat {
        try await self.chat(
            in: "/home/dev/web",
            with: [
                ["id": "m", "kind": "user", "text": "Add a health check", "state": "sent"],
                ["id": "t", "kind": "turn", "end": "done", "checkpoint": checkpoint],
            ])
    }

    @Test func goingBackNamesWhereTheFilesGoAndWhyTheyStay() async throws {
        let talk = try await chat()
        defer { talk.end() }
        let (first, second) = (try #require(talk.feed.items.first), talk.feed.items[2])
        // Back to the first message: every one of them was kept then.
        #expect(talk.feed.filesBack(to: first).map(\.name) == ["web", "server", "docs"])
        #expect(talk.feed.filesBack(to: first).allSatisfy { $0.stays == nil })
        #expect(talk.feed.filesStay(first, others: []) == nil)
        let all = try #require(talk.feed.saysWhereFilesGoBack(first))
        #expect(
            [
                "The files can go back too, in web, server and docs.",
                "web, server ve docs depolarındaki dosyalar da geri alınabilir.",
            ].contains(all))
        // Back to the second: server could not be kept as its turn began.
        let some = try #require(talk.feed.saysWhereFilesGoBack(second))
        #expect(talk.feed.filesBack(to: second).filter { $0.stays != nil }.map(\.name) == ["server"])
        #expect(
            [
                "The files can go back too, in web and docs. "
                    + "Those in server stay as they are: Git could not keep the files.",
                "web ve docs depolarındaki dosyalar da geri alınabilir. "
                    + "server deposundakiler olduğu gibi kalıyor: Git dosyaları tutamadı.",
            ].contains(some))
    }

    /// In the repository the chat works in a person's own changes go back
    /// too; in those beside it, where others work as well, only what the
    /// conversation changed.
    @Test func itIsSaidInWhichAPersonsOwnChangesGoBack() async throws {
        func said(_ english: String, _ turkish: String) -> [String?] {
            [
                "Take the Files Back Too \(english). Files Git ignores stay as they are.",
                "Dosyaları da Geri Al, \(turkish). Git’in yok saydığı dosyalar olduğu gibi kalır.",
            ]
        }
        func all(_ turkish: String) -> String { "web deposunda o zamandan beri değişenleri sizinkiler dahil" + turkish }
        let talk = try await chat()
        defer { talk.end() }
        let (first, second) = (try #require(talk.feed.items.first), talk.feed.items[2])
        #expect(
            said(
                "also undoes what changed in web since then, yours included, "
                    + "and in server and docs what this conversation changed",
                all(", server ve docs depolarında ise bu konuşmanın değiştirdiklerini geri alır")
            ).contains(talk.feed.saysWhatGoesBack(first)))
        // The files of server stay: the sentence before says so.
        #expect(
            said(
                "also undoes what changed in web since then, yours included, "
                    + "and in docs what this conversation changed",
                all(", docs deposunda ise bu konuşmanın değiştirdiklerini geri alır")
            ).contains(talk.feed.saysWhatGoesBack(second)))
        // It works above them all, in none of them.
        let above = try await chat(in: "/home/dev")
        defer { above.end() }
        #expect(
            said(
                "undoes what this conversation changed in web, server and docs",
                "bu konuşmanın web, server ve docs depolarında değiştirdiklerini geri alır"
            ).contains(above.feed.saysWhatGoesBack(try #require(above.feed.items.first))))
        func place(_ name: String, _ how: [String: Any]) -> [String: Any] {
            how.merging(["name": name, "folder": "/home/dev/" + name]) { $1 }
        }
        let shared = "another agent worked in it at the same time."
        let alone = try await chat(
            keeping: place("web", ["before": "a1", "others": [place("server", ["why": shared])]]))
        defer { alone.end() }
        let one = try #require(alone.feed.items.first)
        #expect(
            said("also undoes what changed in web since then, yours included", all(" geri alır"))
                .contains(alone.feed.saysWhatGoesBack(one)))
        #expect(
            [
                "The files can go back too, in web. Those in server stay as they are: " + shared,
                "web deposundaki dosyalar da geri alınabilir. "
                    + "server deposundakiler olduğu gibi kalıyor: aynı anda orada başka bir ajan çalıştı.",
            ].contains(alone.feed.saysWhereFilesGoBack(one)))
        let beside = try await chat(
            keeping: place("web", ["why": shared, "others": [place("server", ["before": "b2"])]]))
        defer { beside.end() }
        #expect(
            said(
                "undoes what this conversation changed in server",
                "bu konuşmanın server deposunda değiştirdiklerini geri alır"
            ).contains(beside.feed.saysWhatGoesBack(try #require(beside.feed.items.first))))
        // Where they go back in none, the first one's name stands before why.
        let none = try await chat(keeping: place("web", ["why": shared]))
        defer { none.end() }
        #expect(
            [
                "The files cannot be taken back in web: " + shared,
                "web deposundaki dosyalar geri alınamaz: aynı anda orada başka bir ajan çalıştı.",
            ].contains(none.feed.filesStay(try #require(none.feed.items.first), others: [])))
        // With one repository every word stays as it was.
        let plain = try await chat(keeping: ["before": "a1"])
        defer { plain.end() }
        #expect(plain.feed.saysWhatGoesBack(try #require(plain.feed.items.first)) == nil)
    }

    /// The files go back in every repository or in none; the conversation
    /// alone asks for no files.
    @Test func theFilesGoBackInAllOrInNone() async throws {
        let talk = try await chat()
        defer { talk.end() }
        let first = try #require(talk.feed.items.first)
        talk.feed.rewind(first, files: true)
        try await talk.until { !talk.asked("rewind").isEmpty }
        let asked = try #require(talk.asked("rewind").first)
        #expect(asked["all"] as? Bool == true && asked["files"] as? Bool == true && asked["id"] as? String == "i1")
        talk.feed.rewind(talk.feed.items[2], files: false)
        try await talk.until { talk.asked("rewind").count == 2 }
        #expect(talk.asked("rewind")[1]["all"] == nil && talk.asked("rewind")[1]["files"] == nil)
        // Where one of them cannot, the computer says so, and nothing went.
        talk.refuses["rewind"] = try Told.words("neither")
        talk.feed.rewind(first, files: true)
        try await talk.until { talk.feed.problemWithSend != nil }
        #expect(
            [
                try Told.words("neither"),
                "server geri alınamadı: O kontrol noktası artık tutulmuyor. Hiçbir şey değişmedi.",
            ].contains(ChatWords.sentences(talk.feed.problemWithSend ?? "")))
    }

    /// Another chat at work in one that goes back holds the files up, and
    /// that one is named; at work where they stay, or in a folder of its
    /// own, it does not.
    @Test func anotherChatInOneOfThemHoldsTheFilesUp() async throws {
        let talk = try await chat()
        defer { talk.end() }
        let (first, second) = (try #require(talk.feed.items.first), talk.feed.items[2])
        let other = try await ScriptedChat()
        defer { other.end() }
        func works(in folder: String) async throws {
            other.folder = folder
            other.working = true
            other.begin(with: [
                ["id": "i1", "kind": "user", "text": "Tidy up", "state": "sent"], ["id": "i2", "kind": "turn"],
            ])
            other.helloAgain()
            try await other.appear()
            try await other.until { other.feed.busy && other.feed.hello?.folder == folder }
        }
        try await works(in: "/home/dev/server")
        let held = try #require(talk.feed.filesStay(first, others: [talk.feed, other.feed]))
        #expect(
            [
                "Another chat works in server now: the files can be taken back once it stops.",
                "Şu an server deposunda başka bir sohbet çalışıyor: o durunca dosyalar geri alınabilir.",
            ].contains(held))
        #expect(talk.feed.filesStay(second, others: [talk.feed, other.feed]) == nil)
        try await works(in: "/home/dev/serverless")
        #expect(talk.feed.filesStay(first, others: [talk.feed, other.feed]) == nil)
    }
}
