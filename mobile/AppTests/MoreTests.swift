import Foundation
import MoonshipBridge
import Testing
import UIKit

@testable import Moonship

/// More: its rows and pages, how a computer stands and is connected, and
/// what the pages of pull requests, projects, usage and settings say.
@MainActor struct MoreTests {
    private func window(_ names: String...) -> (Fleet, [Computer]) {
        let fleet = Fleet(windows: ProfileWindows())
        fleet.started = true
        fleet.locked = false
        let hosts = names.map { name in
            fleet.add(Profile(name: name, endpoint: .init(host: name.lowercased() + ".invalid", user: "test")))
        }
        return (fleet, hosts)
    }

    // MARK: The place

    @Test func aRowKeepsItsPagesWhileAnotherPlaceIsInFrontAndLosesThemToAnotherRow() {
        let place = MorePlace()
        #expect(place.chosen == nil && place.column == .sidebar)
        place.open(.computers)
        let id = UUID()
        place.pages.open(.computer(id))
        place.pages.open(.computer(id))
        place.pages.open(.why(id))
        #expect(place.chosen == .computers && place.column == .detail)
        #expect(place.pages.path == [.computer(id), .why(id)])
        // Where its question is asked is under the page: that is gone back to.
        place.pages.open(.computer(id))
        #expect(place.pages.path == [.computer(id)])
        place.pages.open(.why(id))
        place.said = Said("Done")
        place.open(.settings)
        #expect(place.pages.path.isEmpty && place.said == nil)
        // A tap on the row that is open goes back to its first page.
        place.pages.open(.keys)
        place.open(.settings)
        #expect(place.pages.path.isEmpty)
    }

    @Test func thePagesOfAComputerThatWasRemovedGoWithWhatStoodOverThem() {
        let pages = MorePages()
        let (one, two) = (UUID(), UUID())
        pages.path = [.computer(one), .diagnostics, .history(two), .report]
        pages.leave(two)
        #expect(pages.path == [.computer(one), .diagnostics])
        pages.leave(UUID())
        #expect(pages.path.count == 2)
        pages.leave(one)
        #expect(pages.path.isEmpty)
    }

    @Test func whatWasWrittenOfAnAddressStaysUntilItsComputerGoes() {
        let (fleet, hosts) = window("Studio", "Luna")
        defer { fleet.shutdown() }
        let place = fleet.morePlace
        var written = hosts[0].profile
        written.name = "Atlas"
        place.open(.computers, [.computer(hosts[0].id), .address(hosts[0].id)])
        place.pages.draft = .init(computer: hosts[0].id, profile: written, port: "2222")
        // Another row is looked at, and another computer goes.
        place.open(.usage)
        place.leave(hosts[1].id)
        #expect(place.pages.draft?.profile.name == "Atlas" && place.pages.draft?.port == "2222")
        place.pull.pages = [WorkRoute(.pull, TerminalID(3), on: hosts[0])]
        place.leave(hosts[0].id)
        #expect(place.pages.draft == nil && place.pull.pages.isEmpty)
    }

