import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

// The pages open over a session: whose they are, and where they stand.
@MainActor struct WorkPagesTests {
    /// A window with one computer and two sessions, the first in front.
    private func window() throws -> (Fleet, Computer, [TerminalID]) {
        let fleet = Fleet(windows: ProfileWindows())
        fleet.started = true
        fleet.locked = false
        let host = fleet.add(
            Profile(name: "Demo", endpoint: .init(host: "test.invalid", user: "fixture"), mode: .shell))
        host.state = .online
        for _ in 0..<2 { _ = host.shells.add(.init(program: nil, session: "")) }
        host.syncShells()
        fleet.show(host)
        let ids = host.terminals.keys.sorted()
        try #require(ids.count == 2)
        fleet.select(host, ids[0])
        return (fleet, host, ids)
    }

    @Test func pagesStayWithTheirSession() throws {
        let (fleet, host, ids) = try window()
        defer { fleet.shutdown() }
        fleet.open(.changes, of: ids[0], on: host)
        fleet.openPages.append(WorkRoute(.notes, ids[0], on: host))
        #expect(fleet.openPages.map(\.page) == [.changes, .notes])
        // Another session in front has none of them, and they wait for theirs.
        fleet.select(host, ids[1])
        #expect(fleet.openPages.isEmpty)
        fleet.select(host, ids[0])
        #expect(fleet.openPages.map(\.page) == [.changes, .notes])
        // Opened for another session, a page brings that one to the front.
        fleet.open(.pull, of: ids[1], on: host)
        #expect(host.selected == ids[1] && fleet.openPages.map(\.page) == [.pull])
        fleet.closePages()
        #expect(fleet.openPages.isEmpty && host.selected == ids[1])
    }

    /// What a conversation is about stands among the pages: it is there after
    /// the device folds, as Changes is.
    @Test func whatAConversationIsAboutIsAPageOfItsSession() throws {
        let (fleet, host, ids) = try window()
        defer { fleet.shutdown() }
        fleet.open(.about(.context), of: ids[0], on: host)
        #expect(fleet.openPages.map(\.page) == [.about(.context)])
        fleet.select(host, ids[1])
        #expect(fleet.openPages.isEmpty)
        fleet.select(host, ids[0])
        #expect(fleet.openPages.map(\.page) == [.about(.context)])
        // Its row of what the conversation changed goes there in its place.
        fleet.open(.changes, of: ids[0], on: host)
        #expect(fleet.openPages.map(\.page) == [.changes])
    }

    /// The list beside a session goes and comes by its sign, and the next
    /// window begins as this one was left. With no session it is there.
    @Test func aListThatWasPutAwayStaysAwayFromItsSession() throws {
        let (fleet, host, ids) = try window()
        let left = UserDefaults.standard.object(forKey: "list-away")
        defer {
            UserDefaults.standard.set(left, forKey: "list-away")
            fleet.shutdown()
        }
        fleet.resize(true)
        fleet.putList(away: false)
        #expect(!fleet.workAlone && fleet.visibility == .all)
        fleet.putList(away: true)
        #expect(fleet.workAlone && fleet.visibility == .detailOnly)
        let next = Fleet(windows: ProfileWindows())
        defer { next.shutdown() }
        #expect(next.listAway && !next.workAlone)
        // Another session finds it as it was left, and none has it there.
        fleet.select(host, ids[1])
        #expect(fleet.workAlone)
        host.selected = nil
        #expect(!fleet.workAlone && fleet.listAway)
        fleet.select(host, ids[0])
        #expect(fleet.workAlone)
        // A place that is left and come back to is as it was; notifications are gone to for their list.
        fleet.go(to: .more)
        fleet.go(to: .agents)
        #expect(fleet.workAlone)
        fleet.go(to: .inbox)
        #expect(!fleet.workAlone && fleet.visibility == .all)
        // The system says so too, which is nobody's wish: past them it is away as it was left.
        fleet.putList(away: false)
        fleet.settleList()
        #expect(!fleet.workAlone)
        fleet.go(to: .agents)
        #expect(fleet.workAlone && fleet.listAway && fleet.visibility == .detailOnly)
        // Put away and brought back beside them, it is there anywhere.
        fleet.go(to: .inbox)
        fleet.putList(away: true)
        #expect(fleet.workAlone && fleet.visibility == .detailOnly)
        fleet.putList(away: false)
        fleet.go(to: .agents)
        #expect(!fleet.workAlone && !fleet.listAway && fleet.visibility == .all)
        fleet.putList(away: true)
        // The search is the list's.
        fleet.workspaceKeys().first { $0.input == "p" }?.action()
        #expect(!fleet.listAway && fleet.visibility == .all && fleet.searchRequested == 1)
    }

