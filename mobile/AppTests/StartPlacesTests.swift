import Foundation
import SwiftUI
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// Where new work goes, as its page shows it and as it starts there.
extension NewWorkRules {
    /// A Terminal alone, or an agent that was told nothing, is a tab of the
    /// folder chosen: a row of its own would have no name to go by.
    @Test func whatStartsWithoutWordsIsATabOfItsFolder() async throws {
        let (fleet, computer) = try await scripted([
            "list": { _ in listed() }, "open": { _ in #"{"version":1,"terminal":7}"# },
            "share": { _ in #"{"version":1,"terminal":9}"# },
        ])
        let host = computer.host
        let draft = fleet.startDraft
        host.terminals[7] = Terminal(id: 7, host: host)
        fleet.openPage(of: try item("notes", on: host), on: host)
        draft.choose(agent: "")
        #expect(StartNow(fleet).ready)
        fleet.sendNewWork()
        try await computer.until { host.selected == 7 }
        #expect(!fleet.newWork && computer.asked("open").count == 1 && computer.asked("share").isEmpty)
        #expect(host.projects.starts.isEmpty && draft.sent == nil)

        // An agent in its Terminal, with the model chosen for it.
        fleet.openPage(of: try item("notes", on: host), on: host)
        draft.choose(agent: "codex")
        fleet.sendNewWork()
        try await computer.until { host.selected == 100 }
        #expect(computer.opened == [["codex"]] && computer.asked("share").isEmpty && !fleet.newWork)

        // Words name it: that is work of its own.
        fleet.openPage(of: try item("notes", on: host), on: host)
        draft.choose(agent: "")
        draft.words = "Notes of today"
        fleet.sendNewWork()
        try await computer.until { !computer.asked("share").isEmpty }
        #expect(computer.asked("open").count == 1)
    }

    /// Two pieces of work in one folder: the tab belongs to the one whose
    /// row was pressed.
    @Test func aTabOfWorkThatSharesItsFolderIsATabOfItsOwnRow() async throws {
        let login = row("login", root: "/w/notes", folder: "/w/trees/login", branch: "login", shared: true)
        let tests = row("tests", root: "/w/notes", folder: "/w/trees/login", branch: "login", shared: true)
        let (fleet, computer) = try await scripted(["list": { _ in listed(login, tests) }])
        let host = computer.host
        host.projects.profiles = [AgentProfile(id: "codex", agent: "codex", title: "Codex")]
        fleet.openPage(at: try item("tests", on: host), on: host)
        fleet.startDraft.choose(agent: "codex")
        fleet.sendNewWork()
        try await computer.until { !computer.opened.isEmpty }
        #expect(computer.openedIn == ["tests"] && computer.asked("share").isEmpty)
    }

    /// The computer opens no Terminal there: it says why, and the page stays
    /// as it was.
    @Test func aTabThatDoesNotOpenIsSaidOnThePage() async throws {
        let (fleet, computer) = try await scripted([
            "list": { _ in listed() }, "open": { _ in "This folder is gone." },
        ])
        let draft = fleet.startDraft
        fleet.openPage(of: try item("notes", on: computer.host), on: computer.host)
        draft.choose(agent: "")
        fleet.sendNewWork()
        try await computer.until { draft.problem != nil }
        #expect(draft.problem == "This folder is gone." && fleet.newWork && draft.agent == "")
        #expect(StartNow(fleet).claim(slow: false) == .failed("This folder is gone."))
    }

    /// A project the list has by its branches alone: its own folder is taken
    /// into the list first, and the work goes there, never into a branch's.
    @Test func theProjectsFolderIsThereWithoutARowOfItsOwn() async throws {
        let branch = row("retry", root: "/w/orbit", folder: "/w/trees/retry", branch: "topic", terminals: [1])
        let own = row("orbit", root: "/w/orbit", branch: "main")
        func rows(_ rows: String...) -> String {
            #"""
            {"version":1,"workspaces":[\#(rows.joined(separator: ","))],"agents":["claude","codex"],"workspaceTasks":true,
            "taskAgents":["claude","codex"],"chatAgents":["claude"],"sharedWorkspaces":true}
            """#
        }
        let (fleet, computer) = try await scripted([
            "list": { _ in rows(branch) }, "add": { _ in rows(own, branch) },
            "share": { _ in #"{"version":1,"terminal":9}"# },
        ])
        let host = computer.host
        let draft = fleet.startDraft
        fleet.openPage(of: try item("retry", on: host), on: host)
        draft.choose(agent: "codex")
        draft.words = "Fix it"
        draft.place = .folder
        #expect(StartNow(fleet).place == .folder)
        fleet.sendNewWork()
        try await computer.until { !computer.asked("share").isEmpty }
        #expect(computer.asked("add") == [["add", "/w/orbit"]])
        #expect(computer.asked("share").first?[1] == "orbit")
    }
}

/// What the card over the field says of the places, and the rows over it.
extension NewWorkRules {
    private var turkish: Bundle {
        get throws { try #require(Bundle.main.path(forResource: "tr", ofType: "lproj").flatMap(Bundle.init(path:))) }
    }

    /// An agent of a Terminal, as its computer tells of it.
    private func agent(
        _ id: TerminalID, _ program: String = "claude", state: String = "working", on host: Computer
    ) {
        tell(id, "Retry test", program, on: host)
        host.facts[id]?.app = program
        host.facts[id]?.status = state
    }

    private func tell(_ id: TerminalID, _ title: String, _ program: String, ended: Bool = false, on host: Computer) {
        var facts = Facts(id: id)
        (facts.title, facts.program) = (title, program)
        if ended { facts.exitStatus = 0 }
        host.facts[id] = facts
    }

    @Test func eachPlaceSaysWhatHappensToTheFilesThere() throws {
        let words = Bundle(for: PlacesMarker.self)
        let turkish = try turkish
        let long = "feature/rewrite-the-retry-loop-of-the-bridge"
        for (head, changed, english, local) in [
            (.branch("main"), 3, "On main, with your 3 uncommitted files", "main’de, 3 değişen dosyanızla"),
            (.branch("main"), 1, "On main, with your 1 uncommitted file", "main’de, 1 değişen dosyanızla"),
            (.branch("topic"), 0, "On topic, in your own files", "topic’te, kendi dosyalarınızda"),
            // Not counted yet: nothing is said of it.
            (.branch("main"), nil, "On main, in your own files", "main’de, kendi dosyalarınızda"),
            (.commit("1f13b37c0"), 2, "On commit 1f13b37c0, with your 2 uncommitted files", "1f13b37c0 commit’inde, 2 değişen dosyanızla"),
            (nil, nil, "In your own files", "Kendi dosyalarınızda"),
            (.branch(long), 12, "On feature/rewrit…of-the-bridge, with your 12 uncommitted files", "feature/rewrit…of-the-bridge’de, 12 değişen dosyanızla"),
        ] as [(StartNow.Head?, Int?, String, String)] {
            #expect(PlaceWords.folder(head, changed: changed, bundle: words) == english)
            #expect(PlaceWords.folder(head, changed: changed, bundle: turkish) == local)
        }
        #expect(PlaceWords.branch(from: "main", bundle: words) == "From main, in a folder of its own")
        #expect(PlaceWords.branch(from: "main", bundle: turkish) == "main’den, kendi klasöründe")
        #expect(PlaceWords.branch(from: nil, bundle: turkish) == "Kendi klasöründe")
        #expect(PlaceWords.unnamed(from: "main", bundle: words) == "Named after your task, from main")
        #expect(PlaceWords.unnamed(from: "main", bundle: turkish) == "Adını işinizden alır, main’den başlar")
        #expect(PlaceWords.beside(long, bundle: words).words == "from " + long)
        #expect(PlaceWords.beside(long, bundle: words).ending.isEmpty)
        #expect(PlaceWords.beside(long, bundle: turkish).words == long)
        #expect(PlaceWords.beside(long, bundle: turkish).ending == "’den")
        #expect(PlaceWords.work(on: "ms/skip-idle-frames", bundle: words) == "On ms/skip-idle-frames, in the folder it already has")
        #expect(PlaceWords.work(on: "ms/skip-idle-frames", bundle: turkish) == "ms/skip-idle-frames’te, zaten olan klasöründe")
        #expect(PlaceWords.work(on: "", bundle: turkish) == "Zaten olan klasöründe")
        #expect(PlaceWords.alone("~/Notes", git: false, busy: nil, bundle: words) == "Works in ~/Notes itself. Without Git there are no branches.")
        #expect(PlaceWords.alone("~/Notes", git: true, busy: nil, bundle: turkish) == "~/Notes klasörünün kendisinde çalışır. Dal açmak için ilk commit’i yapın.")
    }

    @Test func whoIsAtWorkInAFolderIsNamedUpToTwo() throws {
        let (words, turkish) = (Bundle(for: PlacesMarker.self), try turkish)
        func one(_ name: String, waits: Bool = false) -> ListComputer.Worker { .init(name: name, waits: waits) }
        for (there, english, local) in [
            ([one("Claude Code")], "Claude Code is at work there now", "Claude Code şu an orada çalışıyor"),
            ([one("Codex", waits: true)], "Codex waits for you there", "Codex orada sizi bekliyor"),
            (
                [one("Claude Code"), one("Codex", waits: true)], "Claude Code and Codex are at work there now",
                "Claude Code ve Codex şu an orada çalışıyor"
            ),
            (
                [one("Pi", waits: true), one("Codex", waits: true)], "Pi and Codex wait for you there",
                "Pi ve Codex orada sizi bekliyor"
            ),
            ([one("Codex"), one("Codex")], "2 agents are at work there now", "Şu an orada 2 ajan çalışıyor"),
            (
                [one("A", waits: true), one("B", waits: true), one("C", waits: true)], "3 agents wait for you there",
                "3 ajan orada sizi bekliyor"
            ),
        ] {
            #expect(PlaceWords.busy(there, bundle: words) == english)
            #expect(PlaceWords.busy(there, bundle: turkish) == local)
        }
        #expect(PlaceWords.busy([]) == nil)
    }

    /// Both places are always there, the one chosen with what it does; where
    /// there is nothing to choose, one that says why.
    @Test func thePlacesAreBothInSightUnlessThereIsOne() throws {
        let (fleet, host) = try window()
        let draft = fleet.startDraft
        let orbit = try item("orbit", on: host)
        func kinds() -> [String] { StartNow(fleet).halves.map { $0.kind.rawValue + ($0.chosen ? "*" : "") } }
        fleet.openPage(of: orbit, on: host)
        draft.branches = .init(
            computer: host.id, root: orbit.root, source: orbit.id.key, bases: [branch("main"), branch("topic")],
            changed: 3, naming: .usual)
        #expect(kinds() == ["folder", "branch*"])
        #expect(StartNow(fleet).halves.map(\.says) == [.words(PlaceWords.folder(.branch("main"), changed: 3)), .branch(from: "main")])
        #expect(StartNow(fleet).halves[1].more && !StartNow(fleet).halves[0].alone)

        // The branch chosen comes back after a look at the folder.
        draft.place = .from("topic")
        draft.choose(folder: true)
        #expect(kinds() == ["folder*", "branch"] && draft.place == .folder)
        #expect(StartNow(fleet).halves[1].says == .words(PlaceWords.branch(from: "main")))
        draft.choose(folder: false)
        #expect(draft.place == .from("topic") && StartNow(fleet).halves[1].says == .branch(from: "topic"))
        // Not in another project.
        draft.choose(folder: true)
        draft.choose(try item("notes", on: host), on: host.id)
        draft.choose(orbit, on: host.id)
        draft.choose(folder: false)
        #expect(draft.place == .main)

        // On no branch the commit is named.
        let head = WorkspaceBase(id: Data([1]), name: "HEAD", short: "1f13b37c0", remote: false, current: true, main: false)
        draft.branches = .init(computer: host.id, root: orbit.root, source: orbit.id.key, bases: [head, branch("main", main: true)])
        #expect(StartNow(fleet).halves[0].says == .words(PlaceWords.folder(.commit("1f13b37c0"), changed: nil)))

        // In Git without a commit, and not in Git: the folder, and why.
        draft.branches = .init(computer: host.id, root: orbit.root, source: orbit.id.key, bases: [])
        #expect(kinds() == ["folder*"] && StartNow(fleet).halves[0].alone)
        #expect(StartNow(fleet).halves[0].says == .words(PlaceWords.alone("/w/orbit", git: true, busy: nil)))
        fleet.openPage(of: try item("notes", on: host), on: host)
        #expect(kinds() == ["folder*"])
        #expect(StartNow(fleet).halves[0].says == .words(PlaceWords.alone("/w/notes", git: false, busy: nil)))

        // A computer that keeps one row for a folder starts branches alone.
        host.projects.take(try list([row("orbit", root: "/w/orbit", branch: "main")], named: false), on: host)
        draft.branches = nil
        fleet.openPage(of: try item("orbit", on: host), on: host)
        #expect(kinds() == ["branch*"] && StartNow(fleet).halves[0].alone)
    }

    /// The folder of a work that is there already stands alone, until it is
    /// left for one of the two.
    @Test func theFolderOfAWorkStandsAloneUntilItIsLeft() throws {
        let (fleet, host) = try window()
        fleet.openPage(at: try item("retry", on: host), on: host)
        let half = try #require(StartNow(fleet).halves.first)
        #expect(StartNow(fleet).halves.count == 1 && half.kind == .work && half.title == "retry" && half.chosen)
        #expect(half.says == .words(PlaceWords.work(on: "topic")))
        fleet.startDraft.place = nil
        #expect(StartNow(fleet).halves.map(\.kind) == [.folder, .branch])
    }

    /// Whoever works in the project's own folder is said there: of every row
    /// that uses it, with who helps them and who is on the way; never one of
    /// another folder, and nobody is kept from starting.
    @Test func whoIsAtWorkInTheFolderIsSaidThere() throws {
        let (fleet, host) = try window()
        host.layout.rows = [1, 2, 3, 4].map { .terminal($0) }
        host.projects.take(
            try list([
                row("orbit", root: "/w/orbit", branch: "main", shared: true, terminals: [1, 2]),
                row("measure", root: "/w/orbit", branch: "main", shared: true, terminals: [3]),
                row("retry", root: "/w/orbit", folder: "/w/trees/retry", branch: "topic", terminals: [4]),
            ]), on: host)
        fleet.openPage(of: try item("orbit", on: host), on: host)
        func says() -> StartHalf.Says? { StartNow(fleet).halves.first?.says }
        agent(4, on: host)
        agent(1, state: "idle", on: host)
        #expect(says() == .words(PlaceWords.folder(.branch("main"), changed: nil)) && !StartNow(fleet).busy)
        agent(3, on: host)
        #expect(says() == .busy(PlaceWords.busy([.init(name: "Claude Code", waits: false)])!) && StartNow(fleet).busy)
        agent(2, "codex", state: "blocked", on: host)
        #expect(
            says()
                == .busy(
                    PlaceWords.busy([.init(name: "Codex", waits: true), .init(name: "Claude Code", waits: false)])!))
        #expect(StartNow(fleet).sharesFolder && StartNow(fleet).halves.count == 2)
        // One on its way there counts too; that of a branch does not.
        host.facts = [:]
        let going = try item("orbit", on: host)
        host.projects.starts = [
            Starting(StartOrder(computer: host.id, source: going, ask: StartAsk(), agent: "codex", place: .folder, tasks: true)),
            Starting(StartOrder(computer: host.id, source: going, ask: StartAsk(), agent: "claude", place: .main, tasks: true)),
        ]
        #expect(says() == .busy(PlaceWords.busy([.init(name: "Codex", waits: false)])!))
        // The folder of a work: who works in that one.
        host.projects.starts = []
        agent(4, state: "blocked", on: host)
        fleet.openPage(at: try item("retry", on: host), on: host)
        #expect(says() == .busy(PlaceWords.busy([.init(name: "Claude Code", waits: true)])!))
    }

    /// The branch goes by the words as the computer names it: by its
    /// pattern, and past the names that are taken.
    @Test func theBranchIsNamedAsTheComputerWillNameIt() throws {
        func naming(_ json: String) throws -> BranchNaming {
            BranchNaming(settings: try JSONDecoder().decode(ChatValue.self, from: Data(json.utf8)))
        }
        #expect(try naming(#"{"branch":null,"all":{"branch":null},"defaults":{"branch":"ms/{name}"},"user":"ada"}"#) == BranchNaming(pattern: "ms/{name}", user: "ada"))
        #expect(try naming(#"{"branch":null,"all":{"branch":"work/{name}"},"defaults":{"branch":"ms/{name}"}}"#).name("Fix it") == "work/fix-it")
        #expect(try naming(#"{"branch":"{user}/{name}","all":{"branch":"work/{name}"},"user":"ada"}"#).name("Fix it") == "ada/fix-it")
        // Whose name it is only the computer finds out.
        #expect(try naming(#"{"branch":"{user}/{name}","user":""}"#).name("Fix it") == nil)
        #expect(try naming(#"{"branch":"nothing"}"#) == .usual)

        let (fleet, host) = try window()
        let orbit = try item("orbit", on: host)
        fleet.openPage(of: orbit, on: host)
        func called(_ words: String) -> String? { StartNow(fleet).branch(for: words) }
        #expect(called("Fix it") == nil, "the computer has not told how")
        let bases = [branch("main"), branch("MS/Fix-It"), branch("origin/ms/fix-it-2")]
        fleet.startDraft.branches = .init(
            computer: host.id, root: orbit.root, source: orbit.id.key, bases: bases, naming: .usual)
        #expect(called("  ") == nil && called("Add jitter to the retries so that many do not come back at once") == "ms/add-jitter-to-the-retries")
        // One that is on the computer is passed over, a remote's is not.
        #expect(called("Fix it") == "ms/fix-it-2")
        // So is the name of a work in the list.
        #expect(called("Retry") == "ms/retry-2")
    }

    /// A Terminal without a row in the list stands on its project's page, by
    /// its own name, and a press goes there.
    @Test func theOpenTerminalsAreThoseTheListHasNoRowFor() throws {
        let (fleet, host) = try window()
        host.layout.rows = [1, 2, 3, 4, 5].map { .terminal($0) }
        host.projects.take(
            try list([
                row("orbit", root: "/w/orbit", branch: "main", terminals: [1, 2, 3, 4]),
                row("retry", root: "/w/orbit", folder: "/w/trees/retry", branch: "topic", terminals: [5]),
            ]), on: host)
        for id in 1...5 as ClosedRange<TerminalID> { host.terminals[id] = Terminal(id: id, host: host) }
        tell(1, "-zsh", "zsh", on: host)
        tell(2, "npm run dev", "node", on: host)
        agent(3, state: "idle", on: host)
        tell(4, "make", "make", ended: true, on: host)
        tell(5, "zsh", "zsh", on: host)
        fleet.openPage(of: try item("retry", on: host), on: host)
        #expect(
            StartNow(fleet).open == [
                .init(id: 1, name: "zsh", ended: false), .init(id: 2, name: "npm run dev", ended: false),
                .init(id: 4, name: "make", ended: true),
            ])
        fleet.select(host, 2)
        #expect(!fleet.newWork && host.selected == 2)
    }

    /// What a plan leaves is said on the chip where it is little.
    @Test func theAgentSaysWhenItsPlanLeavesLittle() throws {
        let (fleet, host) = try window()
        fleet.openPage(of: try item("orbit", on: host), on: host)
        fleet.startDraft.choose(agent: "claude")
        func plan(_ json: String) -> String? {
            host.plans["claude"] = PlanReading(json: json)
            return StartNow(fleet).left?.words
        }
        let later = host.clockNow + 3600
        func five(_ used: Int) -> String {
            #"{"read":1,"windows":[{"kind":"five_hours","scope":"","used":\#(used),"resets":\#(later)}],"show":0}"#
        }
        #expect(plan(five(40)) == nil)
        #expect(plan(five(88)) == String(localized: "\(12)% left") && StartNow(fleet).left?.short == String(localized: "\(12)%"))
        #expect(plan(five(100)) == String(localized: "used up"))
        #expect(plan(#"{"read":1,"problem":"signed out","why":""}"#) == String(localized: "Not signed in"))
        let choices = try #require(StartChoices(StartNow(fleet)))
        #expect(choices.left == String(localized: "Not signed in") && choices.chat == true)
        // A Terminal only is no agent's: it has no plan, and no chat.
        fleet.startDraft.choose(agent: "")
        let only = try #require(StartChoices(StartNow(fleet)))
        #expect(only.left == nil && only.chat == nil && only.agent == String(localized: "Terminal Only"))
    }

    /// The page asks how a branch is named, whose commands go without the
    /// project's variables and how many files are changed, and counts again
    /// once nobody is at work there any more.
    @Test func thePageCountsTheFilesAndAgainOnceNobodyIsAtWork() async throws {
        var changed = 3
        let orbit = row("orbit", root: "/w/orbit", branch: "main", terminals: [1])
        let (fleet, computer) = try await scripted([
            "list": { _ in
                #"""
                {"version":1,"workspaces":[\#(orbit)],"agents":["claude","codex"],"workspaceTasks":true,
                "taskAgents":["claude","codex"],"sharedWorkspaces":true,"lastStart":{"profile":"claude","place":"folder"}}
                """#
            },
            "settings": { _ in
                #"{"version":1,"branch":"work/{name}","user":"ada","variables":{"KEY":"secret"},"withheldFrom":["codex"]}"#
            },
            "bases": { _ in #"{"version":1,"changed":\#(changed)}"# },
        ])
        let host = computer.host
        let source = try item("orbit", on: host)
        fleet.openPage(of: source, on: host)
        fleet.startDraft.branches = .init(
            computer: host.id, root: source.root, source: source.id.key, bases: [branch("main")])
        let close = try show(fleet)
        defer { close() }
        try await computer.until { StartNow(fleet).branches?.changed == 3 && StartNow(fleet).branches?.naming != nil }
        #expect(computer.asked("bases") == [["bases", "orbit"]] && computer.asked("settings") == [["settings", "/w/orbit"]])
        #expect(StartNow(fleet).branch(for: "Fix it") == "work/fix-it")
        let withheld = try #require(fleet.startDraft.withheld)
        #expect(withheld.computer == host.id && withheld.root == "/w/orbit" && withheld.from == ["codex"])
        #expect(StartNow(fleet).halves.first?.says == .words(PlaceWords.folder(.branch("main"), changed: 3)))
        agent(1, on: host)
        try await computer.until { StartNow(fleet).busy }
        try await Task.sleep(for: .milliseconds(100))
        changed = 5
        #expect(computer.asked("bases").count == 1)
        agent(1, state: "idle", on: host)
        try await computer.until { StartNow(fleet).branches?.changed == 5 }
    }

    /// Beside a starting branch with a long name the new one keeps its own, and
    /// a short one stands whole beside a long name. A long one is cut at its
    /// end, before the ending that says from where.
    @Test func aNewBranchKeepsItsNameBesideALongBase() throws {
        /// How much ink each column of it has.
        func ink(_ view: some View, width: CGFloat? = nil) throws -> [Int] {
            let drawn = view.font(.footnote).lineLimit(1).frame(width: width, alignment: .leading)
            let picture = try #require(
                ImageRenderer(content: drawn.background(.white).environment(\.colorScheme, .light)).cgImage)
            let (wide, high) = (picture.width, picture.height)
            var grey = [UInt8](repeating: 255, count: wide * high)
            grey.withUnsafeMutableBytes { into in
                CGContext(
                    data: into.baseAddress, width: wide, height: high, bitsPerComponent: 8, bytesPerRow: wide,
                    space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue
                )?.draw(picture, in: CGRect(x: 0, y: 0, width: wide, height: high))
            }
            return (0..<wide).map { x in (0..<high).reduce(0) { $0 + 255 - Int(grey[$1 * wide + x]) } }
        }
        /// As wide as its half of the card is on a phone.
        func line(_ name: String, from base: String) throws -> [Int] {
            try ink(NameAndBase(name: name, from: PlaceWords.beside(base), more: false), width: 150)
        }
        func isWhole(_ words: [Int], in part: ArraySlice<Int>) -> Bool {
            let (words, part) = (words.reduce(0, +), part.reduce(0, +))
            return words > 0 && abs(part - words) * 20 < words
        }
        let name = try ink(Text(verbatim: "fix-draw"))
        #expect(isWhole(name, in: try line("fix-draw", from: "release/the-new-window").prefix(name.count)))
        let main = PlaceWords.beside("main")
        let base = try ink(Text(verbatim: main.words + main.ending).foregroundStyle(Ink.secondary))
        let long = try line("draw-only-what-changed-in-the-list", from: "main")
        #expect(isWhole(base, in: long.suffix(base.count + 4)))

        // Two that differ only where they are cut look the same.
        let cut = try line("fix-draw", from: "release/the-new-window")
        #expect(try line("fix-draw", from: "release/the-new-garden-wall") == cut)
        if BranchWords.turkish(.main) { #expect(try line("fix-draw", from: "release/the-new-tree") != cut) }
    }

    /// The page in a window of its own, until the returned is called.
    func show(
        _ fleet: Fleet, size: CGSize = CGSize(width: 402, height: 700), type: DynamicTypeSize = .large
    ) throws -> () -> Void {
        let scene = try #require(UIApplication.shared.connectedScenes.lazy.compactMap { $0 as? UIWindowScene }.first)
        let window = UIWindow(windowScene: scene)
        window.rootViewController = UIHostingController(
            rootView: NavigationStack { StartPage() }.dynamicTypeSize(type)
                .environment(fleet).environment(Preferences.shared))
        window.frame = CGRect(origin: .zero, size: size)
        window.isHidden = false
        return {
            window.isHidden = true
            window.rootViewController = nil
        }
    }
}

/// The tests' own bundle has no table: its words are English.
private final class PlacesMarker {}
