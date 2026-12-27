import Foundation
import SwiftUI
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// A conversation in no project becomes one, walked as a person would: where
/// that is offered, what its page chooses beforehand and says, what its
/// computer is asked for, and the way back.
@MainActor @Suite(.serialized) struct TurnsIntoAProject {
    /// A window with two computers. On "MacBook" a conversation without a
    /// project stands in front, in Terminal 5: its agent works in the home
    /// folder, and may have made others.
    @MainActor final class Stand {
        let walk: StartWays.Walk
        let chat: ScriptedChat
        var fleet: Fleet { walk.fleet }
        var mac: Computer { walk.mac }
        // How it stands, as its computer looks at it.
        var kind = "talk", agent = "claude", now = "/Users/ada", goes = "whole", waits = "", prompt = ""
        var can = true
        /// Its own folders, and what becomes of it in each; the first is chosen.
        var own = [(folder: String, how: String, goes: String)]()
        var loose = [String](), ends = [String]()
        var project: (id: String, name: String, work: String?)?
        /// What it was asked for, with the key of each.
        private(set) var orders = [(key: String, order: [String: String])]()
        private(set) var looks = 0
        /// Why it refuses the next, and whether the folder is asked about first.
        var refuses: String?, asks = false
        /// It took the order, and its answer is lost on the way.
        var silent = false
        /// Where it goes on, while that can be taken back.
        private(set) var moved: String?

        static let home = "/Users/ada"
        static func at(_ name: String) -> String { home + "/Developer/" + name }

        /// `made`: the folder under its answer, which its list tells too.
        /// `follows`: its agent runs in its own program, and the chat follows that.
        init(
            made: String? = nil, _ prepare: (Stand) -> Void = { _ in }, alone: Bool = false, follows: Bool = false
        ) async throws {
            walk = try await StartWays.Walk(
                { walk in walk.near.temps = [Self.row(made: made)] }, alone: alone)
            chat = try await ScriptedChat(follows: follows, in: walk.fleet, on: walk.computers[0])
            if let made { own = [(made, "made", "whole")] }
            prepare(self)
            let computer = walk.computers[0]
            computer.answers["turn-look"] = { [weak self] _ in self?.look() }
            computer.answers["turn"] = { [weak self] in self?.turn($0) }
            computer.answers["turn-undo"] = { [weak self] _ in self?.back() }
            computer.answers["publish"] = nil
            fleet.leaveNewWork()
            mac.select(5)
            fleet.compactColumn = .detail
            said(made)
            // A room of its own in the list.
            try await mac.projects.update(on: mac) { try await $0.projects() }
        }

        func close() {
            chat.end()
            walk.close()
        }

