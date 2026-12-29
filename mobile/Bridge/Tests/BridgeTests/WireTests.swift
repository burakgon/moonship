import Foundation
import Testing

@testable import MoonshipBridge

private let hello = Data("MOONBR01".utf8) + Data(0..<28)
private func frame(_ payload: Data) -> Data { Data(little: UInt32(payload.count)) + payload }

@Test func aShellMayGreetBeforeTheBridgeBegins() throws {
    let packet = Packet.make(2, 1, Data("hi".utf8))
    for words in ["", "Welcome aboard, ada\n", "MOO"] {
        let all = Data(words.utf8) + hello + packet
        // Wherever the reads are cut, also in the middle of the first bytes.
        for cut in 0...all.count {
            var framer = Framer()
            let packets = try framer.feed(all.prefix(cut)) + framer.feed(Data(all.dropFirst(cut)))
            #expect(framer.hello != nil && packets.map(\.body) == [Data("hi".utf8)], "\(words) cut at \(cut)")
        }
    }
    var framer = Framer()
    #expect(throws: BridgeFailure.incompatible) {
        for _ in 0...64 { _ = try framer.feed(Data(repeating: 0x2e, count: 1024)) }
    }
}

@Test func aSidebarCanSignalProjectChangesWithoutChangingInboxOrPanes() throws {
    var wire = Writer()
    wire.tag(13, 1, 0, 7, 0, 0, 0, 8)
    wire.u64(17)
    guard case .sidebar(let earlier) = try Reply.decode(wire.data) else {
        Issue.record("Expected Sidebar")
        return
    }
    #expect(earlier.projectsRevision == 0)
    wire.u64(32)
    guard case .sidebar(let updated) = try Reply.decode(wire.data) else {
        Issue.record("Expected Sidebar")
        return
    }
    #expect(earlier != updated && earlier.ordered == updated.ordered)
    #expect(updated.projectsRevision == 32 && updated.inboxRevision == 17)
    #expect(throws: BridgeFailure.self) { try Reply.decode(wire.data.dropLast()) }
}

@Test func aSidebarNamesAfterItsChatsTheTerminalsWhoseConversationCanBeFollowed() throws {
    func sidebar(_ wire: Writer) throws -> Sidebar {
        guard case .sidebar(let layout) = try Reply.decode(wire.data) else { throw BridgeFailure.malformed }
        return layout
    }
    let chat = "0123456789abcdef0123456789abcdef"
    let session = "7f3c2a10-5b1e-4c7d-9a2e-0d4b8c6f1e23"
    var head = Writer()
    head.tag(13, 2, 0, 7, 0, 9, 0, 0, 0, 8)
    head.u64(17)
    head.u64(32)
    var old = head
    old.u32(1)
    old.u32(9)
    old.string(chat)
    // As a computer of 0.18 writes it: no Terminal is followed.
    let before = try sidebar(old)
    #expect(before.chats == [9: chat] && before.talks.isEmpty && !before.follows)
    var both = old
    both.u32(1)
    both.u32(7)
    both.string(session)
    let after = try sidebar(both)
    #expect(after.chats == before.chats && after.talks == [7: session] && after.follows)
    // Only talks: the chats' count is written, as 0. A session's shape isn't checked.
    var only = head
    only.u32(0)
    let empty = only
    only.u32(2)
    only.u32(7)
    only.string(session)
    only.u32(9)
    only.string("x")
    let followed = try sidebar(only)
    #expect(followed.chats.isEmpty && followed.talks == [7: session, 9: "x"])
    // Cut inside the list, or naming a Terminal it hasn't, twice, or one that is a chat: refused.
    for cut in 1..<(only.data.count - empty.data.count) {
        #expect(throws: BridgeFailure.self) { try Reply.decode(only.data.dropLast(cut)) }
    }
    for (frame, wrong) in [(empty, [5]), (empty, [7, 7]), (old, [9])] {
        var frame = frame
        frame.u32(UInt32(wrong.count))
        for id in wrong {
            frame.u32(UInt32(id))
            frame.string(session)
        }
        #expect(throws: BridgeFailure.malformed) { try Reply.decode(frame.data) }
    }
}

@Test func aSidebarEndsWithSinceWhenEachAgentIsAsItIsAndTheClockThatSaysSo() throws {
    func sidebar(_ data: Data) throws -> Sidebar {
        guard case .sidebar(let layout) = try Reply.decode(data) else { throw BridgeFailure.malformed }
        return layout
    }
    var head = Writer()
    head.tag(13, 2, 0, 7, 0, 9, 0, 0, 0, 8)
    head.u64(17)
    head.u64(32)
    head.u32(0)
    head.u32(0)
    // A computer before 0.24 says nothing of it: there is no age.
    let before = try sidebar(head.data)
    #expect(before.since.isEmpty && before.clock == 0 && before.follows)
    var told = head
    told.u32(3)
    for (id, since) in [(7, 5000), (12, 4000), (9, 4400)] as [(UInt32, UInt64)] {
        told.u32(id)
        told.u64(since)
    }
    told.u64(5060)
    // A Terminal the list hasn't is left out; the rest stands.
    let now = try sidebar(told.data)
    #expect(now.since == [7: 5000, 9: 4400] && now.clock == 5060)
    #expect(now.ordered == before.ordered && now.talks == before.talks)
    // After the clock come the Terminals of other profiles (0.25): none here.
    var more = told
    more.u32(0)
    more.string("later")
    #expect(try sidebar(more.data) == now)
    // Cut anywhere inside it, or one Terminal twice: refused, as the rest is.
    for cut in 1..<(told.data.count - head.data.count) {
        #expect(throws: BridgeFailure.malformed) { try Reply.decode(told.data.dropLast(cut)) }
    }
    var twice = head
    twice.u32(2)
    for _ in 0..<2 {
        twice.u32(7)
        twice.u64(5000)
    }
    twice.u64(5060)
    #expect(throws: BridgeFailure.malformed) { try Reply.decode(twice.data) }
    // A count the bytes cannot hold.
    var torn = head
    torn.u32(9)
    torn.u64(5060)
    #expect(throws: BridgeFailure.malformed) { try Reply.decode(torn.data) }
}

@Test func aSidebarNamesTheProfileOfEachTerminalStartedThroughAnother() throws {
    func sidebar(_ data: Data) throws -> Sidebar {
        guard case .sidebar(let layout) = try Reply.decode(data) else { throw BridgeFailure.malformed }
        return layout
    }
    var head = Writer()
    head.tag(13, 2, 0, 7, 0, 9, 0, 0, 0, 8)
    head.u64(17)
    head.u64(32)
    head.u32(0)
    head.u32(0)
    head.u32(1)
    head.u32(7)
    head.u64(5000)
    head.u64(5060)
    // A computer of 0.24 ends with the clock: no Terminal has a profile.
    let before = try sidebar(head.data)
    #expect(before.profiles.isEmpty && before.clock == 5060)
    var told = head
    told.u32(3)
    for (id, profile) in [(7, "claude@work"), (12, "codex@home"), (9, "agy@work")] as [(UInt32, String)] {
        told.u32(id)
        told.string(profile)
    }
    // One the list hasn't is left out; the rest stands.
    let now = try sidebar(told.data)
    #expect(now.profiles == [7: "claude@work", 9: "agy@work"])
    #expect(now.ordered == before.ordered && now.since == before.since && now.clock == before.clock)
    // What a computer to come writes after them is left unread: since 0.26
    // the awake flag, and since 0.29 the list, which these bytes are not.
    var more = told
    more.u32(1)
    more.string("later")
    let later = try sidebar(more.data)
    #expect(later.profiles == now.profiles && later.since == now.since && later.awake && later.list == nil)
    // Cut anywhere inside it, one Terminal twice or a profile without a name: refused.
    for cut in 1..<(told.data.count - head.data.count) {
        #expect(throws: BridgeFailure.malformed) { try Reply.decode(told.data.dropLast(cut)) }
    }
    for wrong in [[(7, "claude@work"), (7, "claude@home")], [(9, "")]] as [[(UInt32, String)]] {
        var frame = head
        frame.u32(UInt32(wrong.count))
        for (id, profile) in wrong {
            frame.u32(id)
            frame.string(profile)
        }
        #expect(throws: BridgeFailure.malformed) { try Reply.decode(frame.data) }
    }
}

