import Foundation
import MoonshipBridge
import UIKit
import XCTest

@testable import Moonship

/// A person arranges a computer's list, with the finger, from the menus of its
/// rows and by VoiceOver: what the computer is asked, once and in turn, and
/// what is said where it was not done.
@MainActor final class ArrangingTests: XCTestCase {
    /// What the list of the computer is, from the top down: projects by their
    /// names, those of a group in it. It is changed as the Core changes it.
    private final class Order {
        enum Top: Equatable {
            case project(String)
            case group(id: String, name: String, colour: String, [String])
        }
        var tops: [Top] = [
            .project("shop"), .group(id: "work", name: "Work", colour: "blue", ["orbit", "atlas"]), .project("notes"),
        ]
        /// The Terminals open in each project.
        var open = ["shop": [1], "orbit": [2], "atlas": [3]]
        /// It keeps no order of a person's.
        var older = false

        var told: String {
            var rows = [String]()
            var groups = [String]()
            func row(_ name: String) {
                rows.append(
                    #"""
                    {"id":"\#(name)","project":"\#(name)","root":"/w/\#(name)","name":"\#(name)","folder":"/w/\#(name)",
                    "branch":"main","terminals":\#(open[name] ?? []),"git":true}
                    """#)
            }
            for top in tops {
                switch top {
                case .project(let name): row(name)
                case .group(let id, let name, let colour, let projects):
                    projects.forEach(row)
                    let roots = projects.map { #""/w/\#($0)""# }.joined(separator: ",")
                    groups.append(#"{"id":"\#(id)","name":"\#(name)","color":"\#(colour)","projects":[\#(roots)]}"#)
                }
            }
            let words = older ? "" : #""projectOrder":true,"groups":[\#(groups.joined(separator: ","))],"#
            return #"{"version":1,"agents":[],"workspaceTasks":true,\#(words)"workspaces":[\#(rows.joined(separator: ","))]}"#
        }

        /// Puts a project of no group, or a group, beside another one.
        func place(_ words: [String]) -> String {
            let at = { (word: String) in
                self.tops.firstIndex { top in
                    switch top {
                    case .project(let name): "/w/" + name == word
                    case .group(let id, _, _, _): id == word
                    }
                }
            }
            guard let from = at(words[1]) else { return "This group is not in the list any more. Refresh Projects." }
            let top = tops.remove(at: from)
            guard let to = at(words[3]) else { return "This project is not in Moonship. Refresh Projects." }
            tops.insert(top, at: words[2] == "after" ? to + 1 : to)
            return told
        }
    }

    private func stage(_ order: Order) async throws -> Stage {
        let stage = try await Stage(["list": { _ in order.told }, "order": { order.place($0) }])
        let host = stage.host
        let open = order.open.values.joined().map(TerminalID.init).sorted()
        for id in open where id != 1 {
            var facts = Facts(id: id)
            (facts.program, facts.app, facts.status, facts.title) = ("claude", "claude-code", id == 3 ? "blocked" : "idle", "Agent \(id)")
            host.facts[id] = facts
            host.terminals[id] = Terminal(id: id, host: host)
        }
        host.layout.rows = open.map { .terminal($0) }
        host.projects.arrange(on: host)
        stage.fleet.compactColumn = .sidebar
        return stage
    }

    private func arranger(_ stage: Stage, _ marking: ListMarking) -> ListArranger {
        let host = stage.host
        return ListArranger(host: host, fleet: stage.fleet, marking: marking) { ListPage(host.entries) }
    }

    /// The field of the question, once that stands: while it comes, the
    /// system does not follow what is written in it.
    private func standing(_ stage: Stage, line: UInt = #line) async throws -> UITextField {
        let field = try await stage.question(line: line)
        try await stage.until("It does not stand", line: line) { stage.over?.isBeingPresented == false }
        return field
    }

    func testTwoMovesGoInTurnEachPastWhatStandsThereByThen() async throws {
        let order = Order()
        let stage = try await stage(order)
        defer { stage.close() }
        let marking = ListMarking()
        let arranger = arranger(stage, marking)
        arranger.move(.project("/w/shop"), up: false)
        arranger.move(.project("/w/shop"), up: false)
        // At the end there is nothing to move it past, and nothing is asked.
        arranger.move(.project("/w/shop"), up: false)
        arranger.move(.group("work"), up: false)
        try await stage.until("It was not moved") { stage.computer.asked("order").count == 3 }
        XCTAssertEqual(
            stage.computer.asked("order"),
            [
                ["order", "/w/shop", "after", "work"], ["order", "/w/shop", "after", "/w/notes"],
                ["order", "work", "after", "/w/notes"],
            ])
        try await stage.until("The list is as it was") {
            stage.host.entries.map(\.project) == ["notes", "orbit", "atlas", "shop"]
        }
        XCTAssertNil(marking.said)
    }

    /// The menu of a row that was held stays the one that was opened, whatever
    /// the list is told of other rows and of this one: made anew under a finger
    /// it would lose the press, and an agent at work has news all the time.
    func testTheMenuOfARowStaysAsItWasOpenedWhateverTheListIsTold() async throws {
        let stage = try await stage(Order())
        defer { stage.close() }
        let host = stage.host
        host.layout.list = ListState()
        let page = ListPage(host.entries)
        let rows = page.rows.filter { row in
            switch row.kind {
            case .group: true
            case .project: ["shop", "orbit"].contains(page.entries[row.entry].project)
            default: false
            }
        }
        XCTAssertEqual(rows.count, 3, "\(page.rows.map(\.id))")
        var doors = [UIControl]()
        for (at, row) in rows.enumerated() {
            stage.fleet.moving.lift(ListPlace(host: host.id, row: row.id))
            stage.fleet.moving.rest()
            // Those of the row before are there until the list is drawn again.
            try await stage.until("Nothing opens the menu of \(row.id)") {
                !stage.rowDoors.isEmpty && !stage.rowDoors.contains(where: doors.contains)
            }
            doors = stage.rowDoors
            let door = try XCTUnwrap(doors.last)
            door.performPrimaryAction()
            try await stage.until("The menu of \(row.id) does not open") { stage.menuRows.count > 1 }
            try await Task.sleep(for: .milliseconds(600))
            let opened = stage.menuRows

            // An agent says something, another row is put away, another one is
            // mute, and the computer's list is read again.
            host.facts[3]?.message = "News \(at)"
            host.layout.list?.marks[.terminal(TerminalID(90 + at))] = RowMark(put: .done, at: 1, why: .person)
            host.layout.list?.muted.insert("\(90 + at)")
            host.projects.refresh(on: host)
            try await Task.sleep(for: .milliseconds(400))
            let now = stage.menuRows
            XCTAssertTrue(
                !now.isEmpty && now.isSubset(of: opened), "The menu of \(row.id) was made anew: \(opened) \(now)")

            for menu in door.interactions.compactMap({ $0 as? UIContextMenuInteraction }) { menu.dismissMenu() }
            try await stage.until("The menu of \(row.id) does not close") { stage.menuRows.isEmpty }
        }
    }

    /// What there is to say of the computers comes in over all of the list and
    /// moves it down: not under a finger, nor while a row is in the hand. Once
    /// the hand is gone it is there.
    func testTheLineOverTheListWaitsWhileAPersonHasAHandOnIt() async throws {
        let passed = Preferences.shared.passed
        defer { Preferences.shared.passed = passed }
        let stage = try await stage(Order())
        defer { stage.close() }
        let (fleet, host) = (stage.fleet, stage.host)
        host.layout.list = ListState()
        let page = ListPage(host.entries)
        let row = try XCTUnwrap(page.rows.first { row in if case .project = row.kind { true } else { false } })
        XCTAssertNil(fleet.standNetwork("three", on: host))
        try await stage.until("It does not come") { stage.has("network-more") }

        func waits(_ what: String, _ hand: () async throws -> Void, gone: () async throws -> Void) async throws {
            fleet.pass(try XCTUnwrap(fleet.offering))
            try await stage.until("It stays") { !stage.has("network-more") }
            try await hand()
            Preferences.shared.passed = []
            XCTAssertNotNil(fleet.offering)
            try await Task.sleep(for: .milliseconds(700))
            XCTAssertFalse(stage.has("network-more"), what)
            try await gone()
            try await stage.until("It does not come after that: " + what) { stage.has("network-more") }
        }
        try await waits("A finger is on the list") {
            fleet.moving.touched = true
        } gone: {
            fleet.moving.touched = false
        }
        let place = ListPlace(host: host.id, row: row.id)
        try await waits("A row is in the hand") {
            fleet.moving.lift(place)
        } gone: {
            fleet.moving.rest()
        }
    }

    /// What was let go of somewhere stands there at once, and stays as the
    /// computer's own list has it there. Where it is not done it goes back,
    /// and that is said.
    func testWhatIsLetGoOfStandsThereAtOnceAndGoesBackWhereItIsNotDone() async throws {
        let order = Order()
        let stage = try await stage(order)
        defer { stage.close() }
        let marking = ListMarking()
        let arranger = arranger(stage, marking)
        func names() -> [String] {
            let page = stage.fleet.moving.page(of: stage.host.id) { ListPage(stage.host.entries) }
            return page.rows.compactMap { row in
                switch row.kind {
                case .group: row.group?.name
                case .project: page.entries[row.entry].project
                default: nil
                }
            }
        }
        XCTAssertEqual(names(), ["shop", "Work", "orbit", "atlas", "notes"])
        // The computer takes its time.
        stage.computer.answers["order"] = { _ in nil }
        arranger.land(.project("/w/shop"), .after(.project("/w/orbit")))
        XCTAssertEqual(names(), ["Work", "orbit", "shop", "atlas", "notes"])
        try await stage.until("It is not asked") {
            stage.computer.asked("order") == [["order", "/w/shop", "after", "/w/orbit"]]
        }
        order.tops = [.group(id: "work", name: "Work", colour: "blue", ["orbit", "shop", "atlas"]), .project("notes")]
        stage.computer.answers["order"] = { _ in order.told }
        stage.computer.release()
        try await stage.until("The list is as it was") {
            stage.host.entries.map(\.project) == ["orbit", "shop", "atlas", "notes"]
        }
        XCTAssertEqual(names(), ["Work", "orbit", "shop", "atlas", "notes"])
        XCTAssertNil(marking.said)

        let why = "This group is not in the list any more. Refresh Projects."
        stage.computer.answers["groups"] = { _ in why }
        arranger.land(.project("/w/notes"), .into(.group("work")))
        XCTAssertEqual(names(), ["Work", "orbit", "shop", "atlas", "notes"])
        XCTAssertEqual(
            stage.fleet.moving.page(of: stage.host.id) { ListPage(stage.host.entries) }.group(
                over: .project("/w/notes")), "work")
        try await stage.until("It is not said") { marking.said?.words == ChatWords.local(why) }
        XCTAssertNil(
            stage.fleet.moving.page(of: stage.host.id) { ListPage(stage.host.entries) }.group(
                over: .project("/w/notes")))
        XCTAssertEqual(stage.computer.asked("groups"), [["groups", "put", "/w/notes", "work"]])
        // Where it was, nothing is asked.
        arranger.land(.project("/w/notes"), .home)
        // With another project it makes a group, once that has a name.
        arranger.land(.project("/w/notes"), .into(.project("/w/shop")))
        XCTAssertEqual(stage.fleet.panel?.id, Panel.name(.newGroup(stage.host.id, ["/w/shop", "/w/notes"])).id)
        XCTAssertEqual(stage.computer.asked("groups").count, 1)
        stage.fleet.panel = nil
    }

    /// An agent goes among those of its folder as its tab does, by the place
    /// this has among the others then.
    func testAnAgentsTabIsMovedBesideAnothers() async throws {
        let order = Order()
        order.open["orbit"] = [2, 4, 5]
        let stage = try await stage(order)
        defer { stage.close() }
        let marking = ListMarking()
        let arranger = arranger(stage, marking)
        func agents() -> [TerminalID] {
            let page = stage.fleet.moving.page(of: stage.host.id) { ListPage(stage.host.entries) }
            return page.rows.compactMap { row in
                guard case .agent(let n) = row.kind, page.entries[row.entry].project == "orbit" else { return nil }
                return page.entries[row.entry].agents[n].id
            }
        }
        XCTAssertEqual(agents(), [2, 4, 5])
        arranger.land(.agent(2), .after(.agent(4)))
        XCTAssertEqual(agents(), [4, 2, 5])
        // The tabs are 1, 3, 4, 5 without it.
        try await stage.until("It is not asked") { stage.computer.moved == [[2, 4]] }
        stage.host.layout.rows = [1, 3, 4, 2, 5].map { .terminal($0) }
        stage.host.projects.arrange(on: stage.host)
        XCTAssertEqual(agents(), [4, 2, 5])
        // A step up, which the first of the folder has none of.
        arranger.move(.agent(5), up: true)
        arranger.move(.agent(4), up: true)
        try await stage.until("It is not asked") { stage.computer.moved == [[2, 4], [5, 4]] }
        XCTAssertNil(marking.said)

        stage.computer.movesNone = "no terminal 5"
        stage.host.layout.rows = [1, 3, 4, 5, 2].map { .terminal($0) }
        stage.host.projects.arrange(on: stage.host)
        arranger.land(.agent(5), .before(.agent(4)))
        XCTAssertEqual(agents(), [5, 4, 2])
        try await stage.until("It is not said") { marking.said?.words == ChatWords.local("no terminal 5") }
        XCTAssertEqual(agents(), [4, 5, 2])
        // A computer that keeps no order of projects moves its tabs all the same.
        XCTAssertNil(arranger.refusal(of: .agent(4)))
        order.older = true
        stage.host.projects.refresh(on: stage.host)
        try await stage.until("The list is not read") { stage.host.projects.catalog?.arranges == false }
        XCTAssertNil(arranger.refusal(of: .agent(4)))
        XCTAssertEqual(arranger.refusal(of: .project("/w/shop")), .older)
        stage.host.disconnect()
        XCTAssertEqual(arranger.refusal(of: .agent(4)), .away)
        XCTAssertEqual(arranger.refusal(of: .project("/w/shop")), .away)
    }

    /// An answer that is lost leaves open whether it was done: it is not
    /// asked again, by nothing, and what waited behind it is let go of.
    func testAMoveWithoutAnAnswerIsNotSentAgain() async throws {
        let order = Order()
        let stage = try await stage(order)
        defer { stage.close() }
        let marking = ListMarking()
        let arranger = arranger(stage, marking)
        stage.computer.answers["order"] = { _ in nil }
        arranger.move(.project("/w/shop"), up: false)
        try await stage.until("It is not asked") { stage.computer.asked("order").count == 1 }
        stage.host.disconnect()
        let unanswered = ArrangeIssue.unanswered.words("Office")
        try await stage.until("Nothing is said of it") { marking.said?.words == unanswered }
        XCTAssertNil(marking.said?.undo)

        // Away, nothing is asked, and it is said why.
        arranger.move(.project("/w/shop"), up: false)
        try await stage.until("It is not said") { marking.said?.words == ArrangeIssue.away.words("Office") }

        // What waited for the answer goes with the connection it was asked on.
        try await stage.computer.connect()
        stage.host.projects.refresh(on: stage.host)
        try await stage.until("The list is not there") { stage.host.projects.catalog?.arranges == true }
        marking.said = nil
        arranger.move(.project("/w/shop"), up: false)
        arranger.move(.group("work"), up: true)
        try await stage.until("It is not asked") { stage.computer.asked("order").count == 2 }
        try await stage.reach()
        try await stage.until("Nothing is said of it") { marking.said != nil }
        try await Task.sleep(for: .milliseconds(300))
        XCTAssertEqual(stage.computer.asked("order").count, 2)
    }

    func testWhyItWasNotDoneIsSaidInThePhonesWords() async throws {
        let order = Order()
        let stage = try await stage(order)
        defer { stage.close() }
        let marking = ListMarking()
        let arranger = arranger(stage, marking)
        let why = "This group is not in the list any more. Refresh Projects."
        stage.computer.answers["groups"] = { _ in why }
        try await stage.until("The group is not there") { !arranger.groups.isEmpty }
        let lists = stage.computer.asked("list").count
        arranger.apart(try XCTUnwrap(arranger.groups.first))
        try await stage.until("It is not said") { marking.said != nil }
        XCTAssertEqual(marking.said?.words, ChatWords.local(why))
        XCTAssertNil(marking.said?.undo)
        // The list it was asked of was not that of now: it is read.
        try await stage.until("The list is not read") { stage.computer.asked("list").count > lists }
        XCTAssertEqual(stage.computer.asked("groups"), [["groups", "apart", "work"]])

        // Into the group it is in, nothing goes; elsewhere it does.
        arranger.put("/w/orbit", in: "work")
        arranger.put("/w/notes", in: nil)
        arranger.put("/w/notes", in: "work")
        arranger.put("/w/orbit", in: nil)
        arranger.recolour("work", "pink")
        arranger.recolour("work", nil)
        try await stage.until("It is not asked") { stage.computer.asked("groups").count == 5 }
        XCTAssertEqual(
            stage.computer.asked("groups").dropFirst().map { $0.dropFirst().joined(separator: " ") },
            ["put /w/notes work", "put /w/orbit none", "color work pink", "color work none"])

        // A computer of before is asked nothing.
        order.older = true
        stage.host.projects.refresh(on: stage.host)
        try await stage.until("The list is not read") { stage.host.projects.catalog?.arranges == false }
        XCTAssertFalse(arranger.ready)
        XCTAssertTrue(arranger.groups.isEmpty)
        marking.said = nil
        arranger.say(.older)
        XCTAssertEqual(marking.said?.words, ArrangeIssue.older.words("Office"))
        XCTAssertTrue(marking.said?.words.contains("Office") == true)
        marking.said = nil
        arranger.move(.project("/w/shop"), up: false)
        try await stage.until("It is not said") { marking.said?.words == ArrangeIssue.older.words("Office") }
        XCTAssertEqual(stage.computer.asked("order"), [])
    }

    /// That a group was taken apart is said, and Undo makes it again: with
    /// its name and its colour, of those of its projects that went into no
    /// other since.
    func testAGroupTakenApartIsMadeAgainByUndo() async throws {
        let order = Order()
        let stage = try await stage(order)
        defer { stage.close() }
        let marking = ListMarking()
        let arranger = arranger(stage, marking)
        try await stage.until("The group is not there") { !arranger.groups.isEmpty }
        let work = try XCTUnwrap(arranger.groups.first)
        stage.computer.answers["groups"] = { words in
            switch words[1] {
            case "apart":
                order.tops = [
                    .project("shop"), .project("orbit"), .group(id: "side", name: "Side", colour: "red", ["atlas"]),
                    .project("notes"),
                ]
            case "new": order.tops[1] = .group(id: "again", name: words[2], colour: "green", ["orbit"])
            default: order.tops[1] = .group(id: words[2], name: "Work", colour: words[3], ["orbit"])
            }
            return order.told
        }
        arranger.apart(work)
        try await stage.until("It is not said") { marking.said?.undo != nil }
        XCTAssertEqual(marking.said?.words, String(localized: "Taken apart. Its projects stay where they are."))
        XCTAssertEqual(arranger.groups.map(\.name), ["Side"])
        marking.said?.undo?()
        XCTAssertNil(marking.said)
        try await stage.until("It is not made again") { arranger.groups.first { $0.name == "Work" }?.colour == "blue" }
        XCTAssertEqual(
            stage.computer.asked("groups").map { $0.dropFirst().joined(separator: " ") },
            ["apart work", "new Work /w/orbit", "color again blue"])
        XCTAssertNil(marking.said)
    }

    /// A press on a group's heading folds it on this phone alone; folded, its
    /// sign goes to the agent in it that waits, whose row stays in sight.
    func testAGroupFoldsOnThisPhone() async throws {
        let folded = UserDefaults.standard.string(forKey: "folded-projects")
        defer { UserDefaults.standard.set(folded, forKey: "folded-projects") }
        UserDefaults.standard.removeObject(forKey: "folded-projects")
        let stage = try await stage(Order())
        defer { stage.close() }
        try await stage.until("The group has no heading") { stage.takes("group-Work") }
        XCTAssertTrue(stage.takes("workspace-row-orbit") && stage.takes("workspace-row-atlas"))
        XCTAssertFalse(stage.takes("sign-Work"))
        try await stage.press("group-Work")
        try await stage.until("It is not folded") { !stage.takes("workspace-row-orbit") }
        XCTAssertTrue(stage.takes("workspace-row-atlas") && stage.takes("workspace-row-notes"))
        XCTAssertEqual(UserDefaults.standard.string(forKey: "folded-projects"), stage.host.id.uuidString + "\twork")
        try await stage.press("sign-Work")
        try await stage.until("The sign does not go to the agent that waits") { stage.host.selected == 3 }
        stage.fleet.compactColumn = .sidebar
        try await stage.press("group-Work")
        try await stage.until("It is still folded") { stage.takes("workspace-row-orbit") }
        XCTAssertFalse(stage.computer.asked.contains { ["order", "groups", "settings"].contains($0.first) })
    }

    /// The name of a new group is asked for, and stays in its question while
    /// it cannot be: what another group is called, or what the computer did
    /// not take.
    func testANewGroupsNameStaysInItsQuestionUntilItCanBe() async throws {
        let order = Order()
        let stage = try await stage(order)
        defer { stage.close() }
        let (fleet, host) = (stage.fleet, stage.host)
        let asked = NameAsked.newGroup(host.id, ["/w/shop"])
        let taken = ChatWords.local(ArrangeIssue.taken)
        let create = String(localized: "Create")
        func alert() throws -> UIAlertController { try XCTUnwrap(stage.over as? UIAlertController) }
        func offers() -> Bool? { (stage.over as? UIAlertController)?.actions.first { $0.title == create }?.isEnabled }

        fleet.panel = .name(asked)
        let field = try await standing(stage)
        XCTAssertEqual(field.text, "")
        XCTAssertEqual(offers(), false)
        try await stage.write(" work ", in: field)
        try await stage.until("Nothing says that the name is taken") { (try? alert().message) == taken }
        XCTAssertEqual(offers(), false)
        try await stage.write("Side", in: field)
        try await stage.until("It cannot be the name") { offers() == true }
        XCTAssertNotEqual(try alert().message, taken)

        // Meanwhile another device made one of that name.
        stage.computer.answers["groups"] = { _ in ArrangeIssue.taken }
        try await stage.answer(alert(), create)
        try await stage.until("It is not asked") { stage.computer.asked("groups") == [["groups", "new", "Side", "/w/shop"]] }
        let again = try await standing(stage)
        XCTAssertEqual(again.text, "Side")
        try await stage.until("Nothing says why it comes again") { (try? alert().message) == taken }
        XCTAssertEqual(offers(), false)
        XCTAssertNil(fleet.notice)
        try await stage.write("Shops", in: again)
        try await stage.until("It cannot be the name") { offers() == true }
        XCTAssertNotEqual(try alert().message, taken)
        stage.computer.answers["groups"] = { words in
            order.tops[0] = .group(id: "new", name: words[2], colour: "green", ["shop"])
            return order.told
        }
        try await stage.answer(alert(), create)
        try await stage.until("The group is not in the list") { host.projects.catalog?.groups.map(\.name) == ["Shops", "Work"] }
        try await stage.until("The question is still there") { stage.over == nil && fleet.panel == nil && fleet.forms.asking == nil }
        XCTAssertNil(fleet.forms[asked.field])
        XCTAssertEqual(stage.computer.asked("groups").last, ["groups", "new", "Shops", "/w/shop"])
    }

    /// A group is called anew by its id; its own name in other letters is no
    /// other group's, and one that goes meanwhile takes its question along.
    func testAGroupIsCalledAnew() async throws {
        let order = Order()
        order.tops.append(.group(id: "side", name: "Side", colour: "", ["kite"]))
        let stage = try await stage(order)
        defer { stage.close() }
        let (fleet, host) = (stage.fleet, stage.host)
        let rename = String(localized: "Rename")
        stage.computer.answers["groups"] = { words in
            order.tops[1] = .group(id: "work", name: words[3], colour: "blue", ["orbit", "atlas"])
            return order.told
        }
        fleet.panel = .name(.group(host.id, "work"))
        let field = try await standing(stage)
        XCTAssertEqual(field.text, "Work")
        try await stage.write("SIDE", in: field)
        try await stage.until("Nothing says that the name is taken") {
            (stage.over as? UIAlertController)?.message == ChatWords.local(ArrangeIssue.taken)
        }
        try await stage.write("WORK", in: field)
        try await stage.until("It cannot be the name") {
            (stage.over as? UIAlertController)?.actions.first { $0.title == rename }?.isEnabled == true
        }
        try stage.press(rename, of: XCTUnwrap(stage.over as? UIAlertController))
        try await stage.until("It is called as before") { host.projects.catalog?.groups.first?.name == "WORK" }
        XCTAssertEqual(stage.computer.asked("groups"), [["groups", "rename", "work", "WORK"]])

        try await stage.until("The question is still there") { stage.over == nil && fleet.panel == nil && fleet.forms.asking == nil }
        fleet.panel = .name(.group(host.id, "side"))
        _ = try await standing(stage)
        order.tops.removeLast()
        host.projects.refresh(on: host)
        try await stage.until("It is still asked") { fleet.panel == nil && stage.over == nil }
        XCTAssertNil(fleet.notice)
    }
}
