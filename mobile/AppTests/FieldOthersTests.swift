import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// What an "@" names beside files. The cases of the first half are the window's (`app/talk/others.rs`): the same
/// things are found for the same letters wherever one writes.
@Suite struct FieldOthersTests {
    static func talk(_ name: String, used: UInt64, isOpen: Bool = false) -> FieldOthers.Talk {
        FieldOthers.Talk(
            FieldTalk(name: name, agent: "claude", session: "5e55-\(used)"), project: "orbit", used: used * 1000,
            isOpen: isOpen)
    }

    static let all = FieldOthers(
        talks: [
            talk("Mend the parser", used: 9_000, isOpen: true), talk("Parser of the notes", used: 5_000),
            talk("Tidy the feed", used: 100),
        ],
        projects: [.init("hava-durumu", "/w/hava-durumu"), .init("parts", "/w/my parts")],
        agents: [.init("Claude Code · Work", id: "claude@work", program: "claude")])

    static let files = ["src/parser.rs", "src/partial.md", "docs/pears.txt", "README.md"]
    static let mend = "“Mend the parser” (moonship chat read claude:5e55-9000)"
    static let now = Date(timeIntervalSince1970: 12_600)

    static func rows(_ files: [String], _ typed: String, _ all: FieldOthers = Self.all) async
        -> [FieldSuggestions.Row]
    {
        all.rows(await ChatFiles.of(files).near(typed), for: typed, now: now)
    }

    /// What each row puts into the words.
    static func puts(_ files: [String], _ typed: String, _ all: FieldOthers = Self.all) async -> [String] {
        await rows(files, typed, all).map { $0.puts ?? FieldNames.at($0.name) }
    }

