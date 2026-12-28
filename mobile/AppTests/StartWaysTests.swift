import Foundation
import SwiftUI
import Testing
import UIKit

@testable import Moonship
@testable import MoonshipBridge

/// The page that work begins on, walked as a person would: what goes along
/// from one way to another, what its sentence and its button say, and where a
/// press leads.
@MainActor @Suite(.serialized) struct StartWays {
    /// What a computer has: it answers from this, and what is made on it is
    /// in its list from then on.
    @MainActor final class Its {
        let home: String
        var rows: [String]
        var coming = [String]()
        var folders = [String]()
        var own = [String]()
        var temps = [String]()
        /// Its Moonship begins nothing itself.
        var old = false
        var git = true
        var agents = ["claude", "codex"]
        /// What a look at an address says, beside the usual.
        var look = ""
        /// Where it puts one whose name is taken by another.
        var byOwner: String?
        /// How far each clone is, by its id.
        var clones = [String: String]()
        var left = #"{"version":1,"commits":0,"changed":0,"private":[]}"#
        /// The orders it was given, each by its key once; and as they were written, by
        /// what they clone.
        private(set) var orders = [(key: String, order: BeginOrder)]()
        private var written = [String: String]()
        /// What waits in the chat of a clone.
        var said: () -> [String] = { [] }
        /// What of its files is there: each as the computer tells it.
        var attached = [String]()
        /// The Terminal that what starts next has.
        var next = 7
        /// Why what is made next does not start.
        var fails: String?

        init(home: String, _ rows: [String]) { (self.home, self.rows) = (home, rows) }

        func path(_ name: String) -> String { home + "/Developer/" + name }