        /// The folder for everything that it is in, with what was made in it.
        static func row(made: String?, terminals: [Int] = [5]) -> String {
            let made = made.map { #"{"terminal":5,"folder":"\#($0)","name":"\#(FolderPath.name($0))"}"# } ?? ""
            return #"""
                {"id":"home","project":"ada","root":"\#(home)","name":"ada","folder":"\#(home)","branch":"",
                "terminals":\#(terminals),"git":false,"shared":false,"temp":true,"general":true,"made":[\#(made)]}
                """#
        }

        /// What was said in it: a question, and an answer under which the folder stands.
        private func said(_ made: String?) {
            var turn: [String: Any] = ["id": "t1", "kind": "turn", "began": 0, "ms": 60000, "end": "done"]
            if let made { turn["made"] = ["folder": made, "name": FolderPath.name(made)] }
            chat.begin(with: [
                ["id": "u1", "kind": "user", "text": "Name my photos by their date", "turn": "t1"], turn,
                ["id": "a1", "kind": "text", "text": "The script is ready.", "turn": "t1"],
            ])
        }

        private func look() -> String {
            looks += 1
            func text(_ all: [String]) -> String { "[" + all.map { #""\#($0)""# }.joined(separator: ",") + "]" }
            let own = own.map { #"{"folder":"\#($0.folder)","how":"\#($0.how)","git":false,"goes":"\#($0.goes)"}"# }
            let its = project.map {
                #""project":{"id":"\#($0.id)","name":"\#($0.name)"\#($0.work.map { #","work":"\#($0)""# } ?? "")},"#
            }
            return #"""
                {"version":1,"can":\#(can),"waits":"\#(waits)","kind":"\#(kind)","agent":"\#(agent)","now":"\#(now)",
                "own":[\#(own.joined(separator: ","))],\#(its ?? "")"loose":\#(text(loose)),"ends":\#(text(ends)),
                "goes":"\#(goes)","prompt":"\#(prompt)"}
                """#
        }

        private func turn(_ words: [String]) -> String? {
            let order = (try? JSONDecoder().decode([String: String].self, from: Data(words[3].utf8))) ?? [:]
            // The same key again does nothing twice.
            if !orders.contains(where: { $0.key == words[2] }) || refuses != nil { orders.append((words[2], order)) }
            if let refuses { return refuses }
            if asks { return #"{"version":1,"state":"trust","terminal":5,"id":"","with":[]}"# }
            let folder = order["folder"] ?? Self.at(order["id"] ?? "")
            goesOn(in: folder, titled: order["title"])
            return silent
                ? nil : #"{"version":1,"state":"there","terminal":5,"id":"\#(FolderPath.name(folder))","with":[]}"#
        }

        private func goesOn(in folder: String, titled: String?) {
            let name = FolderPath.name(folder)
            walk.near.temps = []
            moved = folder
            let went = #","moved":[{"terminal":5,"folder":"\#(folder)","left":"","from":"\#(Self.home)","loose":[]}]"#
            let its = StartWays.row(name, root: folder, name: titled, terminals: [5])
            walk.near.rows.removeAll { $0.contains(#""root":"\#(folder)""#) }
            walk.near.rows.append(String(its.dropLast()) + went + "}")
            chat.plan(["moved": ["folder": folder, "left": "", "from": Self.home, "loose": loose, "undo": true]])
        }

        private func back() -> String {
            guard let moved else { return "It has gone on there since, so it cannot be taken back." }
            self.moved = nil
            walk.near.rows.removeAll { $0.contains(#""root":"\#(moved)""#) }
            walk.near.temps = [Self.row(made: own.first?.folder)]
            chat.plan([:])
            return #"{"version":1}"#
        }

        // MARK: Its page

        var turning: Turning? { fleet.turning }
        var draft: StartDraft { fleet.pageDraft }
        var scene: StartScene { walk.now.scene }
        /// All that is said on it, in the words of the code.
        var says: String? { walk.says }
        /// Its button, with "?" where it leads to what is missing.
        var press: String { walk.press.replacing(" ?", with: scene.step == nil ? "" : " ?") }
        var chosen: [String] { walk.now.halves.map { ($0.chosen ? "*" : "") + $0.kind.rawValue + " " + $0.title } }

        /// "Turn into Project…", and what its page asks then.
        func open(_ made: String? = nil) async throws {
            let pressed = made.map { ChatValue(["folder": $0, "name": FolderPath.name($0)]) }
            fleet.turn(5, on: mac, pressed: MadeFolder(pressed, terminal: 5))
            try #require(fleet.turns != nil)
            await look(anew: true)
        }

        func look(anew: Bool = false) async {
            guard let turning = fleet.turns else { return }
            if anew { await fleet.look(at: turning, on: mac) }
            await draft.facts.readPlaces(of: mac)
            if let path = walk.now.checks { await draft.facts.check(path, on: mac) }
        }

        func type(_ name: String) async {
            fleet.turns?.write(name: name)
            await look()
        }

        /// Until its page is gone: the conversation goes on, or asks.
        func went(_ place: SourceLocation = #_sourceLocation) async throws {
            try await walk.computers[0].until({ self.fleet.openPages.isEmpty && self.turning == nil }, place)
        }

        /// Until a try that did not come about is over.
        func stood(_ place: SourceLocation = #_sourceLocation) async throws {
            try await walk.computers[0].until({ self.turning?.going == false }, place)
        }

        /// The projects with this conversation in them, in the list.
        var projects: [String] {
            (mac.projects.catalog?.workspaces ?? []).filter { $0.terminals.contains(5) }.map(\.root)
        }
    }

    // MARK: A folder that it made

    @Test func theFolderUnderAnAnswerIsTheOneItBecomes() async throws {
        let made = Stand.at("photo-names")
        let stand = try await Stand(made: made)
        defer { stand.close() }
        let (fleet, chat) = (stand.fleet, stand.chat)
        fleet.startDraft.words = "Half a thought"
        try await chat.appear()
        try await chat.until { chat.shows("chat-turn-made") }
        #expect(chat.label("chat-turn-made") == "photo-names")

        try await chat.press("chat-turn-made")
        #expect(fleet.openPages == [WorkRoute(.project, 5, on: stand.mac)])
        await stand.look(anew: true)
        #expect(stand.says == "Made in this conversation. It becomes a project as it is.")
        #expect(stand.press == "Turn into Project" && stand.walk.place == "MacBook ~/Developer/photo-names")
        let new = String(localized: "New Folder")
        #expect(stand.chosen == ["*own photo-names", "fresh " + new])
        // It has no words, no agent and no computer to choose, and begins as nothing else.
        #expect(stand.scene.turn != nil && stand.draft !== fleet.startDraft && stand.draft.words.isEmpty)

        // Or a new folder, whose name is asked for.
        fleet.become(nil)
        #expect(stand.press == "Name It ?" && stand.says == "A new folder, empty, with Git.")
        #expect(stand.draft.names && stand.draft.typing && stand.chosen == ["own photo-names", "*fresh " + new])
        await stand.type("Photos of the sea")
        #expect(stand.press == "Turn into Project" && stand.walk.place == "MacBook ~/Developer/photos-of-the-sea")
        // Back to the one it made: the name stays where it was written.
        fleet.become(made)
        #expect(stand.press == "Turn into Project" && stand.draft.goals.new.name == "Photos of the sea")

        fleet.pressTurn()
        try await stand.went()
        #expect(stand.orders.map(\.order) == [["to": "own", "folder": made]] && stand.projects == [made])
        #expect(stand.mac.selected == 5 && fleet.startDraft.words == "Half a thought")
        try await chat.until { chat.shows("turn-back") }
        #expect(chat.reads("~/Developer/photo-names") && !chat.shows("chat-turn-made"))
        #expect(fleet.turnOffer(5, on: stand.mac) == nil)

        // Undo: in no project again, and the folder is only offered.
        try await chat.press("turn-back")
        try await chat.until { chat.shows("chat-turn-made") }
        #expect(!chat.shows("turn-back") && stand.projects.isEmpty)
        #expect(fleet.turnOffer(5, on: stand.mac) == .turn)
    }

    @Test func ofSeveralFoldersTheLastIsChosenAndAnotherCanBe() async throws {
        let (last, first) = (Stand.at("photo-gallery"), Stand.at("photo-names"))
        let stand = try await Stand(made: last) { $0.own = [(last, "made", "whole"), (first, "made", "whole")] }
        defer { stand.close() }
        try await stand.open()
        let more = StartHalf.Says.words(TurnWords.has(try #require(stand.turning?.offered), more: 1))
        #expect(stand.walk.now.halves.first?.says == more && stand.chosen.first == "*own photo-gallery")
        stand.fleet.become(first)
        #expect(stand.chosen.first == "*own photo-names" && stand.press == "Turn into Project")
        // The one that was chosen last stands beside a new folder.
        stand.fleet.become(nil)
        #expect(stand.chosen.first == "own photo-names")
        stand.fleet.become(stand.turning?.offered?.folder)
        stand.fleet.pressTurn()
        try await stand.went()
        #expect(stand.orders.map(\.order) == [["to": "own", "folder": first]])
    }

    @Test func aFolderThatIsGoneIsSaidAndNoOtherIsChosen() async throws {
        let (gone, other) = (Stand.at("photo-names"), Stand.at("photo-gallery"))
        let stand = try await Stand(made: gone) { $0.own = [(other, "made", "whole")] }
        defer { stand.close() }
        try await stand.open(gone)
        #expect(stand.says == "The folder photo-names is not there any more." && stand.press == "Choose a Folder ?")
        #expect(stand.walk.now.halves.allSatisfy { !$0.chosen })
        stand.fleet.pressTurn()
        #expect(stand.orders.isEmpty && !stand.fleet.openPages.isEmpty)
        stand.fleet.become(other)
        #expect(stand.press == "Turn into Project")
        #expect(stand.says == "Made in this conversation. It becomes a project as it is.")
        // It went while its page stood open.
        stand.own = []
        await stand.look(anew: true)
        #expect(stand.says == "The folder photo-gallery is not there any more." && stand.press == "Name It ?")
        await stand.type("photos")
        #expect(stand.press == "Turn into Project" && stand.says == "A new folder, empty, with Git.")
    }

    @Test func whereItCannotBeToldWhereItWorksNothingIsChosen() async throws {
        let stand = try await Stand {
            $0.now = ""
            $0.own = [(Stand.at("photo-names"), "made", "summary")]
            ($0.agent, $0.goes) = ("agy", "summary")
        }
        defer { stand.close() }
        try await stand.open()
        #expect(stand.press == "Choose a Folder ?" && stand.says == nil && !stand.draft.typing)
        #expect(
            TurnWords.along(stand.walk.now.goes, agent: AgentName.title("agy"))
                == String(
                    localized: "\("Antigravity") goes on with a summary of it. What was said stays here to read."))
        stand.fleet.become(nil)
        #expect(stand.press == "Name It ?" && stand.draft.typing)
    }

    @Test func oneThatIsAProjectAlreadyIsMovedToWithItsPieceOfWork() async throws {
        let stand = try await Stand(made: Stand.at("orbit")) {
            $0.own = [(Stand.at("orbit"), "works", "stays")]
            $0.project = ("orbit", "orbit", nil)
        }
        defer { stand.close() }
        try await stand.open(Stand.at("orbit"))
        #expect(stand.walk.title == "orbit" && stand.press == "Move to It")
        #expect(stand.says == "The conversation goes on there." && stand.walk.now.goes == .stays)
        stand.fleet.pressTurn()
        try await stand.went()
        #expect(stand.orders.map(\.order) == [["to": "project", "id": "orbit"]])
    }

    @Test func itsAgentIsLeftAloneOnlyInWhatHoldsTheFolderItWasBegunIn() async throws {
        let inside = Stand.at("orbit") + "/src"
        let stand = try await Stand {
            $0.now = inside
            $0.own = [(inside, "works", "stays")]
            $0.project = ("orbit", "orbit", nil)
            $0.ends = ["npm run dev"]
        }
        defer { stand.close() }
        try await stand.open()
        #expect(stand.walk.title == "orbit" && stand.walk.now.goes == .stays)
        #expect(stand.says == "The conversation goes on there.")
        // It went to that folder from another one: there it begins again, and what it runs stops.
        stand.own = [(inside, "works", "whole")]
        await stand.look(anew: true)
        #expect(stand.walk.title == "orbit" && stand.walk.now.goes == .whole)
        #expect(stand.walk.now.says?.hasSuffix(TurnWords.stops(["npm run dev"]) ?? "-") == true)
        // A folder that is told without it: it works there, and stays as it is.
        let own: [Any] = [["folder": inside, "how": "works"], ["folder": "/b"]]
        let told = try #require(TurnLook(ChatValue(["can": true, "goes": "summary", "own": own])))
        #expect(told.own.map(\.goes) == [.stays, .summary])
    }

    @Test func whatWasSaidBeforeItWentTellsOfNoFilesAndNoFolder() async throws {
        let stand = try await Stand(made: Stand.at("photo-names"))
        defer { stand.close() }
        let chat = stand.chat
        try await chat.appear()
        try await chat.until { chat.shows("chat-turn-made") }
        let nothing = NSNull()
        chat.begin(with: [
            ["id": "u1", "kind": "user", "text": "Name my photos by their date", "turn": "t1"],
            [
                "id": "t1", "kind": "turn", "began": 0, "ms": 60000, "end": "done", "made": nothing, "files": nothing,
                "add": nothing, "del": nothing, "checkpoint": ["why": "its files were in ~ then."],
            ],
            ["id": "a1", "kind": "text", "text": "The script is ready.", "turn": "t1"],
        ])
        try await chat.until { !chat.shows("chat-turn-made") }
        let turn = try #require(chat.feed.item("t1"))
        #expect(turn.changed == ChatTurnChange() && !turn.parts[0].kept)
        #expect(turn.parts[0].why == "its files were in ~ then.")
    }

    // MARK: A new folder

    @Test func ofTalkAloneANameIsAskedForAndMadeOfNothing() async throws {
        let stand = try await Stand()
        defer { stand.close() }
        let chat = stand.chat
        try await chat.appear()
        #expect(!chat.shows("chat-turn-made"))
        try await stand.open()
        #expect(stand.press == "Name It ?" && stand.draft.goals.new.name.isEmpty && stand.draft.typing)
        #expect(stand.walk.now.halves.isEmpty)
        // Return turns it at once: nothing else is to be written.
        await stand.type("walks")
        stand.fleet.namedNewWork()
        try await stand.went()
        #expect(stand.orders.map(\.order) == [["to": "new", "folder": Stand.at("walks"), "title": "walks"]])
        #expect(stand.projects == [Stand.at("walks")])
    }

    @Test func aNameThatIsTakenLeadsToAnotherOrToWhatIsThere() async throws {
        let stand = try await Stand()
        defer { stand.close() }
        try await stand.open()
        await stand.type("orbit")
        #expect(stand.says?.hasPrefix("That name is taken") == true && stand.press == "Change the Name ?")
        #expect(stand.scene.says.acts == [.switchTo])
        // Return moves nothing.
        stand.fleet.namedNewWork()
        #expect(stand.orders.isEmpty && stand.fleet.turns != nil && stand.draft.pointed == 1)
        stand.fleet.act(.switchTo)
        #expect(stand.walk.now.kind == .project && stand.walk.title == "orbit" && stand.press == "Move to It")
        #expect(stand.fleet.startDraft.goals.kind == .project && stand.fleet.startDraft.goals.new.name.isEmpty)
        // One of that name on another computer is not looked for: it does not go there.
        stand.fleet.choose(kind: .new)
        await stand.type("envelope")
        #expect(stand.says == "A new folder, empty, with Git." && stand.scene.says.acts.isEmpty)
        // An address is no name, and nothing is cloned for a conversation.
        await stand.type("github.com/ada/envelope")
        #expect(stand.says == "That is an address, not a name." && stand.press == "Name It ?")
    }

    @Test func aNameThatWasHalfWrittenIsThereAgain() async throws {
        let stand = try await Stand()
        defer { stand.close() }
        try await stand.open()
        await stand.type("wal")
        // Back is the way out: nothing was changed.
        stand.fleet.closePages()
        #expect(stand.fleet.turns == nil && stand.orders.isEmpty && stand.fleet.pageDraft === stand.fleet.startDraft)
        try await stand.open()
        #expect(stand.draft.goals.new.name == "wal" && stand.press == "Turn into Project")
        // New work knows nothing of it.
        #expect(stand.fleet.startDraft.goals.new.name.isEmpty)
    }

    // MARK: A project that is there

    @Test func oneOfItsComputersProjectsIsChosenAndNothingIsCloned() async throws {
        let stand = try await Stand()
        defer { stand.close() }
        let fleet = stand.fleet
        try await stand.open()
        fleet.choose(kind: .project)
        #expect(stand.walk.title == nil && stand.press == "Choose a Project ?" && stand.says == nil)
        fleet.pressTurn()
        guard case .startFrom(.list)? = fleet.panel else { return #expect(Bool(false), "no list") }
        let rows = stand.walk.rows("", .alone(stand.mac.id))
        #expect(rows == ["orbit", "ledger", "notes"])
        #expect(
            fleet.startFinds(for: stand.mac.id, words: "").feet("", .alone(stand.mac.id), found: []) == [.openFolder])

        try await stand.walk.find("orbit", .alone(stand.mac.id))
        #expect(stand.press == "Move to It" && stand.says == "The conversation goes on there.")
        // In the project itself, or on a branch, which has a name of its own accord.
        #expect(stand.walk.now.halves.map(\.kind) == [.folder, .branch])
        #expect(stand.walk.now.halves.map(\.chosen) == [true, false])
        #expect(stand.walk.now.turnsTo == .project("orbit"))
        stand.draft.choose(folder: false)
        #expect(stand.walk.now.turnsTo == .branch("orbit") && stand.walk.now.halves.map(\.more) == [false, false])
        stand.draft.choose(folder: true)
        fleet.pressTurn()
        try await stand.went()
        #expect(stand.orders.map(\.order) == [["to": "project", "id": "orbit"]])
    }

    @Test func aFolderOfItsComputerBecomesOneButNotOneForEverything() async throws {
        let stand = try await Stand()
        defer { stand.close() }
        try await stand.open()
        stand.fleet.stand(on: Stand.at("sketches"), on: stand.mac)
        #expect(stand.press == "Turn into Project" && stand.walk.now.halves.isEmpty)
        #expect(stand.says == "Not in your projects yet. It becomes one as it is.")
        let now = stand.walk.now
        for path in ["/", Stand.home, Stand.home + "/Developer", Stand.home + "/Downloads"] {
            #expect(!now.becomes(path), "\(path)")
        }
        #expect(now.becomes(Stand.at("sketches")))
        stand.fleet.pressTurn()
        try await stand.went()
        #expect(stand.orders.map(\.order) == [["to": "own", "folder": Stand.at("sketches")]])
    }

    // MARK: What stays, what stops, and what is in the way

    @Test func whatStaysAndWhatStopsIsSaidBefore() async throws {
        let stand = try await Stand {
            $0.loose = ["rename_photos.py", "test_rename.py"]
            $0.ends = ["npm run dev", "npm test", "top"]
        }
        defer { stand.close() }
        try await stand.open()
        #expect(stand.says == "A new folder, with Git. rename_photos.py and test_rename.py stay in ~.")
        await stand.type("photos")
        let says = try #require(stand.walk.now.says)
        #expect(says.hasSuffix(TurnWords.stops(["npm run dev", "npm test", "top"]) ?? "-"))
        // Those that nobody can name are said in the computer's words, which may be of several.
        let (one, some) = ("A command it started", "3 commands it started")
        #expect(TurnWords.stops([one]) == String(localized: "\(ChatWords.local(one)) stops with it."))
        #expect(TurnWords.stops([some]) == String(localized: "\(ChatWords.local(some)) stop with it."))
        #expect(TurnWords.stops(["top"]) == String(localized: "\("top") stops with it.") && TurnWords.stops([]) == nil)
        stand.fleet.pressTurn()
        try await stand.went()
        try await stand.chat.appear()
        let stayed = TurnWords.stayed(["rename_photos.py", "test_rename.py"], in: "~")
        try await stand.chat.until { stand.chat.reads(stayed) }
    }

    @Test func wordsThatStandUnsentInItsTerminalAreInTheWay() async throws {
        let stand = try await Stand { $0.prompt = "and then" }
        defer { stand.close() }
        try await stand.open()
        await stand.type("walks")
        #expect(stand.press == "Show Terminal ?" && stand.scene.says.sentence == .unsent)
        stand.fleet.pressTurn()
        #expect(stand.orders.isEmpty && stand.fleet.openPages.isEmpty && stand.mac.selected == 5)
        #expect(stand.mac.terminals[5]?.talkForm == .terminal)
    }

    @Test func whatItsComputerRefusesIsSaidAndTheNextPressIsAnother() async throws {
        let stand = try await Stand()
        defer { stand.close() }
        try await stand.open()
        await stand.type("walks")
        stand.refuses = "~/Developer/walks is there already. Choose another name."
        stand.fleet.pressTurn()
        try await stand.stood()
        #expect(stand.says == stand.refuses.map(ChatWords.sentences) && stand.scene.says.bad)
        #expect(stand.fleet.turns != nil && stand.press == "Turn into Project")
        stand.refuses = nil
        stand.fleet.pressTurn()
        try await stand.went()
        #expect(stand.orders.count == 2 && stand.orders[0].key != stand.orders[1].key)
    }

    @Test func untilItIsDoneItIsNotOffered() async throws {
        let stand = try await Stand(made: Stand.at("photo-names"))
        defer { stand.close() }
        let (mac, chat) = (stand.mac, stand.chat)
        try await chat.appear()
        try await chat.until { chat.shows("chat-turn-made") }
        var facts = Facts(id: 5)
        (facts.app, facts.status) = ("Claude Code", "working")
        mac.facts[5] = facts
        #expect(stand.fleet.turnOffer(5, on: mac) == .not(String(localized: "When it is done")))
        try await chat.until { !chat.shows("chat-turn-made") }
        stand.fleet.turn(5, on: mac)
        #expect(stand.fleet.openPages.isEmpty)
        facts.status = "blocked"
        mac.facts[5] = facts
        #expect(stand.fleet.turnOffer(5, on: mac) == .not(String(localized: "When it is answered")))
        facts.status = "done"
        mac.facts[5] = facts
        #expect(stand.fleet.turnOffer(5, on: mac) == .turn)
        // The tabs beside it are those of its own folder.
        #expect(mac.tabOrder == [5])
        // It began again while its page stood open.
        try await stand.open()
        (stand.can, stand.waits) = (false, "Its agent is at work")
        await stand.look(anew: true)
        #expect(stand.press == "Try Again ?" && stand.scene.says.sentence == .told("Its agent is at work"))
        // A Helper goes where the agent goes that asked it.
        mac.layout.parents[5] = 1
        #expect(stand.fleet.turnOffer(5, on: mac) == nil)
        mac.layout.parents[5] = nil
        // An older computer does not know how.
        stand.walk.near.old = true
        try await mac.projects.update(on: mac) { try await $0.projects() }
        #expect(stand.fleet.turnOffer(5, on: mac) == .not(String(localized: "\("MacBook") has an older Moonship.")))
    }

    @Test func theFolderIsAskedAboutInTheConversation() async throws {
        let made = Stand.at("photo-names")
        let stand = try await Stand(made: made) { $0.asks = true }
        defer { stand.close() }
        try await stand.open(made)
        stand.fleet.pressTurn()
        try await stand.went()
        // Nothing has changed yet: it is where it was, and says so.
        #expect(stand.projects.isEmpty && stand.mac.selected == 5 && stand.fleet.turnOffer(5, on: stand.mac) == .turn)
    }

    @Test func anAgentInItsOwnProgramAsksInItsTerminal() async throws {
        let stand = try await Stand({ $0.asks = true }, follows: true)
        defer { stand.close() }
        stand.mac.showTalk(5, as: .chat, choosing: false)
        #expect(stand.mac.terminals[5]?.talkShown == true)
        try await stand.open()
        await stand.type("walks")
        stand.fleet.pressTurn()
        try await stand.went()
        #expect(stand.mac.terminals[5]?.talkShown == false && stand.mac.selected == 5)
    }

    @Test func anAnswerThatWasLostIsAskedForUnderTheSameKey() async throws {
        let stand = try await Stand()
        defer { stand.close() }
        try await stand.open()
        await stand.type("walks")
        let to = try #require(stand.walk.now.turnsTo)
        let turning = try #require(stand.turning)
        let key = turning.key(for: to)
        #expect(turning.key(for: to) == key && turning.key(for: .own("/x")) != key)
        turning.answered()
        #expect(turning.key(for: to) != key)
    }

    // MARK: A shell

    @Test func aShellsFolderBecomesOneAtOnce() async throws {
        let sketches = Stand.at("sketches")
        let stand = try await Stand {
            $0.kind = "shell"
            $0.now = sketches
            $0.own = [(sketches, "works", "stays")]
        }
        defer { stand.close() }
        let (fleet, mac) = (stand.fleet, stand.mac)
        var facts = Facts(id: 5)
        (facts.program, facts.folder) = ("zsh", Stand.home)
        mac.facts[5] = facts
        mac.layout.chats[5] = nil
        // In a folder for everything there is nothing to make a project of.
        #expect(!mac.talks(5) && fleet.turnOffer(5, on: mac) == nil)
        facts.folder = Stand.home + "/Downloads"
        mac.facts[5] = facts
        #expect(fleet.turnOffer(5, on: mac) == nil)
        facts.folder = sketches
        mac.facts[5] = facts
        #expect(fleet.turnOffer(5, on: mac) == .turn)

        fleet.turn(5, on: mac)
        #expect(fleet.openPages.isEmpty)
        try await stand.chat.until { stand.projects == [sketches] }
        #expect(stand.orders.map(\.order) == [["to": "own", "folder": sketches]] && fleet.notice == nil)
    }

    @Test func aShellInAProjectGoesToItAndSaysWhatItCannot() async throws {
        let stand = try await Stand {
            $0.kind = "shell"
            $0.now = Stand.at("orbit") + "/src"
            $0.project = ("orbit", "orbit", "work-1")
        }
        defer { stand.close() }
        var facts = Facts(id: 5)
        (facts.program, facts.folder) = ("zsh", Stand.at("orbit") + "/src")
        stand.mac.facts[5] = facts
        stand.mac.layout.chats[5] = nil
        stand.refuses = "A shell goes to the project of the folder it stands in, and to no other."
        stand.fleet.turn(5, on: stand.mac)
        try await stand.chat.until { stand.fleet.notice != nil }
        #expect(stand.fleet.told() == stand.refuses.map(ChatWords.sentences))
        #expect(stand.orders.map(\.order) == [["to": "project", "id": "orbit", "work": "work-1"]])
        stand.fleet.notice = nil
        (stand.can, stand.waits) = (false, "It works in no folder that could be one")
        stand.fleet.turn(5, on: stand.mac)
        try await stand.chat.until { stand.fleet.notice != nil }
        #expect(stand.orders.count == 1)
        stand.fleet.notice = nil
    }
}