    /// What the system does to the list as the window folds or turns is nobody's
    /// wish, however late a busy phone comes to look at it: the list stays, and
    /// the next window begins with it. In a window that stands, a person did it.
    @Test func whatBecomesOfTheListAsTheWindowTurnsIsNobodysWish() async throws {
        let (fleet, _, _) = try window()
        let left = UserDefaults.standard.object(forKey: "list-away")
        defer {
            UserDefaults.standard.set(left, forKey: "list-away")
            fleet.shutdown()
        }
        fleet.resize(true)
        fleet.putList(away: false)
        fleet.resized = .now
        await fleet.hear(of: .detailOnly) { try? await Task.sleep(for: .milliseconds(1100)) }.value
        #expect(!fleet.listAway && fleet.visibility == .all)
        // It folds only after it was told.
        fleet.resized = .now - .seconds(2)
        await fleet.hear(of: .detailOnly) { fleet.resized = .now }.value
        #expect(!fleet.listAway && fleet.visibility == .all)
        fleet.resized = .now - .seconds(2)
        await fleet.hear(of: .detailOnly) {}.value
        #expect(fleet.listAway && fleet.visibility == .detailOnly)
    }

    @Test func aWideColumnShowsWhatItCanAndTheRestStandsOverTheSession() throws {
        let (fleet, host, ids) = try window()
        let settings = Preferences.shared
        let (column, tool) = (settings.column, settings.tool)
        defer {
            (settings.column, settings.tool) = (column, tool)
            fleet.shutdown()
        }
        settings.column = false
        fleet.pagesInColumn = true
        fleet.open(.pull, of: ids[0], on: host)
        #expect(fleet.openPages.isEmpty && host.inspectorTool == .pull && settings.column)
        // Of several repositories the one asked for stands over the request
        // of the chosen one; that one itself has nothing over it.
        let (web, server) = (Data("web".utf8), Data("server".utf8))
        fleet.open(.pull, of: ids[0], on: host, in: server)
        #expect(host.pullAsked.over(ids[0], showing: web) == server && host.pullAsked.over(ids[1], showing: web) == nil)
        #expect(host.pullAsked.over(ids[0], showing: server) == nil)
        let first = host.pullAsked
        fleet.open(.pull, of: ids[0], on: host, in: server)
        #expect(host.pullAsked != first)
        fleet.open(.pull, of: ids[0], on: host)
        #expect(host.pullAsked.over(ids[0], showing: web) == nil)
        // One file's changes stand over all of them, until those are asked for.
        fleet.open(.diff("src/db.py", of: nil), of: ids[0], on: host, in: server)
        #expect(fleet.openPages.isEmpty && host.inspectorTool == .changes)
        #expect(host.diffAsked.over(ids[0]) == WorkRoute(.diff("src/db.py", of: nil), ids[0], on: host, in: server))
        #expect(host.diffAsked.over(ids[1]) == nil)
        let diff = host.diffAsked
        fleet.open(.diff("src/db.py", of: nil), of: ids[0], on: host, in: server)
        #expect(host.diffAsked != diff)
        fleet.open(.changes, of: ids[0], on: host)
        #expect(host.inspectorTool == .changes && host.diffAsked.over(ids[0]) == nil)
        // A chat's About too, at the part asked for; no other session's.
        fleet.open(.about(.context), of: ids[0], on: host)
        #expect(fleet.openPages.isEmpty && host.inspectorTool == .about)
        #expect(host.aboutAsked.part(of: ids[0]) == .context && host.aboutAsked.part(of: ids[1]) == nil)
        // Its sub-agents stand over it there, also as they are asked for once more.
        fleet.open(.agents, of: ids[0], on: host)
        let asked = host.aboutAsked
        #expect(fleet.openPages.isEmpty && asked.over(ids[0]) == .agents && asked.over(ids[1]) == nil)
        fleet.open(.agents, of: ids[0], on: host)
        #expect(host.aboutAsked != asked && host.aboutAsked.over(ids[0]) == .agents)
        fleet.open(.notes, of: ids[0], on: host)
        #expect(fleet.openPages.map(\.page) == [.notes] && host.inspectorTool == .about)
    }
}