@Test func profilesAndWhatAPlanHasLeftAreAskedInTheComputersWords() throws {
    var profiles = Writer()
    profiles.tag(62, 4)
    for word in ["set", "claude@work", "model", ""] { profiles.string(word) }
    #expect(try Request.profiles(["set", "claude@work", "model", ""]).encode() == frame(profiles.data))
    var usage = Writer()
    usage.tag(64)
    usage.string("claude@work")
    usage.u32(0)
    #expect(try Request.usage("claude@work", fresh: false).encode() == frame(usage.data))
    // Back to the agent's own model: an empty word, a string of length 0,
    // among those of `open` and of a workspace's start.
    var open = Writer()
    open.tag(1)
    open.u32(3)
    for word in ["agent:claude@work", "--model", ""] { open.string(word) }
    open.string("/w")
    open.u32(0)
    #expect(try Request.open(["agent:claude@work", "--model", ""], "/w").encode() == frame(open.data))
    // In a workspace, named before the same words by its id in the list.
    let row = #"{"id":"w7","root":"/w","project":"w","name":"Fix it","folder":"/w","branch":"","terminals":[1]}"#
    let list = try ProjectCatalog(reading: Data(#"{"version":1,"workspaces":[\#(row)],"agents":[]}"#.utf8))
    var named = Writer()
    named.tag(58)
    named.string("w7")
    named.data += open.data.dropFirst()
    let id = try #require(list.workspaces.first?.id)
    #expect(try Request.openIn(id, ["agent:claude@work", "--model", ""], "/w").encode() == frame(named.data))
    #expect(open.data.suffix(14) == Data([0, 0, 0, 0, 2, 0, 0, 0]) + Data("/w".utf8) + Data([0, 0, 0, 0]))
}

@Test func aComputersListCarriesItsProfilesAndOneOfBeforeNone() throws {
    let before = try ProjectCatalog(reading: Data(#"{"version":1,"workspaces":[],"agents":["claude"]}"#.utf8))
    #expect(before.profiles == nil)
    // Members it does not know are left unread; an agent's name that is no
    // plain word, or an id that is not of its agent, leaves that profile
    // out. Since 0.29 an agent the app has no name of (Grok here) is read
    // by the computer's title.
    let json = #"""
        {"version":1,"workspaces":[],"agents":["claude","codex"],"profiles":[
        {"id":"claude","agent":"claude","title":"Claude Code","name":"","program":"","home":"","arguments":"","environment":[],"model":"","effort":""},
        {"id":"claude@work","agent":"claude","title":"Claude Code · Work","name":"Work","program":"/x","home":"~/w","arguments":"--chrome","environment":["KEY"],"model":"claude-haiku-5-5","effort":"high","colour":"blue"},
        {"id":"grok","agent":"grok","title":"Grok"},
        {"id":"codex@work","agent":"claude","title":"Codex"},
        7,
        {"id":"codex","agent":"codex"}
        ],"profileProblems":[{"line":3,"problem":"no"}]}
        """#
    let list = try #require(try ProjectCatalog(reading: Data(json.utf8)).profiles)
    #expect(list.map(\.id) == ["claude", "claude@work", "grok", "codex"])
    #expect(list[1] == AgentProfile(
        id: "claude@work", agent: "claude", title: "Claude Code · Work", name: "Work", arguments: "--chrome",
        model: "claude-haiku-5-5", effort: "high", colour: "blue"))
    #expect(list[1].slug == "work" && list[0].slug == "" && list[2].title == "Grok" && list[3].title == "Codex")
    #expect(list.map(\.usageOf) == ["claude", "claude@work", "grok", "codex"])
    // Whose plan reading each one's is (0.27); one of another agent's is its own.
    let reading = #"""
        {"version":1,"workspaces":[],"agents":["claude"],"profiles":[
        {"id":"claude@work","agent":"claude","signIn":"claude@work","usageOf":"claude@work"},
        {"id":"claude@two","agent":"claude","signIn":"claude@work","usageOf":"claude@work"},
        {"id":"claude@odd","agent":"claude","usageOf":"codex"}]}
        """#
    let shared = try #require(try ProjectCatalog(reading: Data(reading.utf8)).profiles)
    #expect(shared.map(\.usageOf) == ["claude@work", "claude@work", "claude@odd"])
    // Inside the whole list, where workspaces share a folder.
    let whole = #"{"version":1,"workspaces":[],"agents":[],"workspaceCatalog":{"version":1,"workspaces":[],"agents":[],"profiles":[]}}"#
    #expect(try ProjectCatalog(reading: Data(whole.utf8)).profiles == [])
    // The answer to `profiles`, asked anew.
    #expect(AgentProfile.list(reading: #"{"profiles":[{"id":"pi","agent":"pi","more":1}],"profileProblems":[]}"#)?.map(\.id) == ["pi"])
    #expect(AgentProfile.list(reading: "There is no profile") == nil)
}

@Test func aComputersListSaysWhatEachProjectAndTheComputerWereLastStartedWith() throws {
    let before = try ProjectCatalog(reading: Data(
        #"{"version":1,"workspaces":[{"id":"a","project":"Ay","root":"/Ay","name":"Ay","folder":"/Ay","branch":"","terminals":[]}],"agents":[]}"#.utf8))
    #expect(before.lastStart == nil && before.workspaces[0].lastStart == nil)
    let json = #"""
        {"version":1,"workspaces":[
        {"id":"a","project":"Ay","root":"/Ay","name":"Ay","folder":"/Ay","branch":"","terminals":[],"lastStart":{"profile":"claude@work","place":"branch"}},
        {"id":"b","project":"Ay","root":"/Ay","name":"Fix","folder":"/w/fix","branch":"ms/fix","terminals":[]},
        {"id":"c","project":"Su","root":"/Su","name":"Su","folder":"/Su","branch":"","terminals":[],"lastStart":{"profile":"","place":"folder"}},
        {"id":"d","project":"Ot","root":"/Ot","name":"Ot","folder":"/Ot","branch":"","terminals":[],"lastStart":{"place":"elsewhere","more":1}}
        ],"agents":[],"profiles":[],"lastStart":{"profile":"claude@work"}}
        """#
    let list = try ProjectCatalog(reading: Data(json.utf8))
    #expect(list.lastStart == LastStart(profile: "claude@work"))
    #expect(list.workspaces.map(\.lastStart) == [
        LastStart(profile: "claude@work", place: .branch), nil, LastStart(profile: "", place: .folder), LastStart(),
    ])
    // What new work opens with, of a project and of the computer: "" is a
    // Terminal only, and a computer that says nothing of it is an older one.
    let told = try ProjectCatalog(reading: Data(#"""
        {"version":1,"workspaces":[
        {"id":"a","project":"Ay","root":"/Ay","name":"Ay","folder":"/Ay","branch":"","terminals":[],"lastStart":{"profile":"codex","place":"folder","always":"claude@work","alwaysPlace":"branch"}},
        {"id":"b","project":"Su","root":"/Su","name":"Su","folder":"/Su","branch":"","terminals":[],"lastStart":{"profile":"codex"}}
        ],"agents":[],"profiles":[],"lastStart":{"profile":"codex","always":"","alwaysPlace":"elsewhere"}}
        """#.utf8))
    #expect(told.workspaces.map(\.lastStart?.always) == ["claude@work", nil])
    #expect(told.workspaces.map(\.lastStart?.alwaysPlace) == [.branch, nil])
    #expect(told.lastStart?.always == "" && told.lastStart?.alwaysPlace == nil)
    // Nothing started there yet, and inside the whole list.
    let whole = #"{"version":1,"workspaces":[],"agents":[],"workspaceCatalog":{"version":1,"workspaces":[],"agents":[],"lastStart":{}}}"#
    #expect(try ProjectCatalog(reading: Data(whole.utf8)).lastStart == LastStart())
}

@Test @MainActor func projectsIncludePlainFoldersWithNoTerminals() async throws {
    var sent = [Data]()
    let bridge = Bridge(send: { sent.append($0) }, stop: {})
    try bridge.receive(hello)
    let result = Task.immediate { try await bridge.projects() }
    let list = Data([13, 0, 0, 0, 56, 1, 0, 0, 0, 4, 0, 0, 0]) + Data("list".utf8)
    #expect(sent.last == Packet.make(1, 1) + Packet.make(2, 1, list))
    let json = #"""
        {"version":1,"workspaces":[{"id":"w.1","project":"Ay","root":"/tmp/Ay",
         "folder":"/tmp/Ay","name":"Ay","branch":"","issue":"","stage":"doing","terminals":[]}],
         "bots":[],"agents":[]}
        """#
    try bridge.receive(Packet.make(2, 1, frame(Data([18]) + frame(Data(json.utf8)))))
    let catalog = try await result.value
    #expect(catalog.workspaces.map(\.folder) == ["/tmp/Ay"])
    #expect(catalog.workspaces.first?.terminals == [])
}

@Test @MainActor func anAmbiguousWorkspaceCannotRouteATerminalOrInterruptTheSidebar() async throws {
    let bridge = Bridge(send: { _ in }, stop: {})
    try bridge.receive(hello)
    var sidebar = [Reply]()
    let live = try bridge.subscribe(.sidebar) { if let item = try? $0.get() { sidebar.append(item) } }
    let result = Task.immediate { try await bridge.projects() }
    let json = #"""
        {"version":1,"workspaces":[
           {"id":"a","project":"Ay","root":"/a","name":"Ay","folder":"/a","branch":"","stage":"done","terminals":[7],"issue":""},
           {"id":"b","project":"Ay","root":"/b","name":"Ay","folder":"/b","branch":"","stage":"todo","terminals":[7],"issue":""}
        ],"bots":[],"agents":[]}
        """#
    try bridge.receive(Packet.make(2, 2, frame(Data([18]) + frame(Data(json.utf8)))))
    await #expect(throws: BridgeFailure.malformed) { try await result.value }
    try bridge.receive(Packet.make(2, live, frame(Data([3]))))
    #expect(sidebar == [.done] && bridge.ready)
}

/// What a 0.16.0 computer answers when three workspaces use one folder and
/// one has its own: each folder once, and inside it the whole list.
private let sharedFolder = #"""
    {"version":1,"workspaces":[
       {"id":"a","project":"Ay","root":"/Ay","name":"main","folder":"/Ay","git":true,"branch":"main","stage":"doing","terminals":[3,7,9],"issue":""},
       {"id":"d","project":"Ay","root":"/Ay","name":"Fix login","folder":"/w/fix-login","git":true,"branch":"ms/fix-login","stage":"todo","terminals":[],"issue":""}],
     "bots":[{"id":"bot","workspace":"a","name":"Reader","agent":"local","instructions":"Read","terminal":0,"status":"","minutes":0,"next":0,"turn":""}],
     "agents":["claude"],"workspaceCatalog":{"version":1,"workspaces":[
       {"id":"a","project":"Ay","root":"/Ay","name":"main","folder":"/Ay","git":true,"branch":"main","stage":"doing","terminals":[3],"issue":"","shared":true},
       {"id":"d","project":"Ay","root":"/Ay","name":"Fix login","folder":"/w/fix-login","git":true,"branch":"ms/fix-login","stage":"todo","terminals":[],"issue":""},
       {"id":"b","project":"Ay","root":"/Ay","name":"Reading list","folder":"/Ay","git":true,"branch":"main","stage":"review","terminals":[7],"issue":"","shared":true},
       {"id":"c","project":"Ay","root":"/Ay","name":"東京","folder":"/Ay","git":true,"branch":"main","stage":"doing","terminals":[9],"issue":"","shared":true}],
     "bots":[{"id":"bot","workspace":"b","name":"Reader","agent":"local","instructions":"Read","terminal":0,"status":"","minutes":0,"next":0,"turn":""}],
     "agents":["claude"],"sharedWorkspaces":true}}
    """#

@MainActor private func catalog(_ json: String) async throws -> ProjectCatalog {
    let bridge = Bridge(send: { _ in }, stop: {})
    try bridge.receive(hello)
    let result = Task.immediate { try await bridge.projects() }
    try bridge.receive(Packet.make(2, 1, frame(Data([18]) + frame(Data(json.utf8)))))
    return try await result.value
}

@Test @MainActor func workspacesOfOneFolderAreReadOneByOneWithTheirOwnTerminals() async throws {
    let list = try await catalog(sharedFolder)
    #expect(list.named)
    #expect(list.workspaces.map(\.name) == ["main", "Fix login", "Reading list", "東京"])
    #expect(list.workspaces.map(\.terminals) == [[3], [], [7], [9]])
    #expect(list.workspaces.map(\.sharesFolder) == [true, false, true, true])
    #expect(Set(list.workspaces.map(\.id.key)).count == 4)
    // The flag stands in the list itself where nothing is shared.
    let alone = #"{"version":1,"workspaces":[],"bots":[],"agents":[],"sharedWorkspaces":true}"#
    #expect(try await catalog(alone).named)
    #expect(try await !catalog(#"{"version":1,"workspaces":[],"bots":[],"agents":[]}"#).named)
}

@Test @MainActor func aFolderStandsTwiceOnlyWhereBothWorkspacesSayThatTheyShareIt() async throws {
    // Earlier computers say nothing. Then two rows for a folder are wrong.
    let quiet = sharedFolder.replacingOccurrences(
        of: #""terminals":[7],"issue":"","shared":true"#, with: #""terminals":[7],"issue":"""#)
    let twice = sharedFolder.replacingOccurrences(of: #""terminals":[7]"#, with: #""terminals":[3]"#)
    let nested = sharedFolder.replacingOccurrences(
        of: #""sharedWorkspaces":true}}"#, with: #""sharedWorkspaces":true,"workspaceCatalog":{}}}"#)
    for json in [quiet, twice, nested] {
        #expect(json != sharedFolder)
        await #expect(throws: BridgeFailure.malformed) { try await catalog(json) }
    }
    // Bots left in 0.17. A list that still names one, even of a workspace
    // that is gone, reads as its workspaces alone.
    let absent = sharedFolder.replacingOccurrences(of: #""workspace":"b""#, with: #""workspace":"z""#)
    #expect(absent != sharedFolder)
    #expect(try await catalog(absent).workspaces.count == 4)
}

/// What a person pinned or archived stands on its rows, for every device alike.
/// That the computer keeps it, one of before says with the order a person gave
/// its list by hand, which is read no more; and one of before that has none of it.
@Test @MainActor func whatIsPinnedOrArchivedIsRead() async throws {
    let plain = try await catalog(sharedFolder)
    #expect(!plain.shelves)
    #expect(plain.workspaces.allSatisfy { !$0.isPinned && !$0.isArchived && $0.place == nil })
    let marked = sharedFolder
        .replacingOccurrences(of: #""issue":"","shared":true"#, with: #""issue":"","shared":true,"pinned":true,"added":3"#)
        .replacingOccurrences(of: #""terminals":[],"issue":"""#, with: #""terminals":[],"issue":"","archived":true,"pinned":0,"added":-1"#)
    for says in [
        #""projectOrder":true,"groups":[{"id":"5f","name":"İş","color":"teal","projects":["/Ay"]}]"#, #""begin":1"#,
    ] {
        let list = try await catalog(
            marked.replacingOccurrences(of: #""sharedWorkspaces":true"#, with: #""sharedWorkspaces":true,"# + says))
        #expect(list.shelves)
        #expect(list.workspaces.map(\.isPinned) == [true, false, true, true])
        #expect(list.workspaces.map(\.isArchived) == [false, true, false, false])
        #expect(list.workspaces.map(\.place) == [3, -1, 3, 3])
    }
}

/// How often something changed on the computer about its phones stands beside
/// the order of the list: the phone asks again where it is another than in
/// the last answer. One that is missing is of an older Moonship, and one that
/// cannot be read takes nothing else of the list with it.
@Test @MainActor func theListTellsHowOftenSomethingChangedAboutThePhones() async throws {
    #expect(try await catalog(sharedFolder).network == nil)
    func told(_ number: String) async throws -> ProjectCatalog {
        let json = sharedFolder.replacingOccurrences(
            of: #""sharedWorkspaces":true"#,
            with: #""sharedWorkspaces":true,"projectOrder":true,"network":\#(number)"#)
        #expect(json != sharedFolder)
        return try await catalog(json)
    }
    #expect(try await told("41").network == 41)
    // Nothing changed yet: that is a number too, and no older Moonship.
    #expect(try await told("0").network == 0)
    #expect(try await told("18446744073709551615").network == .max)
    for number in [#""41""#, "-1", "4.5", "null", "{}"] {
        let list = try await told(number)
        #expect(list.network == nil && list.shelves && list.workspaces.count == 4)
    }
}

@Test @MainActor func aNewWorkspaceTellsItsNameOnlyToAComputerThatKeepsIt() async throws {
    let workspace = try #require(try await catalog(sharedFolder).workspaces.first)
    let base = Data(repeating: 2, count: 32)
    func bytes(_ call: WorkspaceRequest) throws -> [UInt32] {
        // Tag, terminal, folder hash, then the kind of the saved workspace.
        let data = try Request.workspace(call).encode()
        return [data.little(UInt32.self, at: 4 + 1 + 4 + 4 + 32)]
    }
    for (named, listing, creating) in [(false, UInt32(4), UInt32(4)), (true, 6, 5)] {
        var call = try WorkspaceRequest(workspace, named: named, greeting: Greeting(hello))
        #expect(try bytes(call) == [listing])
        call.selection = .create(base, "fix-login", .claude)
        if named { call.title = "Fix login" }
        #expect(try bytes(call) == [creating])
        #expect(try Request.workspace(call).encode().contains(Data("Fix login".utf8)) == named)
        call.selection = .existing(base, nil)
        #expect(try bytes(call) == [4])
        #expect(try !Request.workspace(call).encode().contains(Data("Fix login".utf8)))
    }
}

@Test func aWorkspaceNameIsOneTrimmedLineOfAtMost512Bytes() {
    #expect(WorkspaceProject.title("  Fix \u{a0}login\u{3000}\n") == "Fix \u{a0}login")
    #expect(WorkspaceProject.title("İstanbul 🌉") == "İstanbul 🌉")
    for text in ["", " \n\t", "two\nlines", "bell\u{7}", "over\u{202e}ride", "\u{2066}a"] {
        #expect(WorkspaceProject.title(text) == nil)
    }
    #expect(WorkspaceProject.title(String(repeating: "é", count: 256))?.utf8.count == 512)
    #expect(WorkspaceProject.title(String(repeating: "é", count: 257)) == nil)
}

@Test @MainActor func aFreeNameIsSuggestedAndAUsedOneIsExplained() async throws {
    let list = try await catalog(sharedFolder)
    let names = WorkspaceNames(list.workspaces, root: "/Ay")
    #expect(names.suggestion() == "Workspace 1")
    #expect(names.suggestion("Fix login") == "Fix login 2")
    #expect(names.suggestion("Read the docs") == "Read the docs")
    #expect(WorkspaceNames(list.workspaces, root: "/Other").suggestion("Fix login") == "Fix login")
    let long = names.suggestion(String(repeating: "Fix login ", count: 12))
    #expect(long == String(repeating: "Fix login ", count: 12))
    #expect(names.problem("fix LOGIN", sharing: false) == .conflict)
    #expect(names.problem("ms/fix-login", sharing: true) == .conflict)
    // Only in the same folder would it look like the project itself.
    #expect(names.problem("ay", sharing: true) == .conflict)
    #expect(names.problem("ay", sharing: false) == nil)
    // Without a branch of its own it needs no letters.
    #expect(names.problem("🌖", sharing: true) == nil)
    #expect(names.problem("🌖", sharing: false) == .invalid)
    #expect(names.problem(" ", sharing: true) == .invalid)
    // A folder can be in the way without its branch, so without any row.
    let after = WorkspaceNames(list.workspaces, root: "/Ay", refused: ["Workspace 1"])
    #expect(after.suggestion() == "Workspace 2")
    #expect(after.problem("workspace 1", sharing: false) == .conflict)
}

@Test @MainActor func aFolderIsSharedByNameAndEveryRefusalIsExplained() async throws {
    var sent = [Data]()
    let bridge = Bridge(send: { sent.append($0) }, stop: {})
    try bridge.receive(hello)
    let listing = Task.immediate { try await bridge.projects() }
    try bridge.receive(Packet.make(2, 1, frame(Data([18]) + frame(Data(sharedFolder.utf8)))))
    let item = try #require(try await listing.value.workspaces.first)
    var asked: Data?
    func share(_ id: UInt32, _ title: String, _ reply: Data) async throws -> WorkspaceResult {
        let result = Task.immediate { try await bridge.shareProject(item.id, title: title, agent: .claude) }
        asked = sent.last
        try bridge.receive(Packet.make(2, id, frame(reply)))
        return try await result.value
    }
    let opened = try await share(2, " Plan the week ", Data([18]) + frame(Data(#"{"version":1,"terminal":41}"#.utf8)))
    guard case .opened(41) = opened else { throw BridgeFailure.malformed }
    var call = Writer()
    call.tag(56, 5)
    for text in ["share", "a", "Plan the week", "--agent", "claude"] { call.string(text) }
    #expect(asked == Packet.make(1, 2) + Packet.make(2, 2, frame(call.data)))
    let kept = "Workspace saved. Open it from Projects to retry the terminal."
    guard case .saved = try await share(3, "Plan", Data([4]) + frame(Data(kept.utf8))) else {
        throw BridgeFailure.malformed
    }
    let used = "That name is already in use here. Choose another workspace name."
    await #expect(throws: WorkspaceIssue.conflict) {
        try await share(4, "Plan", Data([4]) + frame(Data(used.utf8)))
    }
    await #expect(throws: BridgeFailure.remote("Cannot save Projects.")) {
        try await share(5, "Plan", Data([4]) + frame(Data("Cannot save Projects.".utf8)))
    }
    // Nothing in this answer says whether the workspace was made.
    await #expect(throws: WorkspaceIssue.check) { try await share(6, "Plan", Data([3])) }
    let before = sent.count
    await #expect(throws: WorkspaceIssue.invalid) { try await bridge.shareProject(item.id, title: "two\nlines") }
    #expect(sent.count == before)
}

@Test func aRetainedLoginNeedsBothTheSameUserAndAPinnedKey() {
    let account = SSHSession.Account(user: "dev", fingerprint: "verified")
    var route = Endpoint(host: "localhost", user: "dev")
    #expect(!account.matches(route))
    route.fingerprints = ["other"]
    #expect(!account.matches(route))
    route.fingerprints.append("verified")
    #expect(account.matches(route))
    route.user = "different"
    #expect(!account.matches(route))
}

@Test func aFileWithoutLinesIsToldByWhatHappenedToIt() throws {
    func said(_ status: String, from: String? = nil, staged: Bool) -> String {
        Change(path: "icon.png", status: status, from: from).withoutLines(staged: staged)
    }
    #expect(said(" M", staged: false) == "Binary files differ" && said("??", staged: false) == "Binary files differ")
    #expect(said("D ", staged: true) == "deleted file mode 100644\nBinary files differ")
    #expect(said("RM", from: "old.png", staged: true) == "rename from old.png\nBinary files differ")
    #expect(said("RM", from: "old.png", staged: false) == "Binary files differ")
    #expect(said("C ", from: "old.png", staged: true) == "copy from old.png\nBinary files differ")
    // The computer's words say whether it is no text, or too much of it.
    let call = try GitReview(3, folder: "/folder", greeting: Greeting(hello))
    for (words, why) in [
        ("Use Git to review this file type.", NoLines.notText), ("This patch is too large to preview.", .tooLarge),
    ] {
        var refusal = Writer()
        refusal.tag(0)
        refusal.string(words)
        #expect(throws: why) { try call.response(refusal.data, 2) }
    }
}

@Test func newFilePatchesMatchExactLinesAndValidateBothPaths() throws {
    #expect(try Repository.newFilePatch(Data()) == "")
    #expect(try Repository.newFilePatch(Data("a\r\n\r\nb\n".utf8)) == "+a\r\n+\r\n+b\n")
    #expect(try Repository.newFilePatch(Data("a\nİstanbul".utf8)) == "+a\n+İstanbul")
    #expect(throws: NoLines.self) { try Repository.newFilePatch(Data([0, 1, 2])) }
    #expect(throws: NoLines.self) { try Repository.newFilePatch(Data([255])) }
    for source in ["/wrong", "../outside", "a/../file"] {
        let output = Data("R  current\0\(source)\0".utf8)
        #expect(throws: BridgeFailure.malformed) { try Repository.parse(output, root: "/tmp") }
    }
}

@Test func desktopRequestBytes() throws {
    #expect(try Request.sidebar.encode() == Data([1, 0, 0, 0, 19]))
    #expect(try Request.write(42, Data([13])).encode() == Data([10, 0, 0, 0, 4, 42, 0, 0, 0, 1, 0, 0, 0, 13]))
    #expect(try Request.open([], "").encode() == Data([13, 0, 0, 0, 1] + Array(repeating: 0, count: 12)))
    #expect(try Request.resize(1, 80, 24, 8, 15, []).encode().suffix(8) == Data([24, 0, 80, 0, 15, 0, 8, 0]))
    #expect(try Reply.decode(Data([8, 24, 0, 80, 0, 1, 0, 0, 0, 0, 0, 0, 0])) == .attached(80, 24, 1))
}

@Test func hostileLengthsAndPrefixes() throws {
    let reply = Data([6, 4, 0, 0, 0, 4, 3, 2, 1])
    for size in 0..<reply.count {
        #expect(throws: BridgeFailure.malformed) { try Reply.decode(reply.prefix(size)) }
    }
    for tag: UInt8 in [6, 13, 14, 16, 18, 22] {
        #expect(throws: BridgeFailure.malformed) { try Reply.decode(Data([tag, 255, 255, 255, 255])) }
    }
    var parser = Framer()
    #expect(throws: BridgeFailure.malformed) { try parser.feed(hello + Data([2, 1, 0, 0, 0, 1, 128, 0, 0])) }
}

@Test func layoutPreservesTreeAndHelperOrder() throws {
    var w = Writer()
    w.tag(13, 3, 1, 2, 0, 5)
    w.u64(3)
    for n: UInt32 in [0, 7] { w.u32(n) }
    w.u64(4)
    for n: UInt32 in [0, 8, 0, 12, 1, 7, 1, 8, 2, 8, 5, 12, 8, 6] { w.u32(n) }
    guard case .sidebar(let s) = try Reply.decode(w.data) else {
        Issue.record("Expected Sidebar")
        return
    }
    #expect(s.ordered == [5, 8, 12, 7])
    #expect(s.focus == 5 && s.pins == [7] && s.unseen == [8])
    #expect(s.rows == [.split(horizontal: true, children: [.terminal(5), .terminal(7)], weights: [3, 4])])
    for n in 0..<w.data.count { #expect(throws: BridgeFailure.self) { try Reply.decode(w.data.prefix(n)) } }
}

@Test @MainActor func aBusySiblingAndPongsCannotHideAStalledScreen() throws {
    var sent = [Data]()
    let b = Bridge(send: { sent.append($0) }, stop: {})
    try b.receive(hello)
    var closed = [UInt32]()
    var complete = 0
    func subscribe(_ number: UInt32) throws -> UInt32 {
        try b.subscribe(.attach(number)) {
            if case .failure(let error) = $0, error as? BridgeFailure == .timeout { closed.append(number) }
            if case .success(.output) = $0 { complete += 1 }
        }
    }
    let healthy = try subscribe(1)
    _ = try subscribe(2)
    let partial = try subscribe(3)
    let screen = frame(Data([8, 24, 0, 80, 0, 3, 0, 0, 0, 0, 0, 0, 0]))
    let text = frame(Data([6, 3, 0, 0, 0, 65, 66, 67]))
    try b.receive(Packet.make(2, healthy, screen + text))
    try b.receive(Packet.make(2, partial, screen + text.prefix(5)))
    b.probe()
    try b.receive(Packet.make(6, 1))
    try b.write(to: 1, Data([13]))
    try b.receive(Packet.make(2, healthy, text))
    b.tick(now: .now + .seconds(5))
    #expect(b.ready && b.unacknowledgedWrites == 1)
    #expect(closed.sorted() == [2, 3] && complete == 2)
    #expect(!sent.contains(Packet.make(3, healthy)))
    #expect(sent.contains(Packet.make(3, partial)))
    try b.receive(Packet.make(2, partial, text.dropFirst(5)) + Packet.make(2, healthy, text))
    #expect(complete == 3)
}

@Test @MainActor func onlyIncompleteSnapshotsExpireAfterASizeChange() throws {
    let b = Bridge(send: { _ in }, stop: {})
    try b.receive(hello)
    var failures = 0
    let channel = try b.subscribe(.attach(4)) { if case .failure = $0 { failures += 1 } }
    try b.receive(Packet.make(2, channel, frame(Data([8, 24, 0, 80, 0, 0, 0, 0, 0, 0, 0, 0, 0]))))
    try b.receive(Packet.make(6, 1))
    b.tick(now: .now + .seconds(20))
    #expect(failures == 0 && b.ready)
    try b.receive(Packet.make(6, 2))
    try b.receive(Packet.make(2, channel, frame(Data([8, 24, 0, 80, 0, 3, 0, 0, 0, 0, 0, 0, 0]))))
    b.pauseHeartbeat()
    b.tick(now: .now + .seconds(50))
    #expect(failures == 0 && b.ready)
    b.probe(fresh: true)
    try b.receive(Packet.make(6, 3))
    b.tick(now: .now + .seconds(5))
    #expect(failures == 1 && b.ready)
}

@Test @MainActor func fragmentationAndInterleaving() throws {
    var sent: [Data] = []
    let b = Bridge(send: { sent.append($0) }, stop: {})
    var replies: [Reply] = []
    for byte in hello { try b.receive(Data([byte])) }
    let a = try b.subscribe(.attach(7)) { if let r = try? $0.get() { replies.append(r) } }
    let c = try b.subscribe(.sidebar) { if let r = try? $0.get() { replies.append(r) } }
    let one = frame(Data([6, 2, 0, 0, 0, 49, 50]))
    let data =
        Packet.make(2, a, one.prefix(6)) + Packet.make(7, 4) + Packet.make(2, c, frame(Data([3])))
        + Packet.make(2, a, one.suffix(5) + one)
    for byte in data { try b.receive(Data([byte])) }
    #expect(replies == [.done, .output(Data([49, 50])), .output(Data([49, 50]))])
    #expect(sent.contains(Packet.make(8, 4)))
    #expect(!sent.contains(Packet.make(4, a)))
    b.close()
}

@Test @MainActor func initialReadsAreHeldUntilTheSelectionIsVerified() throws {
    var sent = [Data]()
    let b = Bridge(send: { sent.append($0) }, stop: {})
    var replies = [Reply]()
    #expect(throws: BridgeFailure.malformed) { try b.prepareInitialReads(7) }
    try b.receive(hello + Packet.make(6, 1))
    b.probe(fresh: true)
    try b.prepareInitialReads(7)
    #expect(sent.count == 3)
    #expect(throws: BridgeFailure.malformed) { try b.prepareInitialReads(9) }
    let first = frame(Data([6, 2, 0, 0, 0, 65, 66]))
    let before = Packet.make(2, 2, first.prefix(5)) + Packet.make(2, 1, frame(Data([3])))
    try b.receive(before + Packet.make(6, 2) + Packet.make(2, 2, first.suffix(6)))
    let list = try b.subscribe(.sidebar) { if let r = try? $0.get() { replies.append(r) } }
    let screen = try b.subscribe(.attach(7)) { if let r = try? $0.get() { replies.append(r) } }
    #expect(list == 1 && screen == 2 && replies.isEmpty)
    #expect(sent.count == 3)
    try b.deliverInitialReads()
    #expect(replies == [.done, .output(Data([65, 66]))])
    try b.deliverInitialReads()
    #expect(replies.count == 2)
    b.close()
}

@Test @MainActor func changingTheSelectionDiscardsEarlyBytesAndClosesTheOldStream() throws {
    var sent = [Data]()
    let b = Bridge(send: { sent.append($0) }, stop: {})
    try b.receive(hello)
    try b.prepareInitialReads(2)
    var replies = [Reply]()
    try b.receive(Packet.make(2, 2, frame(Data([3]))))
    try b.subscribe(.sidebar) { _ in }
    let chosen = try b.subscribe(.attach(3)) { if let r = try? $0.get() { replies.append(r) } }
    try b.deliverInitialReads()
    #expect(replies.isEmpty && chosen == 3)
    #expect(sent.contains(Packet.make(3, 2)))
    try b.receive(Packet.make(2, 2, frame(Data([3]))) + Packet.make(2, 3, frame(Data([3]))))
    #expect(replies == [.done])
    b.close()
}

@Test @MainActor func abandonedReadAheadHasBoundedStorage() throws {
    let b = Bridge(send: { _ in }, stop: {})
    try b.receive(hello)
    try b.prepareInitialReads(1)
    let full = Packet.make(2, 1, Data(repeating: 0, count: 32_768))
    for _ in 0..<64 { try b.receive(full) }
    #expect(throws: BridgeFailure.overflow) { try b.receive(full) }
    b.close()
}

@Test @MainActor func aSlowWriteCanBeAcknowledgedAcrossAPathChangeWithoutReplaying() throws {
    var sent = [Data]()
    var warnings = 0
    let b = Bridge(send: { sent.append($0) }, stop: {})
    b.onWriteFailure = { _, _ in warnings += 1 }
    try b.receive(hello)
    try b.write(to: 7, Data([13]))
    for _ in 0..<10 { b.probe() }
    b.tick(now: .now + .seconds(3))
    #expect(b.ready && sent.count == 2 && b.unacknowledgedWrites == 1 && warnings == 0)
    try b.receive(Packet.make(2, 1, frame(Data([3]))) + Packet.make(6, 1))
    #expect(b.ready && sent.count == 2 && b.unacknowledgedWrites == 0 && warnings == 0)
    b.probe()
    try b.write(to: 7, Data([13]))
    b.tick(now: .now + .seconds(6))
    #expect(!b.ready && sent.count == 4 && warnings == 1)
}

@Test @MainActor func onlyReportUnconfirmedKeysToTheirOwnPane() throws {
    let b = Bridge(send: { _ in }, stop: {})
    var lost = [Set<TerminalID>]()
    b.onWriteFailure = { affected, _ in lost.append(affected) }
    try b.receive(hello)
    try b.write(to: 3, Data([65]))
    try b.write(to: 4, Data([66]))
    try b.write(to: 4, Data([13]))
    try b.write(to: 9, Data([27]), wheel: true)
    try b.receive(Packet.make(2, 1, frame(Data([3]))))
    #expect(b.unacknowledgedWrites == 3)
    b.close()
    #expect(lost == [[4]])
    #expect(b.unacknowledgedWrites == 0)
}

@Test @MainActor func aWriteIsToldOnceWhetherTheComputerHasIt() throws {
    let b = Bridge(send: { _ in }, stop: {})
    var told = [String]()
    b.onWriteFailure = { _, _ in told.append("lost") }
    try b.receive(hello)
    try b.write(to: 3, Data([65])) { told.append("first \($0)") }
    try b.write(to: 3, Data([66]))
    try b.write(to: 4, Data([67])) { told.append("last \($0)") }
    try b.receive(Packet.make(2, 1, frame(Data([3]))))
    #expect(told == ["first true"])
    b.close()
    b.close()
    #expect(told == ["first true", "last false", "lost"])
}

@Test @MainActor func anIdleWriterCanCloseWithoutImplyingThatInputWasLost() throws {
    let client = Bridge(send: { _ in }, stop: {})
    var warnings = 0
    client.onWriteFailure = { _, _ in warnings += 1 }
    try client.receive(hello)
    try client.write(to: 1, Data([65]))
    try client.receive(Packet.make(2, 1, frame(Data([3]))))
    #expect(client.unacknowledgedWrites == 0)
    try client.receive(Packet.make(3, 1))
    #expect(warnings == 0)
    try client.write(to: 1, Data([66]))
    try client.receive(Packet.make(3, 2))
    #expect(warnings == 1 && client.unacknowledgedWrites == 0)
    client.close()
    #expect(warnings == 1)
}

@Test @MainActor func rapidScrollingLeavesRoomForTypingOnASlowTransport() throws {
    var sent = [Data]()
    let bridge = Bridge(send: { sent.append($0) }, stop: {})
    var lost = [Set<TerminalID>]()
    bridge.onWriteFailure = { affected, _ in lost.append(affected) }
    try bridge.receive(hello)
    let wheel = Data("\u{1b}[<64;3;3M".utf8)
    for _ in 0..<64 { try? bridge.write(to: 4, wheel, wheel: true) }
    #expect(bridge.unacknowledgedWrites > 0 && bridge.unacknowledgedWrites <= 48)
    let before = sent.count
    for byte in "İstanbul\r".utf8 { try bridge.write(to: 7, Data([byte])) }
    #expect(sent.count == before + "İstanbul\r".utf8.count)
    bridge.close()
    #expect(lost == [[7]])
}

@Test @MainActor func pendingWheelReceiptsCannotConsumeAnyOfThe64KeySlots() throws {
    let bridge = Bridge(send: { _ in }, stop: {})
    try bridge.receive(hello)
    let wheel = Data("\u{1b}[<64;3;3M".utf8)
    let done = Packet.make(2, 1, frame(Data([3])))
    let key = Data("ş".utf8)
    for _ in 0..<32 { try bridge.write(to: 4, wheel, wheel: true) }
    #expect(throws: BridgeFailure.overflow) { try bridge.write(to: 4, wheel, wheel: true) }
    for _ in 0..<64 { try bridge.write(to: 7, key) }
    #expect(bridge.unacknowledgedWrites == 96)
    #expect(throws: BridgeFailure.overflow) { try bridge.write(to: 7, key) }
    for _ in 0..<32 { try bridge.receive(done) }
    // A scroll receipt cannot release a keyboard slot.
    #expect(bridge.unacknowledgedWrites == 64)
    #expect(throws: BridgeFailure.overflow) { try bridge.write(to: 7, key) }
    try bridge.receive(done)
    try bridge.write(to: 7, key)
    for _ in 0..<64 { try bridge.receive(done) }
    #expect(bridge.unacknowledgedWrites == 0)
    bridge.close()
}

@Test @MainActor func onlyADoneReplyCanConfirmInput() throws {
    let bridge = Bridge(send: { _ in }, stop: {})
    var lost = [Set<TerminalID>]()
    bridge.onWriteFailure = { affected, _ in lost.append(affected) }
    try bridge.receive(hello)
    try bridge.write(to: 2, Data([13]))
    try bridge.receive(Packet.make(2, 1, frame(Data([1, 2, 0, 0, 0]))))
    #expect(lost == [[2]])
    #expect(bridge.unacknowledgedWrites == 0)
    bridge.close()
    #expect(lost == [[2]])
}

@Test @MainActor func creditAndBoundedInput() throws {
    var sent = [Data]()
    let b = Bridge(send: { sent.append($0) }, stop: {})
    try b.receive(hello)
    var count = 0
    let id = try b.subscribe(.attach(1)) { if case .success(.output(let data)) = $0 { count += data.count } }
    let size = 129 << 10
    var w = Writer()
    w.tag(6)
    w.blob(Data(repeating: 65, count: size))
    try b.receive(Packet.request(frame(w.data), id: id, open: false))
    #expect(count == size)
    #expect(sent.contains(Packet.make(4, id, Data(little: UInt32(128 << 10)))))
    for _ in 0..<64 { try b.write(to: 7, Data([13])) }
    #expect(throws: BridgeFailure.overflow) { try b.write(to: 7, Data([13])) }
    b.close()
    let total = sent.count
    #expect(throws: BridgeFailure.disconnected) { try b.write(to: 7, Data([13])) }
    #expect(sent.count == total)
}

@Test @MainActor func identityBeforeAnyRequest() throws {
    for (id, expected) in [(Data(), BridgeFailure.changedDevice), (Data(0..<16), .changedKeeper)] {
        var sent = [Data]()
        let b = Bridge(send: { sent.append($0) }, stop: {})
        #expect(throws: expected) {
            try b.receive(hello, device: id, keeper: Data()) { _ in Issue.record("Untrusted") }
        }
        #expect(!b.ready && sent.isEmpty)
    }
}

@Test @MainActor func detectsStalledConnectionAndFailsPending() throws {
    var stopped = false
    var failure: BridgeFailure?
    let b = Bridge(send: { _ in }, stop: { stopped = true })
    try b.receive(hello)
    try b.subscribe(.sidebar) { if case .failure(let error) = $0 { failure = error as? BridgeFailure } }
    b.tick(now: .now + .seconds(15))
    #expect(failure == .timeout && stopped)
}

@Test @MainActor func aRecentKeystrokeGetsTimeForItsOwnReceiptWithoutResettingThePingDeadline() {
    func expired(_ ping: Int, lastKey: Int?, rtt: Int = 300) -> Bool {
        Bridge.expired(
            waiting: .milliseconds(ping), silent: .milliseconds(ping),
            roundTrip: .milliseconds(rtt), interactive: true, awaitingInput: true,
            sinceLastKey: lastKey.map { .milliseconds($0) })
    }
    // A 300 ms route starts returning ordered data just after 5 seconds,
    // but the last letter was sent only a second ago.
    #expect(!expired(5_300, lastKey: 1_140))
    #expect(!expired(5_800, lastKey: 1_910))
    #expect(expired(5_300, lastKey: 5_100))
    #expect(expired(5_300, lastKey: nil))
    #expect(expired(6_500, lastKey: 1))
    #expect(expired(12_000, lastKey: 1, rtt: 2_000))
}

@Test @MainActor func adaptsDeadlineToProgressAndLatency() {
    func expired(_ elapsed: Int, silence: Int? = nil, rtt: Int = 20, active: Bool = true) -> Bool {
        Bridge.expired(
            waiting: .milliseconds(elapsed), silent: .milliseconds(silence ?? elapsed),
            roundTrip: .milliseconds(rtt), interactive: active)
    }
    #expect(!expired(1999))
    #expect(expired(2000))
    #expect(!expired(3100, rtt: 400))
    #expect(expired(3200, rtt: 400))
    #expect(!expired(8000, silence: 1400))
    #expect(expired(12000, silence: 0, rtt: 8000))
    #expect(!expired(11999, active: false))
    #expect(expired(12000, active: false))
    #expect(Bridge.quietDelay(roundTrip: .milliseconds(12), standby: true) == .milliseconds(180))
    #expect(Bridge.quietDelay(roundTrip: .milliseconds(80), standby: true) == .milliseconds(320))
    #expect(Bridge.quietDelay(roundTrip: .milliseconds(240), standby: true) == .milliseconds(720))
    #expect(Bridge.quietDelay(roundTrip: .milliseconds(400), standby: true) == nil)
    #expect(Bridge.quietDelay(roundTrip: nil) == nil)
    #expect(Bridge.quietDelay(roundTrip: nil, standby: true) == .milliseconds(750))
    #expect(Bridge.quietDelay(roundTrip: .milliseconds(6)) == .milliseconds(500))
    #expect(Bridge.quietDelay(roundTrip: .milliseconds(110)) == .milliseconds(880))
    #expect(Bridge.quietDelay(roundTrip: .milliseconds(400)) == nil)
    #expect(Bridge.quietDelay(roundTrip: .milliseconds(12), returning: true) == .milliseconds(180))
    #expect(Bridge.quietDelay(roundTrip: .milliseconds(45), returning: true) == .milliseconds(360))
    #expect(Bridge.quietDelay(roundTrip: .milliseconds(240), returning: true) == nil)
}

@Test @MainActor func verifiedReturnHasTimeForTheNewHandshakeBeforeDroppingPreviews() throws {
    for milliseconds in [10, 45, 115, 175, 225, 275, 350] {
        let rtt = Duration.milliseconds(milliseconds)
        let start = try #require(Bridge.quietDelay(roundTrip: rtt, returning: true, standby: true))
        // At least two round trips for a healthy link to answer. Leave
        // time for a new transport plus its proof, even with radio jitter.
        #expect(start >= rtt * 2)
        #expect(start + rtt * 3 + .milliseconds(80) < max(.milliseconds(700), rtt * 6))
    }
    #expect(Bridge.quietDelay(roundTrip: .milliseconds(275), standby: true) == .milliseconds(825))
    #expect(Bridge.quietDelay(roundTrip: .milliseconds(275), returning: true) == nil)
}

@Test @MainActor func cutBeforeFirstPingDoesNotStrandAnAuthenticatedWorkspace() async throws {
    var attempts = Set<Int>()
    let links = try (0..<6).map { i in
        let bridge = Bridge(send: { _ in }, stop: {})
        bridge.hasStandby = { i != 1 }
        bridge.onQuiet = { attempts.insert(i) }
        try bridge.receive(hello) { _ in
            try bridge.subscribe(.programs, single: true) { _ in }
        }
        return bridge
    }
    defer { for link in links { link.close() } }
    try links[2].write(to: 1, Data([13]))
    try links[3].subscribe(.open(["cat"], ""), single: true) { _ in }
    try links[4].receive(Packet.make(6, 1))
    links[5].interactive = false
    let history = Task { try? await links[0].request(.scroll(1, 5)) }
    defer { history.cancel() }
    for _ in 0..<150 where attempts.isEmpty { try await Task.sleep(for: .milliseconds(10)) }
    #expect(attempts == [0])
    #expect(links.allSatisfy { $0.ready })
    #expect(!links[0].allowsUpgrade)
}

/// What is above the screen of Claude Code: a computer that knows no such request is asked once.
@Test @MainActor func whatIsAboveAScreenIsAskedOfAComputerThatHasIt() async throws {
    #expect(try Request.above(5, 512).encode() == frame(Data([77, 5, 0, 0, 0, 0, 2, 0, 0])))
    let rows = Data("\u{1b}[2;1Hrow".utf8)
    let answer = Data([28, 0, 2, 37, 0, UInt8(rows.count), 0, 0, 0]) + rows
    #expect(try Reply.decode(answer) == .above(37, 512, rows))
    #expect(throws: BridgeFailure.malformed) { try Reply.decode(Data([28, 1, 2, 37, 0, 0, 0, 0, 0])) }

    var sent = [Data]()
    let bridge = Bridge(send: { sent.append($0) }, stop: {})
    defer { bridge.close() }
    try bridge.receive(hello)
    // A stream that opens, and its first request behind both of their headers.
    func asked() -> [UInt32] { sent.compactMap { $0.count > 22 && $0[0] == 1 && $0[22] == 77 ? UInt32($0[1]) : nil } }
    func waits(_ count: Int) async throws {
        for _ in 0..<150 where asked().count < count { try await Task.sleep(for: .milliseconds(5)) }
        #expect(asked().count == count)
    }
    let first = Task { await bridge.above(5, rows: 512) }
    try await waits(1)
    try bridge.receive(Packet.make(2, asked()[0], frame(answer)))
    let got = await first.value
    #expect(got?.columns == 37 && got?.rows == 512 && got?.bytes == rows)
    // Where its program has none, it is asked again; where it knows no such request, it is not.
    for (count, words) in [(2, "what is above comes as its wheel is turned"), (3, "malformed request")] {
        let next = Task { await bridge.above(5, rows: 512) }
        try await waits(count)
        try bridge.receive(Packet.make(2, asked()[count - 1], frame(Data([4]) + frame(Data(words.utf8)))))
        #expect(await next.value == nil)
    }
    #expect(await bridge.above(5, rows: 512) == nil)
    #expect(asked().count == 3)
}

@Test @MainActor func onlyQuietForegroundLinksMayPrepareAnotherRoute() async throws {
    var started = Set<Int>()
    var cancelled = Set<Int>()
    func active(_ index: Int) throws -> Bridge {
        let bridge = Bridge(send: { _ in }, stop: {})
        bridge.onQuiet = {
            started.insert(index)
            do { try await Task.sleep(for: .seconds(10)) } catch { cancelled.insert(index) }
        }
        try bridge.receive(hello)
        try bridge.receive(Packet.make(6, 1))
        bridge.probe()
        return bridge
    }
    let links = try (0..<8).map { try active($0) }
    defer { for bridge in links { bridge.close() } }
    links[1].pauseHeartbeat()
    links[2].interactive = false
    try links[3].receive(Packet.make(6, 2))
    try links[4].write(to: 1, Data([0x61]))
    try links[5].subscribe(.open([], ""), single: true) { _ in }
    let loading = Task.immediate { try await links[6].projects() }
    let saving = Task.immediate { try await links[7].addProject("/folder") }
    defer {
        loading.cancel()
        saving.cancel()
    }
    for _ in 0..<100 where started.count < 2 { try await Task.sleep(for: .milliseconds(10)) }
    #expect(started == [0, 6])
    try links[0].receive(Packet.make(6, 2))
    for _ in 0..<20 where cancelled.isEmpty { try await Task.sleep(for: .milliseconds(5)) }
    #expect(cancelled == [0])
    #expect(links.allSatisfy { $0.ready })
}

@Test @MainActor func returnCancelsRoutePreparationWhenTheOriginalLinkRecovers() async throws {
    var started = Set<Int>()
    var cancelled = Set<Int>()
    let links = try (0..<5).map { index in
        let b = Bridge(send: { _ in }, stop: {})
        b.onQuiet = {
            started.insert(index)
            do { try await Task.sleep(for: .seconds(10)) } catch { cancelled.insert(index) }
        }
        try b.receive(hello)
        try b.receive(Packet.make(6, 1))
        if index == 1 { try b.write(to: 1, Data([0x62])) }
        if index == 2 { try b.subscribe(.rename(7, "build"), single: true) { _ in } }
        b.pauseHeartbeat()
        b.probe(fresh: true)
        return b
    }
    defer { for link in links { link.close() } }
    try links[3].receive(Packet.make(6, 2))
    links[4].pauseHeartbeat()
    for _ in 0..<100 where started.isEmpty { try await Task.sleep(for: .milliseconds(10)) }
    #expect(started == [0])
    try links[0].receive(Packet.make(6, 2))
    for _ in 0..<30 where cancelled.isEmpty { try await Task.sleep(for: .milliseconds(5)) }
    #expect(cancelled == [0] && links.allSatisfy { $0.ready })
}

@Test @MainActor func oldKeeperAndLateWindowRepliesDoNotMaskSilence() async throws {
    var started = false
    var cancelled = false
    let bridge = Bridge(send: { _ in }, stop: {})
    defer { bridge.close() }
    bridge.onQuiet = {
        started = true
        do { try await Task.sleep(for: .seconds(10)) } catch { cancelled = true }
    }
    try bridge.receive(hello)
    try bridge.receive(Packet.make(6, 1))
    try bridge.present(9, size: portrait)
    try bridge.receive(Packet.make(3, 1))
    bridge.probe()
    try await Task.sleep(for: .milliseconds(180))
    try bridge.receive(Packet.make(2, 2, frame(Data([3]))))
    try bridge.present(9, size: unfolded)
    try await Task.sleep(for: .milliseconds(360))
    #expect(!started)
    for _ in 0..<100 where !started { try await Task.sleep(for: .milliseconds(10)) }
    #expect(started)
    try bridge.receive(Packet.make(2, 3, frame(Data([3]))))
    for _ in 0..<20 where !cancelled { try await Task.sleep(for: .milliseconds(5)) }
    #expect(cancelled && bridge.ready)
}

@Test @MainActor func hiddenComputerProbesLessOften() throws {
    var sent = [Data]()
    let bridge = Bridge(send: { sent.append($0) }, stop: {})
    bridge.interactive = false
    try bridge.receive(hello)
    try bridge.receive(Packet.make(6, 1))
    bridge.tick(now: .now + .seconds(4))
    #expect(sent == [Packet.make(5, 1)])
    bridge.tick(now: .now + .seconds(5))
    #expect(sent.last == Packet.make(5, 2))
    try bridge.receive(Packet.make(6, 2))
    bridge.interactive = true
    bridge.tick(now: .now + .seconds(1))
    #expect(sent.last == Packet.make(5, 3))
    bridge.close()
}

@Test func keyImportRejectsMalformed() {
    #expect(throws: BridgeFailure.self) { try Credential.importing("invalid") }
    #expect(throws: BridgeFailure.self) {
        try Credential.importing("-----BEGIN OPENSSH PRIVATE KEY-----\nYQ==\n-----END OPENSSH PRIVATE KEY-----")
    }
}

@Test func quoteHostPaths() throws {
    #expect(try Shell.pathForPaste("Duo's portrait.png") == "'Duo'\\''s portrait.png'")
    #expect(throws: BridgeFailure.self) { try Shell.pathForPaste("two\nlines") }
}

private let portrait = WindowSize(
    columns: 45, rows: 28, cellWidth: 23, cellHeight: 45, colors: [0xe1e1ed, 0x090912, 0xfcf4a1])
private let unfolded = WindowSize(
    columns: 116, rows: 41, cellWidth: 23, cellHeight: 45, colors: [0xe1e1ed, 0x090912, 0xfcf4a1])

@Test @MainActor func oneWindowKeepsItsOffersTogether() throws {
    var sent = [Data]()
    let b = Bridge(send: { sent.append($0) }, stop: {})
    try b.receive(hello)
    try b.present(9, size: portrait)
    let packet = try Request.present(9, portrait, claim: false).encode()
    #expect(sent.last == Packet.request(packet, id: 1, open: true))
    #expect(packet[4] == 42)
    try b.receive(Packet.make(2, 1, frame(Data([3]))))
    try b.present(9, size: unfolded, claim: true)
    #expect(sent.last == Packet.request(try Request.present(9, unfolded, claim: true).encode(), id: 1, open: false))
    try b.present(9, size: nil)
    #expect(sent.last == Packet.request(Data([5, 0, 0, 0, 42, 9, 0, 0, 0]), id: 1, open: false))
    b.close()
}

@Test @MainActor func typingOnOlderHostsKeepsTheMatchingGrid() throws {
    var sent = [Data]()
    let bridge = Bridge(send: { sent.append($0) }, stop: {})
    try bridge.receive(hello)
    try bridge.present(9, size: portrait)
    try bridge.receive(Packet.make(3, 1))
    let initial = sent.count
    for _ in 0..<90 {
        try bridge.claim(9, size: portrait, visibleColumns: portrait.columns, visibleRows: portrait.rows)
    }
    #expect(sent.count == initial)
    try bridge.claim(9, size: portrait, visibleColumns: unfolded.columns, visibleRows: portrait.rows)
    try bridge.claim(9, size: portrait, visibleColumns: portrait.columns, visibleRows: unfolded.rows)
    #expect(sent.count == initial + 2)
    let retinted = WindowSize(
        columns: portrait.columns, rows: portrait.rows, cellWidth: portrait.cellWidth,
        cellHeight: portrait.cellHeight, colors: [0xffffff, 0x101010, 0xeeddcc])
    try bridge.claim(9, size: retinted, visibleColumns: portrait.columns, visibleRows: portrait.rows)
    #expect(sent.count == initial + 3)
    try bridge.present(9, size: nil)
    try bridge.claim(9, size: retinted, visibleColumns: portrait.columns, visibleRows: portrait.rows)
    #expect(sent.count == initial + 4)
    bridge.close()
}

@Test @MainActor func windowPriorityCanChangeWithoutAGridChange() throws {
    var sent = [Data]()
    let bridge = Bridge(send: { sent.append($0) }, stop: {})
    try bridge.receive(hello)
    try bridge.present(9, size: portrait)
    try bridge.receive(Packet.make(2, 1, frame(Data([3]))))
    try bridge.claim(9, size: portrait, visibleColumns: portrait.columns, visibleRows: portrait.rows)
    #expect(sent.last == Packet.request(try Request.present(9, portrait, claim: true).encode(), id: 1, open: false))
    bridge.close()
}

@Test @MainActor func olderBridgeDeclinesJustTheWindowStream() throws {
    var sent = [Data]()
    let b = Bridge(send: { sent.append($0) }, stop: {})
    try b.receive(hello)
    try b.present(9, size: portrait)
    try b.present(9, size: unfolded)
    try b.write(to: 9, Data([65]))
    try b.receive(Packet.make(3, 1))
    #expect(sent.last == Packet.request(try unfolded.resize(9).encode(), id: 3, open: true))
    #expect(b.ready && b.unacknowledgedWrites == 1)
    try b.receive(Packet.make(2, 2, frame(Data([3]))))
    #expect(b.unacknowledgedWrites == 0)
    let count = sent.count
    try b.present(9, size: nil)
    #expect(sent.count == count)
    b.close()
}

@Test func rejectsImpossibleScreenCoordinates() {
    #expect(throws: BridgeFailure.malformed) { try Reply.decode(Data([12]) + Data(little: UInt64.max)) }
    #expect(throws: BridgeFailure.malformed) { try Reply.decode(Data([19]) + Data(repeating: 255, count: 20)) }
    var w = Writer()
    w.tag(11)
    w.u64(10)
    w.u64(20)
    w.u64(40)
    w.blob(Data())
    #expect(throws: BridgeFailure.malformed) { try Reply.decode(w.data) }
}

@Test @MainActor func handshakeSilenceIsRecoverable() throws {
    var stopped = 0
    let bridge = Bridge(send: { _ in }, stop: { stopped += 1 })
    bridge.tick(now: .now + .seconds(13))
    #expect(throws: BridgeFailure.timeout) { try bridge.receive(hello) }
    #expect(stopped == 1 && !bridge.ready)
}

@Test @MainActor func pauseWhileWaitingForGreeting() throws {
    var sent = [Data]()
    let b = Bridge(send: { sent.append($0) }, stop: {})
    b.pauseHeartbeat()
    try b.receive(hello)
    b.tick(now: .now + .seconds(90))
    #expect(b.ready && sent.isEmpty)
    b.probe(fresh: true)
    #expect(sent == [Packet.make(5, 1)])
    b.tick(now: .now + .seconds(4))
    #expect(!b.ready)

    let second = Bridge(send: { sent.append($0) }, stop: {})
    second.pauseHeartbeat()
    second.probe(fresh: true)
    try second.receive(hello)
    #expect(second.ready && sent.count == 2)
    second.tick(now: .now + .seconds(4))
    #expect(!second.ready)
}

@Test @MainActor func onlyFreshPongResumesInput() throws {
    var pulses: [Double] = []
    let b = Bridge(send: { _ in }, stop: {})
    b.onLatency = { pulses.append($0) }
    try b.receive(hello)
    b.probe(fresh: true)
    try b.receive(Packet.make(6, 1))
    #expect(pulses.isEmpty)
    try b.receive(Packet.make(6, 2))
    #expect(pulses.count == 1)
    b.close()
}

@Test func alternateCannotChangeIdentity() async {
    let first = Endpoint(host: "127.0.0.1", user: "a", fingerprints: ["trusted"])
    let wrong = Endpoint(host: "127.0.0.2", user: "b", fingerprints: ["unrelated"])
    await #expect(throws: BridgeFailure.self) {
        try await SSHSession.connect(routes: [first, wrong], using: .password(""))
    }
}

@Test func proxyHeaderAndCoalescedBanner() throws {
    let endpoint = Endpoint(host: "[::1]", user: "user")
    let proxy = NetworkProxy(kind: .https, host: "proxy.example", port: 443, username: "ü", password: "demo")
    var handshake = try ProxyHandshake(proxy, to: endpoint)
    let header = String(decoding: handshake.preface, as: UTF8.self)
    #expect(header.hasPrefix("CONNECT [::1]:22 HTTP/1.1\r\n"))
    #expect(header.contains("Proxy-Authorization: Basic "))
    let message = Data("HTTP/1.1 200 OK\r\nProxy-Agent: Test\r\n\r\n".utf8)
    let banner = Data("SSH-2.0-test\r\n".utf8)
    for byte in message.dropLast() {
        _ = try handshake.receive(Data([byte]))
        #expect(!handshake.ready)
    }
    let after = try handshake.receive(Data(message.suffix(1)) + banner)
    #expect(handshake.ready && after.remainder == banner)
    handshake = try ProxyHandshake(proxy, to: endpoint)
    #expect(throws: BridgeFailure.self) { try handshake.receive(Data("HTTP/1.1 407 Unauthorized\r\n\r\n".utf8)) }
    handshake = try ProxyHandshake(proxy, to: endpoint)
    #expect(throws: BridgeFailure.overflow) { try handshake.receive(Data(repeating: 32, count: 20_000)) }
    #expect(!Endpoint(host: "server\r\n", user: "a").valid)
    #expect(!Endpoint(host: "malformed:22", user: "a").valid)
}

@Test func socksNegotiation() throws {
    let proxy = NetworkProxy(kind: .socks5, host: "proxy.example", username: "user", password: "demo")
    let target = Endpoint(host: "192.0.2.10", port: 2222, user: "ü")
    var handshake = try ProxyHandshake(proxy, to: target)
    #expect(handshake.preface == Data([5, 1, 2]))
    #expect(try handshake.receive(Data([5])).reply == nil)
    #expect(try handshake.receive(Data([2])).reply == Data([1, 4]) + Data("user".utf8) + Data([4]) + Data("demo".utf8))
    #expect(try handshake.receive(Data([1, 0])).reply == Data([5, 1, 0, 1, 192, 0, 2, 10, 8, 174]))
    #expect(try handshake.receive(Data([5, 0, 0, 3, 3, 97, 98, 99, 0])).remainder.isEmpty)
    #expect(!handshake.ready)
    #expect(try handshake.receive(Data([12, 83, 83, 72])).remainder == Data("SSH".utf8))
    #expect(handshake.ready)
    handshake = try ProxyHandshake(proxy, to: target)
    #expect(throws: BridgeFailure.self) { try handshake.receive(Data([5, 0])) }
}

@Test @MainActor func aScrollReceiptCannotBlockRecoveryOrConsumeKeyboardGrace() async throws {
    let b = Bridge(send: { _ in }, stop: {})
    defer { b.close() }
    var starts = 0
    b.hasStandby = { true }
    b.onQuiet = { starts += 1 }
    try b.receive(hello + Packet.make(6, 1))
    b.probe()
    try b.write(to: 1, Data([27]), wheel: true)
    #expect(b.unacknowledgedWrites == 1 && !b.hasPendingKeys && !b.allowsUpgrade)
    for _ in 0..<100 where starts == 0 { try await Task.sleep(for: .milliseconds(5)) }
    #expect(starts == 1 && b.ready)
    try b.write(to: 1, Data([13]))
    #expect(b.hasPendingKeys)
    try b.receive(Packet.make(2, 1, frame(Data([3]))))
    #expect(b.hasPendingKeys)
    try b.receive(Packet.make(2, 1, frame(Data([3]))))
    #expect(!b.hasPendingKeys)
}

@Test @MainActor func promotionWaitsUntilTheLastKeyAndCommandFinish() throws {
    let b = Bridge(send: { _ in }, stop: {})
    #expect(!b.allowsUpgrade)
    try b.receive(hello + Packet.make(6, 1))
    try b.subscribe(.sidebar) { _ in }
    try b.subscribe(.attach(7)) { _ in }
    #expect(b.allowsUpgrade)
    let command = try b.subscribe(.programs, single: true) { _ in }
    #expect(!b.allowsUpgrade)
    b.discard(command)
    #expect(b.allowsUpgrade)
    try b.write(to: 7, Data([42]))
    #expect(!b.allowsUpgrade)
    try b.receive(Packet.make(2, 4, frame(Data([3]))))
    #expect(!b.allowsUpgrade)
    #expect(b.allowsUpgrade(at: .now + .seconds(1)))
    b.pauseHeartbeat()
    #expect(!b.allowsUpgrade(at: .now + .seconds(1)))
    b.close()
}

@Test @MainActor func returningDirectNeedsTheSameWorkspaceAndAFinishedGrid() throws {
    let b = Bridge(send: { _ in }, stop: {})
    let proof = try Greeting(hello)
    try b.receive(hello, device: proof.device, keeper: proof.keeper) { _ in
        try b.prepareInitialReads(7, alreadySent: true, checking: true)
    }
    var list = Writer()
    list.tag(13, 1, 0, 7, 0, 0, 0, 8)
    try b.receive(Packet.make(2, 1, frame(list.data)))
    let attach = frame(Data([8, 24, 0, 80, 0, 2, 0, 0, 0, 0, 0, 0, 0]))
    let text = frame(Data([6, 2, 0, 0, 0, 97, 98]))
    try b.receive(Packet.make(2, 2, attach + text.dropLast()))
    #expect(!b.upgradeReady)
    try b.receive(Packet.make(2, 2, text.suffix(1)))
    #expect(!b.upgradeReady)
    try b.receive(Packet.make(6, 1))
    #expect(b.upgradeReady)
    var replies = [Reply]()
    try b.subscribe(.sidebar) { _ in }
    try b.subscribe(.attach(7)) { if let r = try? $0.get() { replies.append(r) } }
    try b.deliverInitialReads()
    #expect(replies == [.attached(80, 24, 2), .output(Data([97, 98]))])
    b.close()
}

/// With no terminal in sight there is no screen to wait for: the answer to
/// a ping is enough, and the owner's own subscriptions are the first.
@Test @MainActor func returningDirectWithoutATerminalNeedsAnAnswerAlone() throws {
    var sent = Data()
    let b = Bridge(send: { sent.append($0) }, stop: {})
    let proof = try Greeting(hello)
    try b.receive(hello, device: proof.device, keeper: proof.keeper)
    #expect(!b.answered)
    try b.receive(Packet.make(6, 1))
    #expect(b.answered && !b.upgradeReady)
    try b.deliverInitialReads()
    sent = Data()
    try b.subscribe(.sidebar) { _ in }
    let first = try Packet.request(Request.sidebar.encode(), id: 1, open: true)
    #expect(sent == first)
    b.close()
    #expect(!b.answered)
}

@Test @MainActor func promotionRejectsAClosedOrDifferentTerminal() throws {
    for wrong in [true, false] {
        let b = Bridge(send: { _ in }, stop: {})
        try b.receive(hello + Packet.make(6, 1))
        try b.prepareInitialReads(7, alreadySent: true, checking: true)
        var list = Writer()
        list.tag(13, 1, 0, 8, 0, 0, 0, 9)
        let packet = wrong ? Packet.make(2, 1, frame(list.data)) : Packet.make(3, 2)
        #expect(throws: BridgeFailure.self) { try b.receive(packet) }
        #expect(!b.upgradeReady)
        b.close()
    }
}

@Test func historyNeverEncodesApprovalAndRejectsAmbiguousRevisionMenus() async throws {
    let stamp = Data(repeating: 8, count: 32)
    var call = try GitReview(3, folder: "/folder", greeting: Greeting(hello))
    call.source = .revision(stamp)
    call.selection = Data(repeating: 4, count: 32)
    var one = Writer()
    call.encode(into: &one)
    call.digest = Data(repeating: 1, count: 32)
    var two = Writer()
    call.encode(into: &two)
    #expect(one.data == two.data && one.data.count <= 128)
    // A picture's side follows the chosen file, in a revision as in the folder.
    for source in [GitReview.Source.revision(stamp), .working] {
        (call.source, call.picture) = (source, nil)
        call.digest = nil
        var plain = Writer()
        call.encode(into: &plain)
        for after in [false, true] {
            call.picture = after
            var asked = Writer()
            call.encode(into: &asked)
            #expect(asked.data == plain.data + Data([2, 0, 0, 0, 0x50, after ? 1 : 0]))
        }
    }
    call.picture = nil
    var menu = Writer()
    menu.tag(4, 0, 2)
    for _ in 0..<2 {
        menu.blob(stamp)
        menu.string("Same name")
        menu.string("A person")
        menu.string("1abcdef02")
    }
    call.source = .history
    let request = call
    let duplicate = menu.data
    await #expect(throws: BridgeFailure.malformed) { try await request.catalog(duplicate) }
    var oversized = Writer()
    oversized.tag(4, 201, 0)
    let tooMany = oversized.data
    await #expect(throws: BridgeFailure.self) { try await request.catalog(tooMany) }
    await #expect(throws: BridgeFailure.self) { try await request.catalog(Data([4, 0, 0, 0, 0, 0, 0, 0, 0, 1])) }
}

@Test func workspaceNamesAreValidOnBothSidesAndRepliesAreBounded() async throws {
    #expect(WorkspaceProject.slug("  Plan / Bug + #18 🎉  ") == "plan-bug-18")
    #expect(WorkspaceProject.slug("Yeni özelliği yaz") == "yeni-özelliği-yaz")
    #expect(WorkspaceProject.slug(String(repeating: "東京", count: 100)).utf8.count <= 64)
    var call = try WorkspaceRequest(7, folder: "/work", greeting: Greeting(hello))
    let key = Data(repeating: 1, count: 32)
    let base = Data(repeating: 2, count: 32)
    var wire = Writer()
    wire.tag(1)
    wire.string("Orbit")
    wire.string("/home/Moonship Workspaces/orbit-4")
    wire.u32(2)
    for (i, path) in ["/home/Orbit", "/home/Orbit/Tools"].enumerated() {
        wire.blob(i == 0 ? key : Data(repeating: 4, count: 32))
        wire.string(path)
        wire.string(i == 0 ? "main" : "work")
        wire.string(String(repeating: "a", count: 40))
        wire.u32(i == 0 ? 3 : 0)
    }
    wire.u32(3)
    for (i, row) in [("work", "Current branch"), ("origin/main", "Default branch"), ("ms/plan", "")].enumerated() {
        wire.blob(i == 0 ? base : Data(repeating: UInt8(20 + i), count: 32))
        wire.string(row.0)
        wire.string(row.1)
        wire.string("01abcdef0")
    }
    wire.u32(1)
    wire.string("codex")
    let project = try await call.project(wire.data)
    #expect(project.agents == [.codex])
    #expect(project.bases.map(\.current) == [true, false, false] && project.bases.map(\.main) == [false, true, false])
    #expect(WorkspaceNames([], root: "/home/Orbit", project: project).problem("Plan", sharing: false) == .conflict)
    #expect(WorkspaceNames([], root: "/home/Orbit", project: project).problem("Plan", sharing: true) == nil)
    #expect(WorkspaceNames([], root: "/home/Orbit", project: project).suggestion("Plan") == "Plan 2")
    #expect(project.shortPath("/home/Orbit") == "~/Orbit")
    #expect(project.owner(of: "/home/Orbit/Tools/notes")?.branch == "work")
    #expect(project.owner(of: "/home/Orbital") == nil)
    let bytes = wire.data
    let listing = call
    await #expect(throws: BridgeFailure.self) { try await listing.project(bytes + Data([0])) }
    await #expect(throws: BridgeFailure.self) { try await listing.project(bytes.dropLast()) }
    call.selection = .create(base, "..", nil)
    #expect(throws: WorkspaceIssue.invalid) { try Request.workspace(call).encode() }
    call.selection = .existing(key, .codex)
    let request = try Request.workspace(call).encode()
    #expect(request[4] == 46)
    #expect(!request.contains(Data("Orbit".utf8)))
    var response = Writer()
    response.tag(2, 99)
    guard case .opened(let id) = try call.result(response.data) else { throw BridgeFailure.malformed }
    #expect(id == 99)
    #expect(throws: WorkspaceIssue.check) { try call.result(response.data + Data([1])) }
    #expect(throws: WorkspaceIssue.check) { try listing.result(response.data) }
}

@Test @MainActor func workspaceInterruptedStartDoesNotReplayOrCloseTheTerminal() async throws {
    var writes = [Data]()
    let client = Bridge(send: { writes.append($0) }, stop: {})
    let proof = try Greeting(hello)
    try client.receive(hello, device: proof.device, keeper: proof.keeper) { _ in }
    let sub = try client.subscribe(.sidebar) { _ in }
    var call = try WorkspaceRequest(5, folder: "/home", greeting: proof)
    call.selection = .existing(Data(repeating: 3, count: 32), nil)
    let before = writes.count
    defer { client.close() }
    var received: BridgeFailure?
    let stream = try client.subscribe(.workspace(call), single: true) { result in
        if case .failure(let error) = result { received = error as? BridgeFailure }
    }
    #expect(stream != sub)
    try client.receive(Packet.make(3, stream))
    #expect(received == .ended)
    #expect(client.ready && writes.count == before + 1)
}

@Test @MainActor func stalledWheelWriterDoesNotOutliveItsReceiptsOnAHealthyLink() throws {
    var sent = [Data]()
    var complaints = 0
    let b = Bridge(send: { sent.append($0) }, stop: {})
    b.onWriteFailure = { _, _ in complaints += 1 }
    try b.receive(hello)
    let viewer = try b.subscribe(.attach(2)) { _ in }
    try b.receive(Packet.make(2, viewer, frame(Data([8, 24, 0, 80, 0] + [UInt8](repeating: 0, count: 8)))))
    for _ in 0..<32 { try b.write(to: 2, Data([65]), wheel: true) }
    #expect(b.unacknowledgedWrites == 32)
    let writer: UInt32 = 2
    try b.receive(Packet.make(6, 1))
    b.tick(now: .now + .seconds(4))
    #expect(b.ready && b.unacknowledgedWrites == 0 && complaints == 0)
    #expect(sent.contains(Packet.make(3, writer)))
    #expect(!sent.contains(Packet.make(3, viewer)))
    try b.write(to: 2, Data([66]), wheel: true)
    // A crossed receipt on the discarded stream must not acknowledge a new key.
    try b.receive(Packet.make(2, writer, frame(Data([3]))) + Packet.make(3, writer))
    #expect(b.unacknowledgedWrites == 1)
    try b.receive(Packet.make(2, writer + 1, frame(Data([3]))))
    #expect(b.unacknowledgedWrites == 0 && complaints == 0)
    #expect(sent.count(where: { $0.first == 1 }) == 3)
}

@Test @MainActor func silentWriterPreservesOtherStreamsAndWarnsOnlyOncePerAffectedPane() throws {
    var sent = [Data]()
    var warnings = [Set<TerminalID>]()
    let b = Bridge(send: { sent.append($0) }, stop: {})
    b.onWriteFailure = { affected, error in
        #expect(error as? BridgeFailure == .timeout)
        warnings.append(affected)
    }
    try b.receive(hello)
    try b.write(to: 1, Data([65]))
    try b.write(to: 2, Data([66]))
    try b.write(to: 2, Data([13]))
    try b.write(to: 3, Data([99]), wheel: true)
    try b.receive(Packet.make(2, 1, frame(Data([3]))) + Packet.make(6, 1))
    b.tick(now: .now + .seconds(4))
    #expect(b.ready && b.hasPendingKeys && warnings.isEmpty)
    try b.receive(Packet.make(6, 2))
    b.tick(now: .now + .seconds(9))
    #expect(warnings == [[2]])
    #expect(b.ready && !b.hasPendingKeys && b.unacknowledgedWrites == 0)
    try b.receive(Packet.make(2, 1, frame(Data([3]))) + Packet.make(3, 1))
    #expect(sent.count(where: { $0.first == 1 || $0.first == 2 }) == 4)
    b.close()
    #expect(warnings == [[2]])
}

@Test @MainActor func inputGraceSurvivesSuspensionAndAStalePong() throws {
    var sent = [Data]()
    let b = Bridge(send: { sent.append($0) }, stop: {})
    try b.receive(hello)
    try b.write(to: 1, Data([13]))
    b.pauseHeartbeat()
    b.tick(now: .now + .seconds(300))
    #expect(b.ready && b.unacknowledgedWrites == 1)
    b.probe(fresh: true)
    try b.receive(Packet.make(6, 1))
    b.tick(now: .now + .seconds(3))
    #expect(b.ready && b.unacknowledgedWrites == 1)
    try b.receive(Packet.make(6, 2) + Packet.make(2, 1, frame(Data([3]))))
    #expect(b.unacknowledgedWrites == 0 && sent.count == 3)
}

@Test @MainActor func healthyReceiptsExtendTheClockAndNewKeysGetTheirOwnGrace() throws {
    var warnings = 0
    var stalled = [Bool]()
    let b = Bridge(send: { _ in }, stop: {})
    b.onWriteFailure = { _, _ in warnings += 1 }
    b.onReceiptTimeout = { stalled.append($0) }
    try b.receive(hello)
    try b.write(to: 4, Data([1]), wheel: true)
    try b.write(to: 5, Data([2]), wheel: true)
    try b.receive(Packet.make(6, 1) + Packet.make(2, 1, frame(Data([3]))))
    // The last pong predates the newest ordered receipt.
    b.tick(now: .now + .seconds(4))
    #expect(b.ready && b.unacknowledgedWrites == 1)
    try b.write(to: 6, Data([13]))
    try b.receive(Packet.make(6, 2))
    b.tick(now: .now + .seconds(4))
    #expect(b.ready && b.unacknowledgedWrites == 2 && stalled.isEmpty)
    try b.receive(Packet.make(2, 1, frame(Data([3])) + frame(Data([3]))) + Packet.make(6, 3))
    b.tick(now: .now + .seconds(120))
    #expect(b.ready && b.unacknowledgedWrites == 0 && warnings == 0 && stalled.isEmpty)
}

@Test @MainActor func aMissingPongLeavesTheWholePathInChargeOfRecovery() throws {
    let b = Bridge(send: { _ in }, stop: {})
    var alerts = 0
    var stalled = 0
    b.onWriteFailure = { _, _ in alerts += 1 }
    b.onReceiptTimeout = { _ in stalled += 1 }
    try b.receive(hello)
    try b.write(to: 4, Data([13]))
    b.tick(now: .now + .seconds(7))
    #expect(!b.ready && alerts == 1 && stalled == 0)
}

@Test @MainActor func missingFirstListCannotBeHiddenByAHealthyLivePanelOrPongs() throws {
    var sent = [Data]()
    let b = Bridge(send: { sent.append($0) }, stop: {})
    var failed = [BridgeFailure]()
    var updates = 0
    try b.receive(hello)
    let first = try b.subscribe(.sidebar) {
        if case .failure(let error) = $0, let fault = error as? BridgeFailure { failed.append(fault) }
    }
    let viewer = try b.subscribe(.attach(7)) { _ in }
    try b.receive(Packet.make(2, viewer, frame(Data([8, 24, 0, 80, 0] + [UInt8](repeating: 0, count: 8)))))
    var list = Writer()
    list.tag(13, 1, 0, 7, 0, 0, 0, 8)
    try b.receive(Packet.make(2, first, frame(list.data).prefix(5)))
    try b.receive(Packet.make(6, 1))
    b.tick(now: .now + .seconds(5))
    #expect(failed == [.timeout])
    #expect(b.ready && sent.contains(Packet.make(3, first)))
    #expect(!sent.contains(Packet.make(3, viewer)))
    let next = try b.subscribe(.sidebar) {
        if case .success(.sidebar) = $0 { updates += 1 }
        if case .failure(let error) = $0, let fault = error as? BridgeFailure { failed.append(fault) }
    }
    try b.receive(Packet.make(2, first, frame(list.data).dropFirst(5)))
    try b.receive(Packet.make(2, next, frame(list.data)))
    try b.receive(Packet.make(6, 2))
    b.tick(now: .now + .seconds(300))
    #expect(b.ready && updates == 1 && failed == [.timeout])
    #expect(!sent.contains(Packet.make(3, next)))
}

@Test @MainActor func partialLiveFramesCannotLeaveAnAlreadyOpenScreenFrozen() throws {
    let b = Bridge(send: { _ in }, stop: {})
    try b.receive(hello)
    var failures = [BridgeFailure]()
    let callback: Bridge.Callback = {
        if case .failure(let error) = $0, let fault = error as? BridgeFailure { failures.append(fault) }
    }
    var list = Writer()
    list.tag(13, 1, 0, 7, 0, 0, 0, 8)
    let panel = try b.subscribe(.attach(7), callback)
    let sidebar = try b.subscribe(.sidebar, callback)
    let grid = frame(Data([8, 24, 0, 80, 0] + [UInt8](repeating: 0, count: 8)))
    let text = frame(Data([6, 2, 0, 0, 0, 97, 98]))
    try b.receive(Packet.make(2, panel, grid + text.prefix(1)))
    try b.receive(Packet.make(2, sidebar, frame(list.data) + frame(list.data).prefix(2)))
    try b.receive(Packet.make(6, 1))
    b.tick(now: .now + .seconds(6))
    #expect(b.ready && failures == [.timeout, .timeout])
}

@Test @MainActor func aLostListRetriesWithoutInterruptingASiblingOrPendingInput() throws {
    var sent = [Data]()
    var repaired = 0
    var failures = 0
    var updates = 0
    let b = Bridge(send: { sent.append($0) }, stop: {})
    try b.receive(hello)
    try b.watchSidebar(
        onRetry: { repaired += 1 },
        {
            switch $0 {
            case .success(.sidebar): updates += 1
            case .failure: failures += 1
            default: break
            }
        })
    let other = try b.subscribe(.attach(7)) { if case .failure = $0 { failures += 1 } }
    try b.receive(Packet.make(2, other, frame(Data([8, 24, 0, 80, 0] + [UInt8](repeating: 0, count: 8)))))
    try b.write(to: 7, Data([13]))
    try b.receive(Packet.make(6, 1))
    b.tick(now: .now + .seconds(4))
    #expect(b.ready && b.unacknowledgedWrites == 1 && failures == 0 && repaired == 1)
    var list = Writer()
    list.tag(13, 1, 0, 7, 0, 0, 0, 8)
    try b.receive(Packet.make(2, 1, frame(list.data)) + Packet.make(2, 4, frame(list.data)))
    #expect(updates == 1 && b.hasPendingKeys)
    try b.receive(Packet.make(2, 3, frame(Data([3]))))
    #expect(!b.hasPendingKeys && b.ready)
    #expect(!sent.contains(Packet.make(3, other)))
    try b.receive(Packet.make(3, 4) + Packet.make(3, 5) + Packet.make(3, 6))
    #expect(failures == 1 && repaired == 2)
    #expect(sent.count(where: { $0.first == 1 }) == 5)
}

@Test @MainActor func aClosedTransportCannotStartAnotherListRead() throws {
    var sent = [Data]()
    var retries = 0
    var failures = 0
    let b = Bridge(send: { sent.append($0) }, stop: {})
    try b.receive(hello)
    try b.watchSidebar(onRetry: { retries += 1 }, { if case .failure = $0 { failures += 1 } })
    b.close()
    #expect(retries == 0 && failures == 1 && sent.count == 2)
}

@Test @MainActor func terminalActivityChecksAnAvailablePathWithoutExtraIdlePolling() throws {
    let b = Bridge(send: { _ in }, stop: {})
    b.hasStandby = { true }
    try b.receive(hello + Packet.make(6, 1))
    #expect(b.heartbeatInterval(at: .now) == .milliseconds(500))
    let sidebar = try b.subscribe(.sidebar) { _ in }
    var list = Writer()
    list.tag(13, 1, 0, 7, 0, 0, 0, 8)
    try b.receive(Packet.make(2, sidebar, frame(list.data)))
    #expect(b.heartbeatInterval(at: .now) == .milliseconds(500))
    let id = try b.subscribe(.attach(7)) { _ in }
    try b.receive(Packet.make(2, id, frame(Data([8, 24, 0, 80, 0] + [UInt8](repeating: 0, count: 8)))))
    #expect(b.heartbeatInterval(at: .now) == .milliseconds(160))
    #expect(b.heartbeatInterval(at: .now + .seconds(2)) == .milliseconds(500))
    b.conserving = true
    #expect(b.heartbeatInterval(at: .now) == .milliseconds(500))
    b.conserving = false
    b.interactive = false
    #expect(b.heartbeatInterval(at: .now) == .seconds(1))
    b.interactive = true
    b.hasStandby = { false }
    #expect(b.heartbeatInterval(at: .now) == .seconds(1))
    b.hasStandby = { true }
    b.pauseHeartbeat()
    #expect(b.heartbeatInterval(at: .now) == .seconds(1))
}

@Test @MainActor func highLatencyPathsStillHaveTimeToRecoverBeforeTestingAlternatives() {
    for rtt in [20, 50, 80, 130, 205, 280, 390] {
        let normal = Bridge.quietDelay(roundTrip: .milliseconds(rtt), standby: true)
        let hot = Bridge.quietDelay(roundTrip: .milliseconds(rtt), standby: true, active: true)
        #expect(hot! >= .milliseconds(2 * rtt))
        #expect(hot! <= normal!)
    }
    #expect(Bridge.quietDelay(roundTrip: nil, standby: true, active: true) == .milliseconds(750))
    #expect(Bridge.quietDelay(roundTrip: .milliseconds(400), standby: true, active: true) == nil)
    #expect(Bridge.quietDelay(roundTrip: .milliseconds(45), active: true) == .milliseconds(500))
}

@Test func keeperFailureIsNeverAcceptedAsAGreeting() throws {
    var framer = Framer()
    _ = try framer.feed(Data("welcome MOONK".utf8))
    #expect(throws: KeeperUnavailable.self) {
        _ = try framer.feed(Data("P01".utf8) + Data([1]) + Data(repeating: 0, count: 27))
    }
    #expect(framer.hello == nil)
}