        var list: String {
            let chats = agents.map { #""\#($0)""# }.joined(separator: ",")
            let titles = ["claude": "Claude Code", "codex": "Codex"]
            let profiles = agents.map { #"{"id":"\#($0)","agent":"\#($0)","title":"\#(titles[$0] ?? $0)"}"# }
            return #"""
                {"version":1,\#(old ? "" : #""begin":1,"turns":1,"#)"workspaces":[\#(rows.joined(separator: ","))],
                "coming":[\#(coming.joined(separator: ","))],"temps":[\#(temps.joined(separator: ","))],
                "agents":[\#(chats)],"workspaceTasks":true,"taskAgents":[\#(chats)],"chatAgents":[\#(chats)],
                "sharedWorkspaces":true,"profiles":[\#(profiles.joined(separator: ","))]}
                """#
        }

        func answer(_ words: [String]) -> String? {
            switch words[0] {
            case "list": return list
            case "places":
                return #"""
                    {"version":1,"home":"\#(home)","usual":"\#(home)/Developer","usualThere":true,"last":[],
                    "general":["\#(home)/Downloads"],"git":\#(git),"gitInstall":"xcode-select --install","github":"ada",
                    "folders":[\#(folders.joined(separator: ","))]}
                    """#
            case "repositories":
                let own = own.map { #"{"name":"\#($0)","private":true,"about":""}"# }.joined(separator: ",")
                return #"{"version":1,"login":"ada","repositories":[\#(own)]}"#
            case "look":
                let place = RepositoryPlace.pasted(words[1])
                let folder = words.count > 2 ? words[2] : byOwner ?? path(place?.name ?? "")
                return #"""
                    {"version":1,"state":"open","address":"\#(words[1])","origin":"\#(place?.origin ?? "")",
                    "default":"main","folder":"\#(folder)","byOwner":\#(byOwner != nil)\#(look)}
                    """#
            case "check":
                let taken = rows.contains { $0.contains(#""root":"\#(words[1])""#) }
                return
                    #"{"version":1,"folder":"\#(words[1])","makes":[],"writes":true\#(taken ? #","taken":"project""# : "")}"#
            case "left": return left
            case "bases":
                return
                    #"{"version":1,"changed":0,"bases":[{"id":"refs/heads/main","name":"main","short":"abc1234","current":true,"main":true}]}"#
            case "conversations": return #"{"version":1,"conversations":[]}"#
            case "begin": return begin(words)
            case "coming": return clones[words[1]] ?? "There is no such clone."
            case "coming-stop":
                // It ends as one that failed does, and nothing went wrong.
                fails(words[1], "", said: said())
                return clones[words[1]]
            case "coming-done":
                coming.removeAll { $0.contains(#""id":"\#(words[1])""#) }
                clones[words[1]] = nil
                return #"{"version":1}"#
            case "temp":
                temps.append(StartWays.row("temp", root: words[1], git: false, terminals: [next]))
                return #"{"version":1,"terminal":\#(next),"id":"temp"}"#
            default: return #"{"version":1}"#
            }
        }

        private func begin(_ words: [String]) -> String? {
            guard let order = try? JSONDecoder().decode(BeginOrder.self, from: Data(words[2].utf8)) else { return nil }
            orders.append((words[1], order))
            let name = FolderPath.name(order.folder)
            let terminal = order.start == nil || fails != nil ? "null" : String(next)
            if order.kind == .clone, !rows.contains(where: { $0.contains(#""root":"\#(order.folder)""#) }) {
                written[name] = words[2]
                coming.append(
                    #"""
                    {"id":"\#(name)","key":"\#(words[1])","folder":"\#(order.folder)","title":"\#(name)",
                    "address":"\#(order.address.flatMap(RepositoryPlace.pasted)?.origin ?? "")","terminal":\#(terminal),
                    "state":"cloning","why":"","detail":"","words":\#(order.start != nil),"since":1790000000}
                    """#)
                clones[name] = #"{"version":1,"state":"cloning","percent":43,"waits":""}"#
                return
                    #"{"version":1,"id":"\#(name)","folder":"\#(order.folder)","state":"coming","terminal":\#(terminal)}"#
            }
            if order.kind != .clone {
                rows.append(
                    StartWays.row(
                        name, root: order.folder, name: order.title, git: order.kind == .add || git,
                        terminals: order.start == nil ? [] : [next]))
            }
            return #"""
                {"version":1,"id":"\#(name)","folder":"\#(order.folder)","state":"there","terminal":\#(terminal),
                "git":\#(git),"commit":\#(git),"warning":"\#(fails ?? "")"}
                """#
        }

        /// The clone is there, and its row stands for it.
        func arrives(_ id: String, origin: String) {
            coming.removeAll { $0.contains(#""id":"\#(id)""#) }
            clones[id] = nil
            rows.append(StartWays.row(id, root: path(id), origin: origin))
        }

        /// It ended without its folder, with all that was said for it; `why` empty: it was
        /// stopped.
        func fails(_ id: String, _ why: String, said: [String] = []) {
            coming = coming.map { one in
                guard one.contains(#""id":"\#(id)""#) else { return one }
                return one.replacing(#""state":"cloning","why":"""#, with: #""state":"failed","why":"\#(why)""#)
                    .replacing(/"terminal":[0-9]+/, with: #""terminal":null"#)
            }
            let words = said.map { #""\#($0)""# }.joined(separator: ",")
            let how = why.isEmpty ? #""stopped":true"# : #""why":"\#(why)","detail":"fatal: \#(why)""#
            clones[id] = #"""
                {"version":1,"state":"failed",\#(how),"order":\#(written[id] ?? "null"),"said":[\#(words)],
                "attached":[\#(attached.joined(separator: ","))]}
                """#
        }
    }

    nonisolated static func row(
        _ id: String, root: String, name: String? = nil, branch: String = "main", origin: String? = nil,
        git: Bool = true, gone: Bool = false, terminals: [Int] = []
    ) -> String {
        let more = (origin.map { #","origin":"\#($0)""# } ?? "") + (gone ? #","gone":true"# : "")
        return #"""
            {"id":"\#(id)","project":"\#(name ?? FolderPath.name(root))","root":"\#(root)","name":"\#(name ?? id)",
            "folder":"\#(root)","branch":"\#(git ? branch : "")","terminals":\#(terminals),"git":\#(git),
            "shared":true\#(more)}
            """#
    }

    static func half(_ kind: StartHalf.Kind, _ words: String, chosen: Bool = false) -> String {
        (chosen ? "*" : "") + kind.rawValue + ": " + words
    }

    /// Of a pull request's new branch.
    static let pulled = half(
        .branch, String(localized: "Named after your task, from \(PlaceWords.pull(812))"), chosen: true)

    /// A window with two computers: "MacBook", which is in front with orbit,
    /// and "workbench".
    @MainActor final class Walk {
        let fleet = Fleet(windows: ProfileWindows())
        let near = Its(
            home: "/Users/ada",
            [
                StartWays.row(
                    "orbit", root: "/Users/ada/Developer/orbit", origin: "github.com/ada/orbit", terminals: [1]),
                StartWays.row("ledger", root: "/Users/ada/Developer/ledger", origin: "github.com/ada/ledger"),
                StartWays.row("notes", root: "/Users/ada/Developer/notes"),
            ])
        let far = Its(
            home: "/home/ada",
            [
                StartWays.row(
                    "envelope", root: "/home/ada/Developer/envelope", origin: "github.com/ada/envelope", terminals: [1])
            ])
        private(set) var computers = [ScriptedComputer]()
        var draft: StartDraft { fleet.startDraft }
        var mac: Computer { computers[0].host }
        var workbench: Computer { computers[1].host }

        init(_ prepare: (Walk) -> Void = { _ in }, alone: Bool = false) async throws {
            fleet.started = true
            fleet.locked = false
            fleet.scene(.active)
            prepare(self)
            for (name, its) in alone ? [("MacBook", near)] : [("MacBook", near), ("workbench", far)] {
                let host = fleet.add(Profile(name: name, endpoint: .init(host: name + ".invalid", user: "ada")))
                var answers = [String: ([String]) -> String?]()
                for word in [
                    "list", "places", "repositories", "look", "check", "left", "bases", "conversations", "begin",
                    "coming", "coming-stop", "coming-done", "temp", "settings",
                ] { answers[word] = { its.answer($0) } }
                computers.append(try await ScriptedComputer(answers, host: host))
            }
            fleet.focused = mac.id
            mac.selected = 1
            fleet.startWorkspace()
            await look()
        }

        func close() {
            fleet.shutdown()
            for computer in computers { computer.stop() }
        }

        /// The words as they are written in the code, whatever the device speaks.
        private static let plain = Bundle(for: WaysMarker.self)
        var now: StartNow { StartNow(fleet) }
        var says: String? {
            let (now, pc) = (now, now.computer.map(fleet.computerName) ?? "")
            return now.scene.says.sentence.map {
                StartWords.sentence($0, on: pc, several: fleet.startComputers.count > 1, bundle: Self.plain)
            }
        }
        var button: StartPress { StartPress(now, sent: draft.sent != nil) }
        /// The button's name, and "?" where it leads to what is missing.
        var press: String {
            let scene = now.scene
            return
                (scene.step.map { StartWords.step($0, bundle: Self.plain) }
                ?? StartWords.verb(scene.verb, bundle: Self.plain)) + (button.ready ? "" : " ?")
        }
        var place: String? { now.computer.map { fleet.computerName($0) + " " + (now.path ?? "") } }
        var title: String? { now.computer.flatMap { now.title(on: $0) } }
        /// The places to begin in, the chosen one with "*", in the device's words.
        var places: [String] {
            now.halves.map { half in
                let words: String = if case .words(let words, _) = half.says { words } else { "…" }
                return StartWays.half(half.kind, words, chosen: half.chosen)
            }
        }

        /// What the page asks while it is in sight.
        func look() async {
            for host in fleet.startComputers {
                await draft.facts.readPlaces(of: host)
                await draft.facts.readOwn(on: host)
            }
            draft.hold(now)
            guard let host = now.computer else { return }
            if let look = now.looksAt { await draft.facts.look(at: look.address, in: look.folder, on: host) }
            if let path = now.checks { await draft.facts.check(path, on: host) }
            if let leaves = now.leaves { await draft.facts.readLeft(of: leaves.source.root, on: leaves.computer) }
            draft.hold(now)
        }

        /// Until what was made without a start is there.
        func made() async throws {
            for _ in 0..<400 where draft.making != nil { try await Task.sleep(for: .milliseconds(10)) }
            try #require(draft.making == nil)
            await look()
        }

        /// The first row that the list has for the words, taken.
        func find(_ words: String, _ scope: StartFinds.Scope = .all) async throws {
            let finds = fleet.startFinds(for: now.computer?.id, words: words)
            fleet.take(try #require(finds.rows(words, scope).first), typed: words)
            await look()
        }

        func rows(_ words: String, _ scope: StartFinds.Scope = .all) -> [String] {
            fleet.startFinds(for: now.computer?.id, words: words).rows(words, scope).map(StartLine.name)
        }

        func on(_ name: String) async throws {
            fleet.choose(try #require(now.computers.first { $0.name == name && $0.leads != .stays }))
            await look()
        }

        func opened(_ terminal: TerminalID) async throws {
            for _ in 0..<400 where fleet.newWork { try await Task.sleep(for: .milliseconds(10)) }
            #expect(!fleet.newWork && fleet.current?.selected == terminal)
        }
    }

    // MARK: The three ways, and what goes along

    @Test func theWordsGoAlongAndEachWayStaysAsItWasLeft() async throws {
        let walk = try await Walk()
        defer { walk.close() }
        let (fleet, draft) = (walk.fleet, walk.draft)
        // It opens on the project in front.
        #expect(walk.title == "orbit" && walk.place == "MacBook ~/Developer/orbit" && walk.now.kind == .project)
        #expect(walk.press == "Start ?" && walk.button.name == nil && walk.says == nil)
        draft.words = "Make the search faster"
        #expect(walk.press == "Start")

        fleet.choose(kind: .new)
        #expect(draft.words == "Make the search faster" && draft.names && draft.typing)
        #expect(walk.press == "Name It ?" && walk.says == "A new folder, empty, with Git.")
        draft.write(name: "hava-durumu")
        await walk.look()
        #expect(walk.place == "MacBook ~/Developer/hava-durumu" && walk.press == "Create & Start")
        // Return in the name goes to the words: nothing is made by it.
        fleet.namedNewWork()
        #expect(!draft.names && draft.typing && fleet.newWork && walk.near.orders.isEmpty)
        // Another computer keeps the name and the words.
        try await walk.on("workbench")
        #expect(walk.place == "workbench ~/Developer/hava-durumu" && draft.words == "Make the search faster")
        fleet.choose(kind: .project)
        #expect(walk.title == "orbit" && walk.place == "MacBook ~/Developer/orbit")
        fleet.choose(kind: .new)
        #expect(draft.goals.new.name == "hava-durumu" && walk.now.computer === walk.workbench)

        // Made and started by one press, on that computer.
        walk.workbench.terminals[7] = Terminal(id: 7, host: walk.workbench)
        walk.workbench.layout.rows.append(.terminal(7))
        await walk.look()
        fleet.pressNewWork()
        try await walk.opened(7)
        let order = try #require(walk.far.orders.first?.order)
        #expect(walk.far.orders.count == 1 && order.kind == .new && order.folder == "/home/ada/Developer/hava-durumu")
        #expect(order.start?.words == "Make the search faster" && order.start?.agent == "chat:claude")
        #expect(order.title == nil && order.place == nil && order.address == nil)
        try await walk.computers[1].until { walk.workbench.projects.row(for: 7)?.workspace != nil }

        // New Work stands in it from then on, and the name is used up.
        fleet.startWorkspace()
        #expect(walk.title == "hava-durumu" && walk.now.computer === walk.workbench && walk.now.kind == .project)
        fleet.choose(kind: .new)
        #expect(draft.goals.new.name.isEmpty)
        fleet.choose(kind: .none)
        await walk.look()
        #expect(walk.now.computer === walk.workbench && walk.place == "workbench /home/ada")
        #expect(walk.says == "Nothing is added to your projects.")
    }

    @Test func workInNoProjectStaysInItsFolder() async throws {
        let walk = try await Walk()
        defer { walk.close() }
        let (fleet, draft) = (walk.fleet, walk.draft)
        fleet.choose(kind: .none)
        await walk.look()
        #expect(walk.place == "MacBook /Users/ada" && walk.says == "Nothing is added to your projects.")
        draft.choose(loose: "/Users/ada/Downloads")
        #expect(walk.place == "MacBook ~/Downloads")
        draft.words = "Tidy this folder"
        #expect(walk.press == "Start")
        walk.mac.terminals[7] = Terminal(id: 7, host: walk.mac)
        fleet.pressNewWork()
        try await walk.opened(7)
        #expect(
            walk.computers[0].asked("temp").first?.prefix(4)
                == ["temp", "/Users/ada/Downloads", "--agent", "chat:claude"])
        #expect(walk.near.orders.isEmpty)
        // New Work after it: in none again, in that folder.
        try await walk.computers[0].until { walk.mac.projects.loose(7) != nil }
        fleet.startWorkspace()
        #expect(walk.now.kind == .none && walk.place == "MacBook ~/Downloads" && draft.words.isEmpty)
        // The "+" of No Project brings the folder back with the words that
        // were left there, and begins at home where there are none.
        draft.words = "Archive the old ones"
        fleet.startWork(
            on: walk.mac, in: try #require(walk.mac.projects.group(of: "/Users/ada/Developer/notes")?.primary))
        #expect(draft.words.isEmpty && walk.title == "notes")
        fleet.startLoose(on: walk.mac)
        #expect(walk.place == "MacBook ~/Downloads" && draft.words == "Archive the old ones")
        draft.words = ""
        fleet.startWork(
            on: walk.mac, in: try #require(walk.mac.projects.group(of: "/Users/ada/Developer/notes")?.primary))
        fleet.startLoose(on: walk.mac)
        #expect(walk.place == "MacBook /Users/ada")
    }

    @Test func aProjectsFolderIsStartedAsThatProject() async throws {
        let walk = try await Walk()
        defer { walk.close() }
        walk.fleet.choose(kind: .none)
        walk.draft.choose(loose: "/Users/ada/Developer/notes")
        #expect(walk.says == "That is notes." && walk.press == "Switch to It ?")
        walk.draft.words = "Look at it"
        // One press leads to it with the words, and starts nothing.
        walk.fleet.pressNewWork()
        #expect(walk.title == "notes" && walk.now.kind == .project && walk.draft.words == "Look at it")
        #expect(walk.press == "Start" && walk.fleet.newWork && walk.draft.sent == nil)
    }

    // MARK: A new project

    @Test func withoutAWordItIsOnlyMade() async throws {
        let walk = try await Walk()
        defer { walk.close() }
        let (fleet, draft) = (walk.fleet, walk.draft)
        fleet.choose(kind: .new)
        draft.askKeyboard()
        draft.words = "Work first"
        #expect(walk.press == "Name It ?")
        fleet.pressNewWork()
        #expect(draft.names && draft.typing && draft.words == "Work first" && fleet.newWork)
        draft.write(name: "Deniz Evi")
        draft.words = ""
        await walk.look()
        #expect(walk.press == "Create" && walk.place == "MacBook ~/Developer/deniz-evi")
        draft.words = "x"
        #expect(walk.press == "Create & Start")
        draft.words = ""
        draft.askKeyboard()
        fleet.pressNewWork()
        try await walk.made()
        #expect(walk.near.orders.map(\.order.title) == ["Deniz Evi"] && walk.near.orders[0].order.start == nil)
        #expect(fleet.newWork && walk.now.kind == .project && walk.title == "Deniz Evi")
        #expect(walk.says == "Made just now, empty, with Git." && draft.typing && !draft.names)
        #expect(walk.button.name == nil && draft.goals.new.name.isEmpty)
    }

    /// The folder is there, but its agent did not start: the page stands on
    /// the new project with the words and why, and makes nothing twice.
    @Test func aStartThatDidNotComeAboutIsWrittenOnInTheProjectThatIsThere() async throws {
        let walk = try await Walk({ $0.near.fails = "Claude Code is not on this computer any more." })
        defer { walk.close() }
        let (fleet, draft) = (walk.fleet, walk.draft)
        fleet.choose(kind: .new)
        draft.write(name: "Deniz Evi")
        draft.words = "Draw a plan"
        await walk.look()
        #expect(walk.press == "Create & Start")
        fleet.pressNewWork()
        try await walk.computers[0].until { draft.sent == nil && draft.again != nil }
        #expect(fleet.newWork && draft.words == "Draw a plan" && draft.problem != nil)
        #expect(walk.now.kind == .project && walk.title == "Deniz Evi" && walk.place == "MacBook ~/Developer/deniz-evi")
        #expect(walk.press == "Start" && draft.place == .folder && draft.goals.new.name.isEmpty)
        #expect(walk.near.orders.count == 1)
    }

    @Test func aTakenNameIsSaidAndNoReturnStartsInTheOldOne() async throws {
        let walk = try await Walk({ walk in
            walk.near.folders = [
                #"{"folder":"/Users/ada/Developer/openzip","git":true,"origin":"github.com/ada/openzip","agents":["claude"],"last":1}"#
            ]
        })
        defer { walk.close() }
        let (fleet, draft) = (walk.fleet, walk.draft)
        fleet.choose(kind: .new)
        draft.write(name: "openzip")
        #expect(walk.says == "That name is taken on MacBook." && walk.press == "Change the Name ?")
        draft.words = "Make a small site"
        draft.askKeyboard()
        for _ in 0..<3 { fleet.pressNewWork() }
        #expect(fleet.newWork && walk.now.kind == .new && draft.names && draft.words == "Make a small site")
        #expect(walk.near.orders.isEmpty)
        let pointed = draft.pointed
        fleet.namedNewWork()
        #expect(draft.names && draft.pointed == pointed + 1)
        // Used instead: a folder that is there, which the button adds.
        #expect(walk.now.scene.says.acts == [.switchTo])
        fleet.act(.switchTo)
        await walk.look()
        #expect(walk.title == "openzip" && walk.now.kind == .project && walk.press == "Add & Start")
        #expect(walk.says == "Not in your projects yet.")
        draft.words = ""
        #expect(walk.press == "Add")
        fleet.pressNewWork()
        try await walk.made()
        #expect(walk.near.orders.map(\.order.kind) == [.add] && walk.says == "In your projects now.")
        #expect(walk.title == "openzip" && draft.goals.other == nil && fleet.newWork)

        // One of the list is taken too, and the way leads to it.
        fleet.choose(kind: .new)
        draft.write(name: "Notes")
        #expect(walk.press == "Change the Name ?")
        fleet.act(.switchTo)
        #expect(walk.title == "notes" && draft.goals.other == nil)
    }

    @Test func oneOfThatNameElsewhereIsSaidAndNotRefused() async throws {
        let walk = try await Walk({ walk in
            walk.far.left = #"{"version":1,"commits":0,"changed":0,"private":[{"path":".env","size":120}]}"#
        })
        defer { walk.close() }
        let (fleet, draft) = (walk.fleet, walk.draft)
        fleet.choose(kind: .new)
        draft.write(name: "envelope")
        await walk.look()
        #expect(walk.says == "workbench has one of that name." && walk.press == "Create")
        #expect(walk.now.scene.says.acts == [.switchTo, .cloneHere])
        fleet.act(.switchTo)
        #expect(walk.now.computer === walk.workbench && walk.title == "envelope" && walk.now.kind == .project)
        // Or cloned to this one: what stays behind is said.
        fleet.choose(kind: .new)
        fleet.act(.cloneHere)
        await walk.look()
        #expect(walk.now.computer === walk.mac && walk.title == "envelope" && walk.press == "Clone")
        #expect(walk.says == ".env stays on workbench." && draft.goals.new.name == "envelope")
        // Also where it is a mere folder there, in no list.
        walk.far.folders = [
            #"{"folder":"/home/ada/Developer/kalp","git":true,"origin":"github.com/ada/kalp","agents":[],"last":1}"#
        ]
        fleet.choose(kind: .new)
        draft.write(name: "kalp")
        await walk.look()
        #expect(walk.now.scene.says.acts == [.switchTo, .cloneHere])
        fleet.act(.cloneHere)
        await walk.look()
        #expect(walk.title == "kalp" && walk.says == ".env stays on workbench.")
        // Taken off this device meanwhile it has no name to be said by.
        fleet.synchronize([walk.mac.profile])
        #expect(walk.says == "From ada/kalp" && walk.press == "Clone")
    }

    @Test func oneOfThatNameWithoutAnAddressCanOnlyBeGoneTo() async throws {
        let walk = try await Walk()
        defer { walk.close() }
        let (fleet, draft) = (walk.fleet, walk.draft)
        fleet.choose(kind: .new)
        draft.choose(computer: walk.workbench.id)
        draft.write(name: "notes")
        await walk.look()
        #expect(walk.says == "MacBook has one of that name." && walk.now.scene.says.acts == [.switchTo])
    }

    @Test func aNameIsSpelledPlainlyAndSignsAloneAreNone() async throws {
        let walk = try await Walk()
        defer { walk.close() }
        let (fleet, draft) = (walk.fleet, walk.draft)
        fleet.choose(kind: .new)
        for (name, folder) in [("Güneş Işığı", "gunes-isigi"), ("Погода", "погода"), ("Hava Durumu", "hava-durumu")] {
            draft.write(name: name)
            await walk.look()
            #expect(walk.now.path == "~/Developer/" + folder && walk.press == "Create")
        }
        draft.write(name: "!!!")
        #expect(walk.says == "Name it with a letter or a digit." && walk.press == "Name It ?")
        // Nor is an address a name: its repository is what was meant.
        draft.write(name: "https://github.com/charm/gum")
        #expect(walk.says == "That is a repository’s address." && walk.press == "Clone It… ?")
        fleet.namedNewWork()
        await walk.look()
        #expect(
            walk.now.kind == .project && walk.title == "gum" && walk.press == "Clone" && draft.goals.new.name.isEmpty)
        #expect(walk.says == "From charm/gum" && draft.goals.clone?.typed == "https://github.com/charm/gum")
    }

    @Test func aPathThatWasWrittenStaysWhileOneLooksElsewhere() async throws {
        let walk = try await Walk()
        defer { walk.close() }
        let (fleet, draft) = (walk.fleet, walk.draft)
        fleet.choose(kind: .new)
        draft.write(name: "Deniz")
        draft.put(in: "/Users/ada/is", leaf: "deniz-web")
        #expect(walk.now.path == "~/is/deniz-web")
        fleet.choose(kind: .project)
        try await walk.find("envelope")
        #expect(walk.title == "envelope" && walk.now.computer === walk.workbench)
        fleet.choose(kind: .new)
        await walk.look()
        #expect(walk.now.path == "~/is/deniz-web" && draft.goals.new.name == "Deniz" && walk.now.computer === walk.mac)
        fleet.pressNewWork()
        try await walk.made()
        let order = try #require(walk.near.orders.first?.order)
        #expect(order.folder == "/Users/ada/is/deniz-web" && order.title == "Deniz" && walk.title == "Deniz")
    }

    @Test func withoutGitItIsAPlainFolder() async throws {
        let walk = try await Walk({ $0.near.git = false })
        defer { walk.close() }
        let (fleet, draft) = (walk.fleet, walk.draft)
        fleet.choose(kind: .new)
        draft.write(name: "notlar")
        await walk.look()
        #expect(walk.press == "Create" && walk.says == "A new folder, empty, without Git: no branches, no checkpoints.")
        #expect(walk.now.scene.says.acts == [.installGit])
        fleet.pressNewWork()
        try await walk.made()
        #expect(walk.says == "Made just now, empty, without Git." && walk.now.source?.holdsGit == false)
        // In a project it would be a part of that one.
        walk.computers[0].answers["check"] = { words in
            #"""
            {"version":1,"folder":"\#(words[1])","makes":[],"writes":true,
            "inside":{"root":"/Users/ada/Developer/acme","name":"acme"}}
            """#
        }
        fleet.choose(kind: .new)
        draft.write(name: "kalem")
        draft.put(in: "/Users/ada/Developer/acme", leaf: nil)
        await walk.look()
        #expect(
            walk.says == "A new folder, empty, without Git: no branches, no checkpoints. It is inside acme.")
        #expect(walk.press == "Change the Folder… ?")
    }

    @Test func withoutTheAgentItCanStillBeMade() async throws {
        let walk = try await Walk({ $0.near.agents = ["codex"] })
        defer { walk.close() }
        let (fleet, draft) = (walk.fleet, walk.draft)
        fleet.choose(kind: .new)
        draft.write(name: "deniz")
        draft.choose(agent: "claude")
        await walk.look()
        #expect(walk.press == "Create")
        draft.words = "Do it"
        #expect(walk.press == "Choose an Agent… ?" && walk.button.agents)
        draft.choose(agent: "")
        #expect(walk.press == "Create & Start")
    }

    // MARK: What is there already, and what is not

    @Test func whatIsNotFoundIsANewProjectOfThatName() async throws {
        let walk = try await Walk()
        defer { walk.close() }
        #expect(walk.rows("o").prefix(4) == ["orbit", "ledger", "notes", "envelope"])
        #expect(walk.rows("workb") == ["envelope"] && walk.rows("yepyeni").isEmpty)
        walk.draft.words = "Begin"
        walk.fleet.nameNewWork("yepyeni")
        #expect(walk.now.kind == .new && walk.draft.goals.new.name == "yepyeni" && walk.draft.words == "Begin")
        // Taken from the list: the words go along, on its own computer.
        try await walk.find("envelope")
        #expect(walk.title == "envelope" && walk.now.computer === walk.workbench && walk.draft.words == "Begin")
        #expect(walk.press == "Start")
    }

    @Test func aFolderThatIsGoneIsLookedFor() async throws {
        let walk = try await Walk({ walk in
            walk.near.rows[2] = StartWays.row("notes", root: "/Users/ada/Developer/notes", gone: true)
        })
        defer { walk.close() }
        try await walk.find("notes")
        #expect(walk.says == "Its folder is not there any more." && walk.press == "Find It… ?")
        walk.computers[0].answers["locate"] = { _ in
            #"{"version":1,"found":"/Users/ada/Notes","moved":true,"copies":[]}"#
        }
        walk.computers[0].answers["relocate"] = { words in
            walk.near.rows[2] = StartWays.row("notes", root: words[2])
            return #"{"version":1,"root":"\#(words[2])","note":""}"#
        }
        walk.fleet.pressNewWork()
        try await walk.made()
        #expect(
            walk.computers[0].asked("relocate").map { Array($0) } == [
                ["relocate", "/Users/ada/Developer/notes", "/Users/ada/Notes"]
            ])
        #expect(walk.now.path == "~/Notes" && walk.says == nil && walk.button.name == nil)
        // Where nobody finds it a person says where it is.
        walk.near.rows[2] = StartWays.row("notes", root: "/Users/ada/Notes", gone: true)
        try await walk.mac.projects.update(on: walk.mac) { try await $0.projects() }
        walk.computers[0].answers["locate"] = { _ in #"{"version":1,"found":null,"moved":false,"copies":[]}"# }
        walk.fleet.pressNewWork()
        try await walk.made()
        guard case .startFrom(.folders(walk.mac.id, .moved))? = walk.fleet.panel else {
            Issue.record("Nothing asks where it is")
            return
        }
    }

    // MARK: Repositories and their addresses

    @Test func anAddressIsAboutWhatItLeadsTo() async throws {
        let walk = try await Walk()
        defer { walk.close() }
        let draft = walk.draft
        try await walk.find("https://github.com/ada/gum/tree/fix/login")
        #expect(walk.title == "gum" && walk.says == "From ada/gum" && walk.press == "Clone")
        #expect(draft.goals.clone?.place.branch == "fix/login")
        #expect(
            walk.places == [
                Self.half(.folder, String(localized: "On \(BranchWords.on("fix/login"))"), chosen: true),
                Self.half(.branch, String(localized: "From \(PlaceWords.from("fix/login")), in a folder of its own")),
            ])
        try await walk.find("https://github.com/ada/gum/pull/812")
        #expect(walk.places == [Self.half(.folder, String(localized: "On \(BranchWords.on("main"))")), Self.pulled])
        try await walk.find("git@git.example.com:ada/gum.git")
        #expect(
            walk.says == "From git.example.com/ada/gum"
                && draft.goals.clone?.address == "git@git.example.com:ada/gum.git")
        // The very same one that is here: go to it, with what the link was about.
        try await walk.find("https://github.com/ada/orbit/tree/fix/login")
        #expect(walk.says == "You have it on MacBook." && walk.press == "Switch to It ?")
        walk.fleet.pressNewWork()
        #expect(walk.title == "orbit" && draft.goals.other == nil && draft.place == .from("fix/login"))
        // And not to another project.
        try await walk.find("ledger")
        #expect(draft.place == nil && draft.goals.want == nil)
        // One that stands on that branch already is begun in as it is.
        try await walk.find("https://github.com/ada/orbit/tree/main")
        walk.fleet.pressNewWork()
        #expect(draft.place == .folder)
    }

    /// A link into a folder of a branch has that folder behind the branch's name: which of
    /// it is the branch the computer tells, and that one is shown, cloned and gone on from.
    @Test func aLinkIntoAFolderOfABranchIsAboutThatBranch() async throws {
        let walk = try await Walk({ $0.near.look = #","branch":"dev""# })
        defer { walk.close() }
        let (fleet, draft) = (walk.fleet, walk.draft)
        try await walk.find("https://github.com/ada/gum/tree/dev/docs")
        #expect(draft.goals.clone?.place.branch == "dev/docs" && walk.press == "Clone")
        #expect(
            walk.places == [
                Self.half(.folder, String(localized: "On \(BranchWords.on("dev"))"), chosen: true),
                Self.half(.branch, String(localized: "From \(PlaceWords.from("dev")), in a folder of its own")),
            ])
        fleet.pressNewWork()
        try await walk.made()
        #expect(walk.near.orders.map(\.order.branch) == ["dev"])
        let coming = try #require(walk.now.coming)
        #expect(coming.clone.place.branch == "dev")
        walk.near.arrives("gum", origin: "github.com/ada/gum")
        await fleet.follow(coming, on: walk.mac)
        #expect(walk.title == "gum" && draft.goals.want?.branch == "dev")
        // Of one that is here already too.
        try await walk.find("https://github.com/ada/orbit/tree/dev/docs")
        fleet.pressNewWork()
        #expect(walk.title == "orbit" && draft.place == .from("dev") && draft.goals.want?.branch == "dev")
    }

    @Test func anotherOneOfTheNameIsNotTakenForIt() async throws {
        let walk = try await Walk({ walk in
            walk.near.byOwner = "/Users/ada/Developer/charm/ledger"
        })
        defer { walk.close() }
        try await walk.find("https://github.com/charm/ledger")
        #expect(
            walk.now.path == "~/Developer/charm/ledger" && walk.says == "From charm/ledger" && walk.press == "Clone")
        // The computers' menu goes by the address, not by the name.
        try await walk.find("https://github.com/charm/envelope")
        #expect(walk.now.computers.map(\.leads) == [.stays, .clone])
        #expect(walk.now.computers.last?.says == String(localized: "Not found there, will be cloned"))
        try await walk.on("workbench")
        #expect(walk.now.computer === walk.workbench && walk.says == "From charm/envelope")
        // Nothing of it is left once another project is chosen.
        try await walk.find("orbit")
        try await walk.on("workbench")
        #expect(walk.draft.goals.clone?.place.shown == "ada/orbit")
    }

    @Test func onlyAPlainRefusalStopsAStart() async throws {
        let walk = try await Walk()
        defer { walk.close() }
        walk.computers[0].answers["look"] = { _ in
            #"{"version":1,"state":"refused","why":"remote: Repository not found.","signIn":"github"}"#
        }
        try await walk.find("https://github.com/ada/secret")
        #expect(walk.says == "MacBook can’t read ada/secret." && walk.press == "Sign In There… ?")
        #expect(walk.now.halves.isEmpty && walk.now.detail == "remote: Repository not found.")
        #expect(walk.now.scene.says.acts == [.details])
        walk.computers[0].answers["look"] = { _ in #"{"version":1,"state":"refused","why":"denied","signIn":""}"# }
        try await walk.find("https://git.example.com/ada/secret")
        #expect(walk.press == "Try Again ?")
        walk.computers[0].answers["look"] = { _ in #"{"version":1,"state":"silent","why":"","signIn":""}"# }
        walk.fleet.pressNewWork()
        await walk.look()
        #expect(walk.press == "Clone" && walk.says == "From git.example.com/ada/secret")
        // An empty one promises no branch.
        walk.computers[0].answers["look"] = { _ in #"{"version":1,"state":"empty","why":"","signIn":""}"# }
        try await walk.find("https://github.com/ada/hollow")
        #expect(walk.says == "From ada/hollow. Nothing is in it yet." && walk.press == "Clone")
        #expect(
            walk.places == [
                Self.half(.folder, String(localized: "It is empty, so there is no branch to start from."), chosen: true)
            ])
    }

    // MARK: A clone on its way

    @Test func clonedWithoutWordsThePageStaysAndGoesOn() async throws {
        let walk = try await Walk()
        defer { walk.close() }
        let (fleet, draft) = (walk.fleet, walk.draft)
        try await walk.find("https://github.com/ada/gum")
        fleet.pressNewWork()
        try await walk.made()
        let coming = try #require(walk.now.coming)
        #expect(fleet.newWork && walk.title == "gum" && walk.near.orders.count == 1)
        let following = Task { await fleet.follow(coming, on: walk.mac) }
        try await walk.computers[0].until { walk.now.scene.says.percent == 43 }
        #expect(walk.says == "Cloning…" && walk.now.scene.says.acts == [.stop] && draft.typing)
        // One can go on writing on the page: it starts once it is there.
        draft.words = "Run the tests"
        #expect(walk.press == "Start" && walk.now.halves.count == 2)
        fleet.act(.stop)
        try await walk.computers[0].until { walk.now.coming == nil }
        await following.value
        #expect(draft.words == "Run the tests" && walk.title == "gum" && walk.press == "Clone & Start")

        // Again, and it is there in the end: the page stands on it, and
        // nothing is asked.
        draft.words = ""
        fleet.pressNewWork()
        try await walk.made()
        let again = try #require(walk.now.coming)
        walk.near.arrives("gum", origin: "github.com/ada/gum")
        await fleet.follow(again, on: walk.mac)
        #expect(walk.says == "Cloned just now." && draft.source?.root == "/Users/ada/Developer/gum" && fleet.newWork)
        #expect(walk.press == "Start ?" && walk.button.name == nil)
    }

    @Test func aCloneThatFailedIsThePageAgainWithEverything() async throws {
        let walk = try await Walk()
        defer { walk.close() }
        let (fleet, draft) = (walk.fleet, walk.draft)
        try await walk.find("https://github.com/ada/gum/pull/812")
        fleet.pressNewWork()
        try await walk.made()
        let coming = try #require(walk.now.coming)
        #expect(coming.clone.place.pull == 812 && walk.places.last == Self.pulled)
        // Its draft of a new project is left alone.
        draft.goals.new = StartNew(computer: walk.mac.id, name: "deniz")
        walk.near.fails("gum", "The disk is full.", said: ["Read it", "Change nothing"])
        await fleet.follow(coming, on: walk.mac)
        #expect(walk.says == "Couldn’t clone it: The disk is full." && walk.press == "Clone & Start")
        #expect(draft.words == "Read it\n\nChange nothing")
        #expect(walk.places.last == Self.pulled)
        #expect(walk.now.scene.says.bad && walk.now.detail == "fatal: The disk is full.")
        #expect(draft.goals.new.name == "deniz" && walk.computers[0].asked("coming-done") == [["coming-done", "gum"]])
    }

    @Test func aSecondStartInACloneThatStartsAlreadyLeadsToTheFirst() async throws {
        let walk = try await Walk()
        defer { walk.close() }
        let (fleet, draft) = (walk.fleet, walk.draft)
        try await walk.find("https://github.com/ada/gum")
        draft.words = "Run the tests"
        #expect(walk.press == "Clone & Start")
        walk.mac.terminals[7] = Terminal(id: 7, host: walk.mac)
        fleet.pressNewWork()
        try await walk.opened(7)
        try await walk.computers[0].until { walk.mac.projects.catalog?.coming.isEmpty == false }
        fleet.startWork(
            on: walk.mac, in: try #require(walk.mac.projects.group(of: "/Users/ada/Developer/notes")?.primary))
        #expect(walk.title == "notes")
        try await walk.find("gum")
        #expect(walk.says == "gum is still being cloned." && walk.press == "Go to It ?" && walk.now.halves.isEmpty)
        fleet.pressNewWork()
        #expect(!fleet.newWork && walk.mac.selected == 7)
    }

    // MARK: Which computer

    @Test func whatStaysBehindIsSaidAndThatItMayBeThere() async throws {
        let walk = try await Walk({ walk in
            walk.near.left = #"{"version":1,"commits":2,"changed":5,"private":[{"path":".env","size":120}]}"#
        })
        defer { walk.close() }
        let (fleet, draft) = (walk.fleet, walk.draft)
        let rows = walk.now.computers
        #expect(rows.map(\.name) == ["MacBook", "workbench"] && rows[0].chosen && rows[0].says == "~/Developer/orbit")
        #expect(rows[1].says == String(localized: "Not found there, will be cloned") && rows[1].leads == .clone)
        draft.words = "Build it"
        try await walk.on("workbench")
        #expect(walk.now.computer === walk.workbench && walk.title == "orbit" && draft.words == "Build it")
        #expect(walk.says == "2 commits, 5 changed files and .env stay on MacBook." && walk.press == "Clone & Start")
        #expect(walk.now.scene.says.acts == [.alreadyThere])
        #expect(walk.places.first == Self.half(.folder, String(localized: "As pushed to \("ada/orbit")"), chosen: true))
        // Its order says what the clone will lack, and of which computer.
        walk.workbench.terminals[7] = Terminal(id: 7, host: walk.workbench)
        let order = try #require(walk.now.order?.begin)
        #expect(
            order.from
                == .init(
                    computer: "MacBook", root: "/Users/ada/Developer/orbit",
                    files: [PrivateFile(path: ".env", size: 120)]))
        // It is there already: that folder instead of a clone.
        fleet.act(.alreadyThere)
        guard case .startFrom(.folders(walk.workbench.id, .there))? = fleet.panel else {
            Issue.record("Nothing asks where it is")
            return
        }
        fleet.stand(on: "/home/ada/src/orbit", on: walk.workbench)
        #expect(walk.press == "Add & Start" && walk.now.path == "~/src/orbit")
        // And back: the menu names where it is.
        try await walk.find("orbit")
        #expect(walk.now.computer === walk.mac && walk.title == "orbit")
    }

    @Test func oneWithoutAnAddressHasAWayOn() async throws {
        let walk = try await Walk()
        defer { walk.close() }
        try await walk.find("notes")
        #expect(walk.now.computers[1].leads == .lost)
        #expect(walk.now.computers[1].says == String(localized: "Not found there"))
        try await walk.on("workbench")
        #expect(walk.says == "Not found there, and it has no address to clone from." && walk.press == "Find Folder… ?")
        #expect(walk.now.scene.says.acts == [.publish] && walk.now.halves.isEmpty)
        try await walk.on("MacBook")
        #expect(walk.title == "notes" && walk.now.computer === walk.mac && walk.draft.goals.other == nil)
        // Its computer is off: nothing is offered that cannot be done.
        try await walk.on("workbench")
        walk.mac.state = .idle
        #expect(walk.says == "MacBook is not connected, and notes has no address to clone from.")
        #expect(walk.now.scene.says.acts.isEmpty)
    }

    @Test func aComputerThatIsAwayIsConnectedFirst() async throws {
        let walk = try await Walk()
        defer { walk.close() }
        let draft = walk.draft
        walk.fleet.choose(kind: .new)
        draft.choose(computer: walk.workbench.id)
        draft.write(name: "x1")
        draft.words = "Keep this"
        walk.workbench.state = .idle
        #expect(walk.says == "Not connected." && walk.press == "Connect ?")
        #expect(walk.now.computers.last?.says == String(localized: "Not connected"))
        #expect(walk.now.computers.last?.off == true)
        walk.workbench.state = .dialing
        #expect(walk.says == "Connecting… Nothing is sent yet." && walk.press == "Connecting… ?")
        walk.workbench.state = .online
        await walk.look()
        #expect(walk.press == "Create & Start" && draft.words == "Keep this")
    }

    /// Chosen in the list it comes back by itself: they pressed a project, and
    /// that is what is meant. Where it asks for something first it waits.
    @Test func aProjectOfAComputerThatWasDisconnectedConnectsIt() async throws {
        let walk = try await Walk()
        defer { walk.close() }
        walk.workbench.state = .idle
        let away = try #require(
            walk.fleet.startFinds(for: walk.mac.id, words: "envelope").rows("envelope", .all).first)
        walk.fleet.take(away, typed: "envelope")
        #expect(walk.title == "envelope" && walk.now.computer === walk.workbench)
        #expect(walk.workbench.state != .idle && walk.fleet.panel == nil)
        walk.workbench.disconnect()
        walk.workbench.state = .login
        walk.fleet.take(away, typed: "envelope")
        #expect(walk.workbench.state == .login && walk.fleet.panel == nil)
    }

    // MARK: What is not where it was

    /// A computer is taken off this device. What was for a folder of it goes to
    /// no other computer that has none of that path, or has another one there.
    @Test func wordsForAFolderOfAComputerThatLeftGoToNoOther() async throws {
        let walk = try await Walk()
        defer { walk.close() }
        let (fleet, draft) = (walk.fleet, walk.draft)
        let left = walk.workbench.id
        fleet.choose(kind: .none)
        draft.choose(computer: left)
        draft.choose(loose: "/home/ada/Downloads/papers")
        draft.words = "Sort them"
        await walk.look()
        #expect(walk.place == "workbench ~/Downloads/papers" && walk.press == "Start")
        fleet.synchronize([walk.mac.profile])
        await walk.look()
        #expect(walk.now.computer === walk.mac && draft.words == "Sort them")
        #expect(walk.says == "The computer papers was on is no longer here. Choose another folder.")
        #expect(walk.press == "Change the Folder… ?" && walk.place == "MacBook ")
        #expect(walk.now.halves.count == 2 && walk.now.halves.allSatisfy { !$0.chosen })
        fleet.pressNewWork()
        guard case .startFrom(.folders(walk.mac.id, .loose))? = fleet.panel else {
            Issue.record("No folder was asked for")
            return
        }
        #expect(walk.computers[0].asked("temp").isEmpty && draft.sent == nil)
        // One chosen here is of this computer.
        draft.choose(loose: "/Users/ada/Downloads", on: walk.mac.id)
        #expect(walk.says == "Nothing is added to your projects." && walk.press == "Start")

        // So it is with a folder that is no project yet, and with a clone.
        let gum = StartClone(place: try #require(RepositoryPlace.pasted("github.com/ada/gum")))
        for other in [
            StartOther.folder(StartFolder(path: "/home/ada/Developer/gum")),
            .coming(StartComing(id: "gum", folder: "/home/ada/Developer/gum", title: "gum", clone: gum)),
        ] {
            draft.choose(other, on: left)
            draft.words = "Read it"
            await walk.look()
            #expect(walk.says == "The computer gum was on is no longer here. Choose another project.")
            #expect(walk.press == "Choose a Project ?" && walk.now.halves.isEmpty && walk.place == "MacBook ")
            draft.words = ""
        }
        #expect(walk.near.orders.isEmpty)
    }

    /// What can be made on any computer is made on the one that is left, and not
    /// in the place that was meant on the other.
    @Test func aPlaceOfAComputerThatLeftIsNoneOfAnother() async throws {
        let walk = try await Walk()
        defer { walk.close() }
        let (fleet, draft) = (walk.fleet, walk.draft)
        let left = walk.workbench.id
        fleet.choose(kind: .new)
        draft.choose(computer: left)
        draft.write(name: "deniz")
        draft.put(in: "/home/ada/work", leaf: "deniz")
        #expect(walk.place == "workbench ~/work/deniz")
        fleet.synchronize([walk.mac.profile])
        #expect(walk.place == "MacBook ~/Developer/deniz")
        await walk.look()
        #expect(draft.goals.new.computer == walk.mac.id && draft.goals.new.parent == nil && walk.press == "Create")
        var gum = StartClone(place: try #require(RepositoryPlace.pasted("github.com/ada/gum")))
        gum.parent = "/home/ada/work"
        fleet.choose(kind: .project)
        draft.choose(.clone(gum), on: left)
        await walk.look()
        #expect(walk.place == "MacBook ~/Developer/gum" && walk.press == "Clone")
        fleet.pressNewWork()
        try await walk.made()
        #expect(walk.near.orders.map(\.order.folder) == ["/Users/ada/Developer/gum"])
    }

    /// Nobody starts in the place of the agent that was chosen: the chip says
    /// that it is not there. An account is one computer's, and its agent stands
    /// for it elsewhere.
    @Test func anAgentThatIsNotThereIsNamed() async throws {
        let walk = try await Walk({ $0.far.agents = ["claude"] })
        defer { walk.close() }
        let draft = walk.draft
        draft.choose(agent: "codex")
        draft.words = "Look at it"
        #expect(walk.press == "Start" && !walk.now.lacks && walk.now.title == "Codex")
        try await walk.on("workbench")
        #expect(walk.now.lacks && walk.now.agent == "codex" && walk.press == "Choose an Agent… ?")
        let chip = try #require(StartChoices(walk.now))
        #expect(chip.agent == String(localized: "\("Codex") is not on \(NameWords.on("workbench"))"))
        #expect(chip.lacks && chip.program == "codex" && chip.chat == nil && chip.agents)
        #expect(walk.now.claim(slow: false) == nil)
        // Long words are not said to be too long for an agent that is not there.
        draft.words = String(repeating: "a", count: StartOrder.longest + 1)
        #expect(walk.now.stays == nil)
        draft.words = "Look at it"
        draft.choose(agent: "claude@work")
        #expect(!walk.now.lacks && walk.now.agent == "claude" && walk.press == "Clone & Start")
        #expect(StartChoices(walk.now)?.agent == "Claude Code")
        #expect(StartNow.account(for: "claude@home", there: ["codex", "claude@work"], offered: []) == "claude@work")
        #expect(StartNow.account(for: "pi", there: ["codex", "claude@work"], offered: ["codex"]) == nil)
    }

    /// A file that the words name is looked up again where they go instead. One
    /// that is not there is named, and stops nothing.
    @Test func aFileThatIsNotWhereTheWordsGoNowIsNamed() async throws {
        let walk = try await Walk()
        defer { walk.close() }
        let (fleet, draft) = (walk.fleet, walk.draft)
        walk.computers[0].answers["files"] = { words in
            words.contains("orbit") ? "README.md\nsrc/view.rs\n" : "README.md\n"
        }
        let scene = try #require(UIApplication.shared.connectedScenes.lazy.compactMap { $0 as? UIWindowScene }.first)
        let window = UIWindow(windowScene: scene)
        window.rootViewController = UIHostingController(rootView: NamesPage(fleet: fleet))
        window.isHidden = false
        defer {
            window.isHidden = true
            window.rootViewController = nil
        }
        func says(_ names: String) -> StartClaim { .stays(String(localized: "Not there: \(names)")) }
        draft.place = .folder
        draft.words = "Look at @src/view.rs, then @README.md, as @grace said."
        try await walk.computers[0].until { draft.filesNamed == ["src/view.rs", "README.md"] }
        #expect(draft.filesLost.isEmpty && walk.now.claim(slow: false) == nil)

        fleet.stand(on: "/Users/ada/Developer/notes", on: walk.mac)
        draft.place = .folder
        try await walk.computers[0].until { draft.filesLost == ["src/view.rs"] }
        #expect(walk.now.claim(slow: false) == says("@src/view.rs") && walk.press == "Start")
        // What is new and empty has none of them, and of a repository that is
        // still to come nobody knows.
        fleet.choose(kind: .new)
        draft.write(name: "deniz")
        try await walk.computers[0].until { draft.filesLost == ["src/view.rs", "README.md"] }
        #expect(walk.now.claim(slow: false) == says("@src/view.rs, @README.md"))
        fleet.choose(kind: .project)
        try await walk.find("https://github.com/ada/gum")
        try await walk.computers[0].until { draft.filesLost.isEmpty }
        // They are kept with the words, also while others are written.
        fleet.startWork(
            on: walk.mac, in: try #require(walk.mac.projects.group(of: "/Users/ada/Developer/notes")?.primary))
        #expect(draft.words.isEmpty && draft.filesNamed.isEmpty)
        try await walk.find("https://github.com/ada/gum")
        #expect(draft.words.hasPrefix("Look at") && draft.filesNamed.count == 2)
    }

    /// Of a folder that is no project nobody tells what is in it: it is looked
    /// for the names alone, and what cannot be looked into says nothing.
    @Test func namesAreLookedForInAFolderThatIsNoProject() async throws {
        #expect("Read @a/b.md, (@c) and @d/!".filesNamed == ["a/b.md", "c", "d/"])
        #expect("a@b.c @ @@x @a @a.".filesNamed == ["@x", "a"])
        var asked = [String]()
        let lost = await StartNames.lost(["a.md", "src/b.rs", "src/c.rs", "gone/d", "shut/e"], in: "/w") { folder in
            asked.append(folder)
            return ["/w": ["a.md", "src"], "/w/src": ["b.rs"], "/w/gone": []][folder]
        }
        #expect(lost == ["src/c.rs", "gone/d"] && asked == ["/w", "/w/src", "/w/gone", "/w/shut"])
        let files = await ChatFiles.of(["README.md", "src/view.rs", "../server/run.sh"])
        #expect(await files.those(of: ["src", "src/", "src/view.rs", "view.rs", "../server/run.sh"]).count == 4)
    }

    /// Written while the repository was on its way, and the page put away: it
    /// is in the project's page once that is there, and in that of the clone
    /// that failed.
    @Test func whatWasWrittenBesideACloneIsThereWhereverOneComesBack() async throws {
        let walk = try await Walk()
        defer { walk.close() }
        let (fleet, draft) = (walk.fleet, walk.draft)
        let notes = try #require(walk.mac.projects.group(of: "/Users/ada/Developer/notes")?.primary)
        func clones(_ words: String) async throws {
            try await walk.find("https://github.com/ada/gum")
            fleet.pressNewWork()
            try await walk.made()
            #expect(walk.now.coming != nil)
            draft.words = words
            // Somebody looks elsewhere, and writes there too.
            fleet.startWork(on: walk.mac, in: notes)
            #expect(draft.words.isEmpty && walk.title == "notes")
            draft.words = "Tidy up"
        }
        try await clones("Run the tests")
        walk.near.fails("gum", "The disk is full.")
        try await walk.mac.projects.update(on: walk.mac) { try await $0.projects() }
        let failed = try #require(walk.mac.projects.catalog?.coming.first)
        fleet.open(failed, on: walk.mac)
        try await walk.computers[0].until { walk.press == "Clone & Start" }
        #expect(draft.words == "Run the tests" && walk.title == "gum")
        #expect(walk.says == "Couldn’t clone it: The disk is full.")

        draft.words = ""
        fleet.startWork(on: walk.mac, in: notes)
        #expect(draft.words == "Tidy up")
        draft.words = ""
        try await clones("Run them all")
        walk.near.arrives("gum", origin: "github.com/ada/gum")
        try await walk.mac.projects.update(on: walk.mac) { try await $0.projects() }
        let gum = try #require(walk.mac.projects.group(of: "/Users/ada/Developer/gum")?.primary)
        fleet.startWork(on: walk.mac, in: gum)
        #expect(draft.words == "Run them all" && walk.title == "gum" && walk.now.goals.other == nil)
        #expect(walk.press == "Start")
        // And so what was written for a folder before it was a project.
        draft.words = ""
        draft.choose(.folder(StartFolder(path: "/Users/ada/Developer/openzip")), on: walk.mac.id)
        draft.words = "Pack it"
        fleet.startWork(on: walk.mac, in: notes)
        #expect(draft.words == "Tidy up")
        walk.near.rows.append(Self.row("openzip", root: "/Users/ada/Developer/openzip"))
        try await walk.mac.projects.update(on: walk.mac) { try await $0.projects() }
        fleet.startWork(
            on: walk.mac, in: try #require(walk.mac.projects.group(of: "/Users/ada/Developer/openzip")?.primary))
        #expect(draft.words == "Pack it" && walk.now.goals.other == nil)
    }

    @Test func anOlderMoonshipSaysSoBeforeAnythingIsPressed() async throws {
        let walk = try await Walk({ $0.far.old = true })
        defer { walk.close() }
        let (fleet, draft) = (walk.fleet, walk.draft)
        fleet.choose(kind: .new)
        draft.choose(computer: walk.workbench.id)
        draft.write(name: "deniz")
        #expect(walk.says == "workbench has an older Moonship." && walk.press == "Update It ?")
        // One that is there starts as it always did.
        try await walk.find("envelope")
        draft.words = "Go on"
        #expect(walk.says == nil && walk.press == "Start")
        // So does a Terminal in no project, and an agent there needs the new one.
        fleet.choose(kind: .none)
        draft.choose(computer: walk.workbench.id)
        #expect(walk.press == "Update It ?")
        draft.choose(agent: "")
        draft.words = ""
        #expect(walk.press == "Start")
        fleet.pressNewWork()
        try await walk.opened(100)
        #expect(walk.computers[1].opened == [[]] && walk.computers[1].asked("temp").isEmpty)
    }

    // MARK: What is half written

    @Test func whatIsHalfWrittenStaysWhereItWasLeft() async throws {
        let walk = try await Walk()
        defer { walk.close() }
        let (fleet, draft) = (walk.fleet, walk.draft)
        func add(_ name: String) throws {
            let item = try #require(walk.mac.projects.group(of: walk.near.path(name))?.primary)
            fleet.startWork(on: walk.mac, in: item)
        }
        fleet.choose(kind: .new)
        draft.write(name: "kumsal")
        draft.words = "A long one"
        try add("ledger")
        #expect(draft.words.isEmpty && walk.title == "ledger" && walk.now.kind == .project)
        fleet.choose(kind: .new)
        #expect(draft.goals.new.name == "kumsal" && draft.words == "A long one")

        // An address keeps its words, each branch of it its own, and the computer.
        try add("notes")
        try await walk.find("https://github.com/ada/gum/tree/fix/login")
        try await walk.on("workbench")
        draft.words = "Mend the sign-in"
        try add("orbit")
        #expect(draft.words.isEmpty)
        try await walk.find("https://github.com/ada/gum")
        #expect(draft.words.isEmpty)
        try await walk.find("https://github.com/ada/gum/tree/fix/login")
        #expect(draft.words == "Mend the sign-in")

        // Two that were left for one place are both there.
        draft.words = ""
        try add("orbit")
        draft.words = "A"
        try add("ledger")
        draft.words = "B"
        try await walk.find("orbit")
        #expect(draft.words == "B")
        try add("ledger")
        try add("orbit")
        #expect(draft.words == "A\n\nB")
    }

    // MARK: The first day

    @Test func withNothingThereYetTheFoundFoldersAreThere() async throws {
        let walk = try await Walk(
            { walk in
                walk.near.rows = [StartWays.row("shell", root: "/Users/ada", git: false, terminals: [1])]
                walk.near.folders = [
                    #"{"folder":"/Users/ada/Developer/openzip","git":true,"agents":["claude"],"last":1}"#
                ]
            }, alone: true)
        defer { walk.close() }
        // The computer needs a row for its one Terminal: it is no project here.
        walk.near.rows = []
        try await walk.mac.projects.update(on: walk.mac) { try await $0.projects() }
        walk.draft.choose(nil, on: walk.mac.id)
        await walk.look()
        #expect(walk.now.kind == .project && walk.title == nil && walk.press == "Choose a Project ?")
        #expect(walk.rows("") == ["openzip"])
        walk.fleet.pressNewWork()
        guard case .startFrom(.list)? = walk.fleet.panel else {
            Issue.record("The list did not open")
            return
        }
        walk.fleet.closeStart()
        try await walk.find("")
        #expect(walk.title == "openzip" && walk.press == "Add" && walk.says == "Not in your projects yet.")
        // With one computer none is named in what is said.
        walk.fleet.choose(kind: .new)
        walk.draft.write(name: "openzip")
        #expect(walk.says == "That name is taken.")
    }
}

/// The part of the page that looks up what its words name.
private struct NamesPage: View {
    let fleet: Fleet
    @State private var told: StartNames.Told?

    var body: some View {
        let now = StartNow(fleet)
        Color.clear.modifier(StartNames(now: now, asks: false, names: now.draft.words.filesNamed, told: $told))
    }
}

private final class WaysMarker {}