    /// A pull request's pages stand on a Terminal of its workspace: closed,
    /// another takes its place, and after the last one the list is in front.
    @Test func aPullRequestStaysOpenAsLongAsItsWorkspaceHasATerminal() async throws {
        let office = try await ScriptedComputer([:])
        defer { office.stop() }
        let (host, place) = (office.host, MorePlace())
        func open(_ ids: [TerminalID]) async throws {
            host.terminals = host.terminals.filter { ids.contains($0.key) }
            for id in ids where host.terminals[id] == nil { host.terminals[id] = Terminal(id: id, host: host) }
            host.layout.rows = ids.map { .terminal($0) }
            let workspace: [String: Any] = [
                "id": ScriptedComputer.id, "root": "/shop", "project": "shop", "name": "draw-less",
                "folder": "/shop/draw-less", "branch": "topic", "terminals": ids.map { Int($0) }, "git": true,
                "deletable": true,
            ]
            let whole: [String: Any] = ["version": 1, "workspaces": ids.isEmpty ? [] : [workspace], "agents": []]
            let list = try ProjectCatalog(reading: JSONSerialization.data(withJSONObject: whole))
            try await host.projects.update(on: host) { _ in list }
        }
        /// As its page does, which reads its workspace's pull request.
        func shown(_ id: TerminalID) throws { _ = host.projects.pull(of: try #require(host.terminals[id]), on: host) }
        try await open([1, 2])
        try shown(1)
        place.open(.pulls)
        let first = WorkRoute(.pull, 1, on: host)
        place.pull.pages = [first, WorkRoute(.pullFiles, 1, on: host)]
        place.goOn(from: first, on: host)
        #expect(place.pull.pages.map(\.terminal) == [1, 1], "It is open still")
        try await open([2])
        place.goOn(from: first, on: host)
        #expect(place.pull.pages == [WorkRoute(.pull, 2, on: host), WorkRoute(.pullFiles, 2, on: host)])
        // Of several repositories, it stays the request of its own.
        let server = Data("server".utf8)
        try await open([1, 2])
        try shown(1)
        let second = WorkRoute(.pull, 1, on: host, in: server)
        place.pull.pages = [second]
        try await open([2])
        place.goOn(from: second, on: host)
        #expect(place.pull.pages == [WorkRoute(.pull, 2, on: host, in: server)])
        place.pull.pages = [WorkRoute(.pull, 2, on: host)]
        try shown(2)
        try await open([])
        place.goOn(from: WorkRoute(.pull, 2, on: host), on: host)
        #expect(place.pull.pages.isEmpty && place.chosen == .pulls && place.column == .detail)
    }

    /// The first page after the last computer was removed is not about it.
    @Test func removingAComputerInAnotherWindowKeepsThePersonInMore() {
        let (fleet, hosts) = window("Studio", "Luna")
        defer { fleet.shutdown() }
        fleet.show(hosts[0])
        fleet.openMore(.computers, .computer(hosts[0].id), .why(hosts[0].id))
        fleet.synchronize([hosts[1].profile])
        #expect(fleet.homeTab == .more && fleet.current?.id == hosts[1].id)
        #expect(fleet.morePlace.chosen == .computers && fleet.morePlace.pages.path.isEmpty)
    }

    /// The session is where it was left, and another place that opens the
    /// work shows its own list first.
    @Test func aPlaceIsAsItWasLeft() {
        let (fleet, hosts) = window("Studio")
        defer { fleet.shutdown() }
        fleet.show(hosts[0])
        #expect(fleet.homeTab == .agents && fleet.showsDetail)
        for other in [HomeTab.tasks, .more] {
            fleet.go(to: other)
            #expect(!fleet.showsDetail && fleet.column(of: .agents) == .detail, "Nothing changes out of sight")
            fleet.go(to: .agents)
            #expect(fleet.showsDetail && hosts[0].showing)
        }
        fleet.go(to: .tasks)
        fleet.go(to: .inbox)
        #expect(!fleet.showsDetail && fleet.column(of: .inbox) == .sidebar && fleet.column(of: .agents) == .detail)
        fleet.go(to: .agents)
        #expect(fleet.showsDetail)
        // The list is gone back to; a session opened from elsewhere stands there.
        fleet.compactColumn = .sidebar
        fleet.go(to: .tasks)
        #expect(fleet.column(of: .agents) == .sidebar)
        fleet.show(hosts[0])
        #expect(fleet.homeTab == .agents && fleet.showsDetail)
        // Beside either list on a wide screen, it stays as the device folds.
        fleet.resize(true)
        fleet.go(to: .inbox)
        #expect(fleet.showsDetail)
        fleet.resize(false)
        #expect(fleet.homeTab == .inbox && fleet.showsDetail)
    }

    /// The window has four places, and what the one of issues kept on the
    /// phone goes with it.
    @Test func nothingOfThePlaceOfIssuesStays() {
        let (fleet, _) = window("Studio")
        defer { fleet.shutdown() }
        let store = UserDefaults.standard
        store.set(Data([1]), forKey: "issue-words")
        store.set(Data([2]), forKey: "issues-project")
        fleet.forgetIssues()
        #expect(store.object(forKey: "issue-words") == nil && store.object(forKey: "issues-project") == nil)
        #expect(HomeTab.allCases == [.agents, .inbox, .tasks, .more])
    }

    /// Of a computer that is not reached one Connect is in sight: the page
    /// beside the list has it, and the list where that page is of another
    /// computer, of another place, or not beside it.
    @Test func aListLeavesConnectToTheWorkBesideIt() {
        let (fleet, hosts) = window("Studio", "Atlas")
        defer { fleet.shutdown() }
        fleet.show(hosts[0])
        #expect(!fleet.workConnects(hosts[0]), "The list stands alone, or the work does")
        fleet.resize(true)
        #expect(fleet.workConnects(hosts[0]) && !fleet.workConnects(hosts[1]) && !fleet.workConnects(nil))
        fleet.go(to: .inbox)
        #expect(fleet.workConnects(hosts[0]))
        fleet.go(to: .tasks)
        #expect(!fleet.workConnects(hosts[0]))
        // New work is about the computer it starts on.
        fleet.go(to: .agents)
        fleet.startDraft.computer = hosts[1].id
        fleet.newWork = true
        #expect(fleet.workConnects(hosts[1]) && !fleet.workConnects(hosts[0]))
    }

    @Test func aPageOfMoreOpensFromAnywhereWithTheOnesUnderIt() throws {
        let (fleet, hosts) = window("Studio")
        defer { fleet.shutdown() }
        fleet.homeTab = .agents
        fleet.panel = .settings
        fleet.openMore(.computers, .computer(hosts[0].id))
        #expect(fleet.homeTab == .more && fleet.panel == nil)
        #expect(fleet.morePlace.chosen == .computers && fleet.morePlace.pages.path == [.computer(hosts[0].id)])
    }

    // MARK: Connecting

    @Test func connectingFromAPageOfMoreLeavesThePersonThere() {
        let (fleet, hosts) = window("Studio", "Atlas")
        defer { fleet.shutdown() }
        fleet.show(hosts[0])
        hosts[0].state = .online
        fleet.openMore(.computers)
        for page in [MorePages(), fleet.morePlace.pages] {
            page.open(.computer(hosts[1].id))
            // Without a sign-in it cannot be dialled: that question opens over the page.
            fleet.connectHere(hosts[1])
            guard case .login(let id) = fleet.panel else {
                Issue.record("The sign-in did not open")
                return
            }
            #expect(id == hosts[1].id)
            #expect(fleet.homeTab == .more && fleet.current === hosts[0])
            fleet.panel = nil
        }
        // Signed in from there, or added from there: the place stays too.
        fleet.bring(hosts[1])
        #expect(fleet.homeTab == .more && fleet.current === hosts[0])
        // Where the agents are in front, it comes in front with its own.
        fleet.homeTab = .agents
        fleet.bring(hosts[1])
        #expect(fleet.current === hosts[1])
    }

    @Test func aComputerThatNeedsItsPersonAsksInItsOwnPage() {
        let (fleet, hosts) = window("Studio", "Atlas")
        defer { fleet.shutdown() }
        fleet.show(hosts[0])
        for state in [ConnectionState.verify("SHA256:pending"), .replaced] {
            hosts[1].state = state
            fleet.reconnect(hosts[1])
            guard case .connection(let id) = fleet.panel else {
                Issue.record("Its page did not open for \(state)")
                return
            }
            #expect(id == hosts[1].id && hosts[1].state == state)
            fleet.panel = nil
            // Its own page is in front already.
            fleet.connectHere(hosts[1])
            #expect(fleet.panel == nil && hosts[1].state == state)
        }
        #expect(Panel.connection(hosts[1].id).ownsNavigation && Panel.settings.ownsNavigation)
    }

    @Test func aPageWithItsMainActionStandsAlone() {
        let (fleet, hosts) = window("Studio")
        defer { fleet.shutdown() }
        let host = hosts[0]
        let pages = [MoreRoute.computer(host.id), .direct(host.id), .why(host.id), .address(host.id), .diagnostics]
        func acting(_ state: ConnectionState) -> [Bool] {
            host.state = state
            return pages.map { $0.acts(on: host) }
        }
        for state in [ConnectionState.idle, .stopped("Gone"), .dialing, .login] {
            #expect(acting(state) == [true, true, true, false, false], "\(state)")
        }
        #expect(!acting(.online).contains(true))
        // Its own page asks in its rows; the one of why only leads there.
        #expect(acting(.verify("SHA256:pending")) == [false, false, true, false, false])
        #expect(acting(.replaced) == [false, false, true, false, false])
        host.state = .idle
    }

    @Test func aMainActionStandsClearOfThePlacesAndOfAKeyboard() {
        #expect(Measure.action(below: 34) < 0 && Measure.action(below: 20) < 0)
        // Under an iPhone with a Home button nothing is free: it lay half under the edge.
        #expect(Measure.action(below: 0) == Measure.gap)
        #expect(Measure.action(below: 83) == Measure.gap)
        // An iPhone's keyboard, and the lower one of a Duo's cover.
        #expect(Measure.action(below: 336) == Measure.gap && Measure.action(below: 249) == Measure.gap)
    }

    // MARK: How a computer stands

    @Test func aComputersRowSaysHowItStandsAndWhatItNeeds() {
        func stand(
            _ state: ConnectionState, _ mode: ConnectionMode = .moonship, version: String? = nil, older: Bool = false
        ) -> ComputerStand {
            ComputerStand(state, mode: mode, version: version, phone: "0.33.0", older: older)
        }
        func said(_ key: String.LocalizationValue) -> String { String(localized: key) }
        let connected = said("Connected")
        #expect(stand(.online).words == connected && stand(.online).need == .nothing)
        #expect(stand(.online, version: "0.33.0").words == connected + " · Moonship 0.33.0")
        #expect(stand(.online, version: "0.30.1").words == connected + " · 0.30.1 · " + said("should be updated"))
        #expect(stand(.online, version: "0.34.0").words == connected + " · Moonship 0.34.0")
        // Before it told its version nothing is said of it; one that cannot tell is older.
        #expect(stand(.online, older: true).words == connected + " · " + said("should be updated"))
        // A computer over SSH runs no Moonship, and is never said to be an old one.
        #expect(stand(.online, .tmux, older: true).words == connected + " · tmux")
        #expect(stand(.online, .shell).words == connected + " · SSH")
        #expect(
            stand(.idle).need == .connect && stand(.stopped("no")).need == .connect
                && stand(.suspended).need == .connect)
        #expect(stand(.dialing).need == .nothing && stand(.dialing).words == said("Connecting"))
        #expect(
            stand(.login).need == .signIn && stand(.verify("k")).need == .verify && stand(.replaced).need == .review)
        #expect([.login, .verify("k"), .replaced].allSatisfy { stand($0).asks && !stand($0).on })
        // Let go by its person it is not said to be out of reach.
        #expect(stand(.idle).words == said("Not connected") && !stand(.idle).unreached && !stand(.idle).asks)
        #expect(stand(.suspended).words == said("Not connected") && stand(.suspended).unreached)
        #expect(stand(.stopped("")).words == said("Not connected") && !stand(.stopped("")).asks)
        // What stopped it is said in its own words.
        let ended = stand(.stopped("The shell ended. Open a new one to continue."))
        #expect(ended.stopped == "The shell ended" && ended.asks && ended.unreached)
        #expect(ended.words == said("Not connected") && ended.need == .connect)
        // In More's own row there is room for a word or two.
        #expect(stand(.idle).short == stand(.idle).words && stand(.login).short == stand(.login).words)
        #expect(stand(.verify("k")).words == said("Is this your computer?"))
        #expect(stand(.verify("k")).short == said("Not connected"))
        let anew = stand(.replaced)
        #expect(anew.short == said("Moonship restarted") && anew.words == anew.short)
        #expect(
            ComputerStand.symbol("Luna’s MacBook Air") == "laptopcomputer"
                && ComputerStand.symbol("Studio") == "desktopcomputer")
        #expect(ComputerVersion.older("0.29.0", than: "0.30.0") && !ComputerVersion.older("0.30.0", than: "0.30.0"))
        #expect(!ComputerVersion.older("dev", than: "0.30.0") && ComputerVersion.older("0.9.9", than: "0.10.0"))
    }

    @Test func aNewNameKeepsTheConnectionAndAnotherAddressMakesItAnew() throws {
        let host = Computer(
            Profile(name: "Studio", endpoint: .init(host: "studio.invalid", user: "test", fingerprints: ["SHA256:k"])))
        host.state = .online
        host.profile.selected = 7
        let link = host.connectionID
        var draft = host.profile
        draft.name = "Work"
        draft.automatic.toggle()
        #expect(draft.sameWay(as: host.profile))
        try host.take(draft)
        #expect(host.profile.name == "Work" && host.profile.automatic == draft.automatic)
        #expect(host.online && host.connectionID == link && host.profile.selected == 7)
        // A second address is for the next time it is not reached.
        draft.alternate = "192.0.2.4"
        try host.take(draft)
        #expect(host.online && host.connectionID == link && host.profile.alternate == "192.0.2.4")
        draft.endpoint.port = 2222
        #expect(!draft.sameWay(as: host.profile))
        try host.take(draft)
        #expect(!host.online && host.profile.endpoint.port == 2222)
        // The same computer at another address: what was open there stays known.
        #expect(host.profile.endpoint.fingerprints == ["SHA256:k"] && host.profile.selected == 7)
        // Another account has other Terminals, and another sign-in.
        host.profile.installation = Data(count: 16)
        draft.endpoint.user = "other"
        try host.take(draft)
        #expect(host.profile.selected == nil && host.profile.installation == nil && host.profile.direct == nil)
    }

    @Test func whatStoppedAComputerIsSaidBeforeWhatTheLastTryMet() {
        let host = Computer(Profile(name: "Studio", endpoint: .init(host: "studio.invalid", user: "test")))
        #expect(host.why == nil)
        host.detail = "Verify the fingerprint"
        host.state = .suspended
        #expect(host.why == "Verify the fingerprint")
        host.state = .stopped("The identity changed")
        #expect(host.why == "The identity changed")
        host.state = .stopped("")
        #expect(host.why == "Verify the fingerprint")
    }

    // MARK: Moonship Direct

    @Test func remoteLoginIsAskedForOnlyWhereItIsUsed() throws {
        let host = Computer(Profile(name: "Studio", endpoint: .init(host: "studio.invalid", user: "test")))
        #expect(host.profile.triesSSH)
        // Known by its code alone.
        host.profile.direct = try DirectAccess.sample("paired", for: host)
        #expect(!host.profile.triesSSH)
        host.profile.endpoint.fingerprints = ["SHA256:pinned"]
        #expect(host.profile.triesSSH)
        host.profile.direct?.mode = .direct
        #expect(!host.profile.triesSSH)
        host.profile.endpoint.fingerprints = []
        host.profile.direct = try DirectAccess.sample("expired", for: host)
        #expect(host.profile.triesSSH)
        host.profile.mode = .tmux
        #expect(host.profile.triesSSH)
    }

    @Test func directSaysWhetherItIsPairedLeftAsideOrOver() throws {
        let host = Computer(Profile(name: "Studio", endpoint: .init(host: "studio.invalid", user: "test")))
        #expect(DirectStand(host.profile) == .unpaired)
        for (kind, stand) in [
            ("paired", DirectStand.paired), ("ssh", .off), ("expired", .expired), ("none", .unpaired),
        ] {
            host.profile.direct = try DirectAccess.sample(kind, for: host)
            #expect(DirectStand(host.profile) == stand)
        }
        // It is another account's: not this one's pairing.
        host.profile.direct = try DirectAccess.sample("paired", for: host)
        host.profile.endpoint.user = "other"
        #expect(DirectStand(host.profile) == .unpaired)
        let words = [DirectStand.unpaired, .paired, .on, .off, .expired].map(\.words)
        #expect(Set(words).count == 5 && words.allSatisfy { !$0.isEmpty })
    }

    // MARK: Pull requests and projects

    @Test func aPullRequestSaysTheFirstThingThatHoldsIt() throws {
        func stand(_ checks: String, _ review: String = "", conflict: Bool = false) throws -> PullStand {
            let note: [String: ChatValue] = [
                "workspace": .string("w"), "number": .number(7), "state": .string("open"), "checks": .string(checks),
                "review": .string(review), "conflict": .bool(conflict),
            ]
            return PullStand(try #require(PullNote.list(.object(["pulls": .array([.object(note)])]))["w"]))
        }
        func said(_ key: String.LocalizationValue) -> String { String(localized: key) }
        #expect(try stand("failing", "changes", conflict: true).words == said("conflicts"))
        #expect(try stand("failing", "changes").words == said("checks fail"))
        #expect(try stand("running", "changes").words == said("changes asked for"))
        #expect(try stand("running", "required").words == said("checks running"))
        #expect(try stand("passing", "required").words == said("waits for a review"))
        #expect(try stand("passing", "approved").words == said("approved"))
        #expect(try stand("passing").words == said("checks passed"))
        #expect(try stand("").words.isEmpty && stand("").sign == .idle && stand("failing").sign == .failed)
    }

    @Test func aProjectThatWasNotChangedIsToldInThePhonesWords() {
        func said(_ key: String.LocalizationValue) -> String { String(localized: key) }
        #expect(ProjectWords.refusal("Close the project’s Terminals first: 3 are open.") == ProjectWords.busy(3))
        #expect(ProjectWords.refusal("Close the project’s Terminal first: 1 is open.") == ProjectWords.busy(1))
        #expect(ProjectWords.busy(1) != ProjectWords.busy(2) && ProjectWords.busy(2).contains("2"))
        #expect(
            ProjectWords.refusal("A project’s name is one line, up to 512 bytes.")
                == said("A project’s name is one line, up to 512 bytes."))
    }

    // MARK: Settings

    @Test func theKeysOfferedAreThoseTheRowCanShow() {
        let offered = KeyGroup.allCases.flatMap(\.keys)
        #expect(Set(offered).count == offered.count)
        #expect(offered.allSatisfy { StripKey.named($0.id) == $0 })
        #expect(
            Set(offered)
                == Set(
                    StripKey.common + StripKey.navigation + StripKey.controls + StripKey.characters + StripKey.functions
                ))
        // Every key the row comes with can be put back by hand.
        #expect(Set(KeyBarLayout.standard.keys).isSubset(of: offered))
    }

    @Test func keysMoveWithinASideAcrossTheHingeAndAlongAWholeRow() {
        let first = KeyBarLayout.standard
        let lines = first.lines(parted: true)
        let hinge = lines.firstIndex(of: .hinge)!
        #expect(lines.count == first.keys.count + 1 && lines.compactMap(\.key) == first.keys)
        func moved(_ from: Int, to: Int) -> [KeyBarLayout.Line] {
            var bar = first
            bar.move([from], to: to, parted: true)
            #expect(bar == bar.validated())
            return bar.lines(parted: true)
        }
        #expect(moved(0, to: 2) == [lines[1], lines[0]] + lines.dropFirst(2))
        // Past the hinge a key stands at the other side, also right beside it.
        let (last, next) = (lines[hinge - 1], lines[hinge + 1])
        #expect(moved(0, to: hinge + 2) == Array(lines[1...hinge + 1]) + [lines[0]] + lines.dropFirst(hinge + 2))
        #expect(
            moved(hinge - 1, to: hinge + 1) == Array(lines[..<(hinge - 1)]) + [.hinge, last]
                + lines.dropFirst(hinge + 1))
        #expect(moved(hinge + 1, to: hinge) == Array(lines[..<hinge]) + [next, .hinge] + lines.dropFirst(hinge + 2))
        // Let go where it stood, it stays.
        #expect(moved(1, to: 1) == lines && moved(1, to: 2) == lines)
        // Along a row that nothing parts, each side keeps as many as it had.
        var bar = first
        bar.move([0], to: first.keys.count, parted: false)
        #expect(bar.keys == first.keys.dropFirst() + [first.keys[0]])
        #expect(bar.lines(parted: true).firstIndex(of: .hinge) == hinge)
        // The only key of a side changes places with the nearest of the other.
        bar.arrange(left: [.code(1)], right: [.code(2), .code(3)])
        bar.move([0], to: 4, parted: true)
        #expect(bar.lines(parted: true) == [.key(.code(2)), .hinge, .key(.code(3)), .key(.code(1))])
    }

    @Test func aKeyIsPutInAtTheEndAndTakenOutButNeverTheLastOfAHalf() {
        var bar = KeyBarLayout.standard
        let count = bar.keys.count
        #expect(count == 26)
        bar.turn(.code(4))
        #expect(bar.keys.count == count + 1 && bar.keys.last == .code(4))
        bar.turn(.code(4))
        bar.turn(.code(1))
        #expect(bar.keys.count == count - 1 && !bar.keys.contains(.code(1)))
        for key in bar.keys { bar.remove(key) }
        #expect(bar.keys.count == 2 && bar.lines(parted: true)[1] == .hinge && !bar.canLose)
        bar.restoreKeys()
        #expect(bar == .standard)
    }

    @Test func coloursAndTypefacesGoByTheNamesPeopleKnow() throws {
        func said(_ key: String.LocalizationValue) -> String { String(localized: key) }
        #expect(Preferences.colours(Theme.light.name) == said("Light"))
        #expect(Preferences.colours(Theme.dark.name) == said("Dark"))
        #expect(Preferences.colours("System") == said("System") && Preferences.colours(Theme.oled.name) == "OLED")
        #expect(Preferences.colours("◆ Tokyo Night") == "Tokyo Night")
        let settings = Preferences(data: Data(#"{"theme":"Gone"}"#.utf8))
        #expect(settings.colours == said("Dark"))
        #expect(settings.colourChoices.count == 4)
        #expect(TypeSettings.title("CourierNewPSMT") == "Courier New" && TypeSettings.title("Menlo") == "Menlo")
        var type = TypeSettings()
        for family in TypeSettings.families {
            type.family = family
            #expect(family == "SF Mono" || type.font().familyName == TypeSettings.title(family), "\(family)")
        }
    }

    @Test func aTestsReleaseNotesNeverComeFromTheNetwork() async throws {
        let given = try #require(try ReleasePreview.given(["app", "-MoonshipTestRelease", "0.40.0"]))
        #expect(given.version == "0.40.0" && given.entries.contains(.heading("Phone")))
        #expect(given.day(locale: Locale(identifier: "en_GB")) == "20 December 2026")
        #expect(given.day(locale: Locale(identifier: "tr_TR")) == "20 Aralık 2026")
        #expect(throws: URLError.self) { try ReleasePreview.given(["-MoonshipTestRelease", "none"]) }
        #expect(try ReleasePreview.given(["app"]) == nil)
    }

    /// A break is short: what was on the page stays there.
    @Test func whatAComputerToldStaysWhileItIsReachedAnew() async throws {
        let office = try await ScriptedComputer([:])
        defer { office.stop() }
        let host = office.host
        let known = host.projects.told
        host.projects.profiles = [AgentProfile(id: "claude", agent: "claude", title: "Claude Code")]
        #expect(known.contains { $0.primary != nil })
        host.projects.disconnect()
        host.state = .suspended
        host.projects.arrange(on: host)
        #expect(host.projects.catalog == nil && host.projects.profiles == nil)
        // What stands on the list of now finds nothing in it; More has the last.
        #expect(host.projects.groups.isEmpty)
        #expect(host.projects.told == known && host.projects.known.map(\.id) == ["claude"])
        let root = try #require(known.first { $0.primary != nil }?.primary?.root)
        #expect(host.projects.tile(root: root) != nil, "Its letters stay with its name")
        // Another account's are not this one's.
        host.clearWorkspace()
        #expect(host.projects.told.isEmpty && host.projects.rows.isEmpty && host.projects.known.isEmpty)
    }

    // MARK: Usage and diagnostics

    @Test func usageTellsNotYetAskedFromNotAnswered() async throws {
        let office = try await ScriptedComputer([:])
        defer { office.stop() }
        let host = office.host
        #expect(UsageStand(host, asked: false) == .older)
        host.projects.profiles = [AgentProfile(id: "claude", agent: "claude", title: "Claude Code")]
        #expect(UsageStand(host, asked: false) == .asking)
        #expect(UsageStand(host, asked: true) == .failed(nil))
        host.askingPlans = ["claude"]
        #expect(UsageStand(host, asked: true) == .asking)
        host.askingPlans = []
        host.state = .idle
        #expect(UsageStand(host, asked: true) == .away)
    }

    @Test func aMeasureIsShownInShort() {
        let english = Locale(identifier: "en_US")
        #expect(
            TimingSamples.shown(18.4, locale: english) == "18 ms"
                && TimingSamples.shown(3.26, locale: english) == "3.3 ms")
        #expect(TimingSamples.shown(3.26, locale: Locale(identifier: "tr_TR")) == "3,3 ms")
        #expect(DiagnosticsPage.seconds(412, locale: Locale(identifier: "tr_TR")).hasPrefix("0,4"))
        #expect(!ConnectionHistory.ago(240, locale: english).contains("in "))
    }

    // MARK: A phone and a tablet

    /// The same page stands on both: what says "this phone" on an iPhone says
    /// "this iPad" on a tablet, with a name in it too.
    @Test func aTabletDoesNotCallItselfAPhone() throws {
        func table(_ language: String) throws -> Bundle {
            try #require(Bundle.main.path(forResource: language, ofType: "lproj").flatMap(Bundle.init(path:)))
        }
        let (english, turkish) = (try table("en"), try table("tr"))
        let pad = UIDevice.current.userInterfaceIdiom == .pad
        #expect(
            String(localized: "Installed on this phone", bundle: english)
                == (pad ? "Installed on this iPad" : "Installed on this phone"))
        #expect(
            String(localized: "Installed on this phone", bundle: turkish)
                == (pad ? "Bu iPad’de kurulu" : "Bu telefonda kurulu"))
        #expect(
            String(localized: "“\("Studio")” was sent to this phone", bundle: turkish)
                == (pad ? "“Studio” bu iPad’e gönderildi" : "“Studio” bu telefona gönderildi"))
    }
}