    @Test func filesStandFirstThenConversationsAndProjectsAndAgentsWhereNothingElseBeginsSo() async {
        let notes = "“Parser of the notes” (moonship chat read claude:5e55-5000)"
        // Letters in order alone come last.
        #expect(await Self.puts(Self.files, "pars") == ["@src/parser.rs", notes, Self.mend, "@docs/pears.txt"])
        #expect(await Self.puts(Self.files, "part") == ["@src/partial.md", "@\"/w/my parts\"", "@docs/pears.txt"])
        #expect(await Self.puts(Self.files, "HAVA") == ["@/w/hava-durumu"])
        // Every sentence has these letters.
        #expect(await Self.puts(Self.files, "tdy") == [])
        #expect(
            await Self.puts(["src/tidy_up.rs", "src/there_is_dynamite.rs"], "tidy") == [
                "@src/tidy_up.rs", "“Tidy the feed” (moonship chat read claude:5e55-100)", "@src/there_is_dynamite.rs",
            ])
        #expect(await Self.puts(Self.files, "claude") == ["“Claude Code · Work” (moonship ask claude@work)"])
        #expect(await Self.puts(["claude.md"], "claude") == ["@claude.md"])
        #expect(await Self.puts(Self.files, "work") == [])
    }

    /// With nothing typed the files used lately leave room for the conversations used last; what each is and when
    /// it was used is said.
    @Test func withNothingTypedTheConversationsUsedLastAreInSight() async {
        let many = (0..<40).map { "src/part\($0).rs" }
        let rows = await Self.rows(many, "")
        #expect(rows.count == 10 && rows[6].isFile && !rows[7].isFile)
        #expect(
            rows[7...8].map { [$0.name, $0.about, $0.end] } == [
                ["Mend the parser", "orbit", String(localized: "conversation.open", defaultValue: "Open")],
                ["Parser of the notes", "orbit", ConversationAge.words(used: 5_000_000, now: Self.now)],
            ])
        #expect(rows[7].sign == .agent("claude"))
        // The same place is kept for them while they are still told.
        #expect(await Self.rows(many, "", FieldOthers(isComing: true)).count == 7)
        #expect(await Self.rows(many, "", FieldOthers()).count == ChatFiles.most)
        #expect(Self.all.rows([], for: "", now: Self.now).count == 3)
        // A project says what it is, and where.
        #expect(
            await Self.rows([], "hava").map { [$0.name, $0.about, $0.end] } == [
                ["hava-durumu", "/w/hava-durumu", String(localized: "Project")]
            ])
    }

    /// Past a blank only what has all that was typed is offered, and it goes on as long as something has the words
    /// that are finished.
    @Test func pastABlankOnlyWhatHasAllOfItIsOffered() async {
        let files = ["src/parser.rs", "docs/My File.md", "src/mend_the_wind.rs"]
        #expect(await Self.puts(files, "mend the") == [Self.mend])
        #expect(await Self.puts(files, "my f") == ["@\"docs/My File.md\""])
        #expect(await Self.puts(files, "parser is") == [])
        let known = await ChatFiles.of(files)
        func goesOn(_ words: String) -> Bool { known.any(with: words) || Self.all.any(with: words) }
        #expect(["mend ", "mend the ", "my ", "claude code "].allSatisfy(goesOn))
        #expect(!["src ", "mend a ", "parser is "].contains(where: goesOn))
        #expect(FieldOthers(isComing: true).any(with: "mend a "))
    }

    /// Letters with a mark on them are found with it and without it, as everywhere in the list.
    @Test func aNameIsFoundHoweverItsLettersAreWritten() async {
        let all = FieldOthers(talks: [Self.talk("Şehirleri sırala", used: 5), Self.talk("INDEX the files", used: 4)])
        #expect(await Self.rows([], "sehir", all).map(\.name) == ["Şehirleri sırala"])
        #expect(await Self.rows([], "index", all).map(\.name) == ["INDEX the files"])
    }

    // MARK: On a computer

    /// A computer with two projects and three conversations told, of which one is open in a Terminal that is not
    /// the one that is written in.
    @MainActor static func talking() async throws -> ScriptedChat {
        let talk = try await ScriptedChat()
        talk.computer.answers["list"] = { _ in
            #"""
            {"version":1,"workspaces":[{"id":"\#(ScriptedComputer.id)","root":"/w/orbit","project":"orbit",
            "name":"draw-less","folder":"/w/orbit","branch":"main","terminals":[1,5],"git":true},
            {"id":"\#(UUID().uuidString.lowercased())","root":"/w/hava-durumu","project":"hava-durumu","name":"main",
            "folder":"/w/hava-durumu","branch":"main","terminals":[],"git":true}],"agents":["claude","codex"],
            "chatAgents":["claude","codex"],"profiles":[],"conversations":true}
            """#
        }
        let told = [
            #"{"agent":"claude","id":"aa1","title":"Mend the parser","folder":"/w/orbit","used":9000,"chat":true}"#,
            #"{"agent":"codex","id":"bb2","title":"Rain by the hour","folder":"/w/hava-durumu","used":12000,"chat":true}"#,
            #"{"agent":"claude","id":"cc3","title":"No chat of it","folder":"/w/orbit","used":13000,"chat":false}"#,
            #"{"agent":"claude","id":"\#(talk.chat)","title":"This one","folder":"/w/orbit","used":14000,"chat":true}"#,
        ]
        talk.computer.answers["conversations"] = { _ in
            #"{"version":1,"conversations":[\#(told.joined(separator: ","))]}"#
        }
        talk.host.projects.refresh(on: talk.host)
        try await talk.until { talk.host.resumes }
        talk.host.conversations.freshen(on: talk.host)
        try await talk.until { talk.host.conversations.rows != nil }
        return talk
    }

    @MainActor @Test func allButTheOneThatIsWrittenInAreOffered() async throws {
        let talk = try await Self.talking()
        defer { talk.end() }
        let others = FieldOthers(on: talk.host, but: 5, root: "/w/orbit")
        #expect(others.talks.map(\.talk.name) == ["Rain by the hour", "Mend the parser"])
        #expect(others.talks.map(\.project) == ["hava-durumu", "orbit"])
        #expect(others.talks.allSatisfy { !$0.isOpen } && !others.isComing)
        // The files of its own project stand there already.
        #expect(others.projects.map(\.folder) == ["/w/hava-durumu"])
        #expect(FieldOthers(on: talk.host, but: nil, root: nil).projects.count == 2)
        // Where nothing is told yet they are on their way.
        talk.host.conversations.disconnect()
        #expect(FieldOthers(on: talk.host, but: 5, root: nil).talks.isEmpty)
        talk.host.conversations.read(on: talk.host)
        #expect(FieldOthers(on: talk.host, but: 5, root: nil).isComing)
    }
}
