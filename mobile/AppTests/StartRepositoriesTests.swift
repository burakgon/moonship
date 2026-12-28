import Foundation
import SwiftUI
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// New work in a project with several repositories: which get the branch,
/// where it starts in each, and what is said of it. By the examples of what a
/// computer tells, which Android's tests read too.
extension NewWorkRules {
    private var english: Bundle { Bundle(for: Here.self) }
    private var turkish: Bundle {
        get throws { try #require(Bundle.main.path(forResource: "tr", ofType: "lproj").flatMap(Bundle.init(path:))) }
    }
    private func id(_ at: Int) -> String { String(format: "%032x", at) }
    private func key(_ at: Int) -> String { String(format: "%064x", at) }

    /// The page of new work for a row of a list, with nothing read yet.
    private func page(
        _ name: String = "beside", row at: Int = 0, _ change: (inout [[String: Any]]) -> Void = { _ in }
    ) throws -> (fleet: Fleet, host: Computer, source: ProjectWorkspace) {
        let fleet = Fleet(windows: ProfileWindows())
        let host = fleet.add(Profile(name: "Studio", endpoint: .init(host: "private.invalid", user: "me")))
        host.state = .online
        fleet.focused = host.id
        var list = try Told.repositories("lists", name)
        var rows = try #require(list["workspaces"] as? [[String: Any]])
        change(&rows)
        list["workspaces"] = rows
        host.projects.take(try ProjectCatalog(reading: Data(Told.text(list).utf8)), on: host)
        let source = try #require(host.projects.catalog?.workspaces[at])
        fleet.openPage(of: source, on: host)
        fleet.startDraft.place = .main
        return (fleet, host, source)
    }

    /// Where new branches can start, as the computer tells it, with a change
    /// made to it.
    private func bases(
        _ name: String = "bases", on row: ProjectWorkspace, _ change: (inout [String: Any]) -> Void = { _ in }
    ) throws -> ProjectBases {
        var told = try Told.repositories("works", name)
        change(&told)
        let decoder = JSONDecoder()
        // As the ids of the list are read: they are of one connection.
        decoder.userInfo[try #require(CodingUserInfoKey(rawValue: "projectConnection"))] = row.id.connection
        return try decoder.decode(ProjectBases.self, from: Data(Told.text(told).utf8))
    }

    /// The same, read by the page.
    private func read(
        _ name: String = "bases", on page: (fleet: Fleet, host: Computer, source: ProjectWorkspace),
        _ change: (inout [String: Any]) -> Void = { _ in }
    ) throws -> StartNow {
        var branches = StartDraft.Branches(
            page.source, on: page.host.id, try bases(name, on: page.source, change))
        branches.naming = .usual
        page.fleet.startDraft.branches = branches
        return StartNow(page.fleet)
    }

    /// Changes one of the repositories in an answer.
    private func at(_ at: Int, _ what: @escaping (inout [String: Any]) -> Void) -> (inout [String: Any]) -> Void {
        { told in
            var all = told["repositories"] as? [[String: Any]] ?? []
            what(&all[at])
            told["repositories"] = all
        }
    }

    /// Leaves the rows of a folder without Git one repository.
    private static let webAlone: (inout [[String: Any]]) -> Void = { rows in
        for at in rows.indices {
            let all = rows[at]["repositories"] as? [[String: Any]]
            rows[at]["repositories"] = all?.filter { $0["name"] as? String == "web" }
        }
    }

    /// One whose first commit is not made.
    private static let unborn: (inout [String: Any]) -> Void = { one in
        (one["from"], one["here"], one["ticked"]) = (nil, nil, false)
        one["why"] = "Make the first commit there to start branches."
    }

    /// The project with three more beside its first two, each ready to start
    /// from the branch that is named for it.
    private func five(_ base: @escaping (Int) -> String = { _ in "main" }) throws -> (page: Fleet, now: StartNow) {
        let names = ["part1", "part2", "part3"]
        let page = try page { rows in
            rows[0]["repositories"] =
                (rows[0]["repositories"] as? [[String: Any]] ?? [])
                + names.enumerated().map { at, name in
                    [
                        "id": self.id(0x10 + at), "name": name, "at": "../" + name, "folder": "/home/dev/" + name,
                        "source": "/home/dev/" + name, "branch": "main",
                    ]
                }
        }
        let now = try read(on: page) { told in
            var all = told["repositories"] as? [[String: Any]] ?? []
            all.removeLast()
            let main = all[0]["from"] as? [String: Any] ?? [:]
            (all[1]["from"], all[1]["here"]) = (main, main)
            for (at, name) in names.enumerated() {
                let from = main.merging(["name": base(at)]) { $1 }
                all.append(["id": self.id(0x10 + at), "name": name, "ticked": true, "from": from, "here": from])
            }
            told["repositories"] = all
        }
        return (page.fleet, now)
    }

    /// What the card says of a new branch that is not chosen, in all the ways
    /// it has, in both languages.
    private func ways(_ now: StartNow) throws -> [[String]] {
        let taking = try #require(now.several).taking
        return try [english, turkish].map { words in
            PlaceWords.branch(each: PlaceWords.starts(taking, bundle: words), bundle: words)
        }
    }

    @Test func theCardSaysWhereItStartsInEachAndSaysLessWhereThatHasNoRoom() throws {
        let two = try page()
        let now = try read(on: two)
        #expect(
            try ways(now) == [
                [
                    "From main in web, develop in server", "From main and develop, in 2 repositories",
                    "From 2 branches, in 2 repositories", "From 2 branches",
                ],
                [
                    "web main’den, server develop’tan", "main ve develop’tan, 2 depoda", "2 daldan, 2 depoda",
                    "2 daldan",
                ],
            ])
        two.fleet.startDraft.place = .folder
        #expect(
            now.halves[1].says == .ways(PlaceWords.branch(each: PlaceWords.starts(try #require(now.several).taking))))
        #expect(!now.halves[1].chosen && !now.halves[1].more)

        let acme = try page("inside a folder")
        let same = [
            ["From main, in api and web", "From main, in 2 repositories", "From main"],
            ["main’den, api ve web depolarında", "main’den, 2 depoda", "main’den"],
        ]
        #expect(try ways(read("bases in a folder", on: acme)) == same)
        // A default branch whose newest commit is on the remote is the same
        // one, and goes by its name.
        let remote = try read(
            "bases in a folder", on: acme,
            at(1) { $0["from"] = ($0["from"] as? [String: Any])?.merging(["name": "origin/main"]) { $1 } })
        #expect(try ways(remote) == same)

        // One alone, and more than are named.
        two.fleet.startDraft.ticks = StartTicks(on: [id(1)])
        #expect(
            try ways(now) == [
                ["From main, in web alone", "From main"], ["main’den, yalnızca web deposunda", "main’den"],
            ])
        #expect(try ways(five().now)[0] == ["From main, in 5 repositories", "From main"])
        #expect(
            try ways(five { $0 == 1 ? "next" : "main" }.now)[0] == [
                "From main and next, in 5 repositories", "From 2 branches, in 5 repositories", "From 2 branches",
            ])
        #expect(try ways(five { "dev\($0)" }.now)[1] == ["4 daldan, 5 depoda", "4 daldan"])
    }

    @Test func theBranchThatIsChosenHasItsNameAndWhatItStartsFromUnderIt() throws {
        let page = try page()
        let now = try read(on: page)
        let half = try #require(now.halves.last)
        let each = [
            "main in web, develop in server", "main and develop, in 2 repositories", "2 branches, in 2 repositories",
            "2 branches",
        ]
        let taking = try #require(now.several).taking
        #expect(PlaceWords.starts(taking, bundle: english) == each)
        #expect(half.says == .each(from: PlaceWords.starts(taking), base: nil))
        #expect(half.holds == PlaceWords.unnamed(each: PlaceWords.starts(taking)))
        #expect(
            PlaceWords.unnamed(each: each, bundle: english)[0]
                == "Named after your task, from main in web, develop in server")
        #expect(PlaceWords.beside(each: each, bundle: english)[1] == "from main and develop, in 2 repositories")
        let theirs = PlaceWords.starts(taking, bundle: try turkish)
        #expect(
            try PlaceWords.unnamed(each: theirs, bundle: turkish)[0]
                == "Adını işinizden alır; web main’den, server develop’tan başlar")
        #expect(try PlaceWords.beside(each: theirs, bundle: turkish)[0] == "web main’den, server develop’tan")
        #expect(now.branch(for: "Fix login") == "ms/fix-login")
        // One more press opens the repositories, also where each has one
        // branch alone.
        #expect(half.chosen && half.more)
    }

    @Test func theProjectsOwnFoldersSayWhatEachIsOn() throws {
        let page = try page()
        func folder(_ now: StartNow) throws -> StartHalf.Says { try #require(now.halves.first).says }
        // Before they were read, by the list.
        let (main, develop) = (StartNow.Head.branch("main"), StartNow.Head.branch("develop"))
        #expect(
            try folder(StartNow(page.fleet))
                == .ways(PlaceWords.folders([(main, "web"), (develop, "server")], changed: nil)))
        // What is checked out now was told with the branches; the list may
        // still have the one before.
        let half = StartNow.Head.branch("half-done")
        #expect(
            try folder(read(on: page) { $0["changed"] = 4 })
                == .ways(PlaceWords.folders([(half, "web"), (develop, "server")], changed: 4)))
        // One whose folder is gone is on nothing.
        #expect(
            try folder(StartNow(self.page("inside a repository").fleet))
                == .ways(PlaceWords.folders([(main, "app"), (main, "engine")], changed: nil)))

        let commit = StartNow.Head.commit("1f13b37c0")
        let many = (1...5).map { (head: main as StartNow.Head?, name: "part\($0)") }
        for (there, changed, says, local) in [
            (
                [(half, "web"), (develop, "server")], 0,
                ["On half-done in web, develop in server, in your own files", "In your own files, in 2 repositories"],
                ["web half-done’de, server develop’ta, kendi dosyalarınızda", "2 depoda, kendi dosyalarınızda"]
            ),
            (
                [(half, "web"), (develop, "server")], 4,
                [
                    "On half-done in web, develop in server, with your 4 uncommitted files",
                    "In 2 repositories, with your 4 uncommitted files",
                ],
                ["web half-done’de, server develop’ta, 4 değişen dosyanızla", "2 depoda, 4 değişen dosyanızla"]
            ),
            (
                [(main, "api"), (main, "web")], nil,
                ["On main in api and web, in your own files", "In your own files, in 2 repositories"],
                ["api ve web main’de, kendi dosyalarınızda", "2 depoda, kendi dosyalarınızda"]
            ),
            (
                [(half, "web"), (commit, "server")], 1,
                [
                    "On half-done in web, commit 1f13b37c0 in server, with your 1 uncommitted file",
                    "In 2 repositories, with your 1 uncommitted file",
                ],
                [
                    "web half-done’de, server 1f13b37c0 commit’inde, 1 değişen dosyanızla",
                    "2 depoda, 1 değişen dosyanızla",
                ]
            ),
            (many, nil, ["In your own files, in 5 repositories"], ["5 depoda, kendi dosyalarınızda"]),
            (many, 4, ["In 5 repositories, with your 4 uncommitted files"], ["5 depoda, 4 değişen dosyanızla"]),
        ] as [([(head: StartNow.Head?, name: String)], Int?, [String], [String])] {
            #expect(PlaceWords.folders(there, changed: changed, bundle: english) == says)
            #expect(try PlaceWords.folders(there, changed: changed, bundle: turkish) == local)
        }
    }

    @Test func whoIsAtWorkInOneOfThemIsSaidWithItsName() throws {
        let page = try page { rows in
            rows[0]["terminals"] = [1]
            // One of them is a project of its own as well.
            rows.append([
                "id": self.id(9), "project": "server", "root": "/home/dev/server", "name": "main",
                "folder": "/home/dev/server", "git": true, "branch": "develop", "terminals": [2],
            ])
        }
        let host = page.host
        host.layout.rows = [.terminal(1), .terminal(2)]
        host.projects.arrange(on: host)
        func works(_ id: TerminalID, _ program: String, _ status: String = "working") {
            var facts = Facts(id: id)
            (facts.program, facts.app, facts.status) = (program, program, status)
            host.facts[id] = facts
        }
        func busy() throws -> StartHalf.Says { try #require(StartNow(page.fleet).halves.first).says }
        func one(_ name: String, waits: Bool = false) -> ListComputer.Worker { .init(name: name, waits: waits) }
        #expect(!StartNow(page.fleet).busy)
        works(2, "claude")
        #expect(StartNow(page.fleet).busy)
        #expect(try busy() == .busy(#require(PlaceWords.busy([one("Claude Code")], within: ["server"]))))
        // Agents start in the first: who is there is said before all else.
        works(1, "codex")
        #expect(try busy() == .busy(#require(PlaceWords.busy([one("Codex"), one("Claude Code")]))))

        for (there, within, says, local) in [
            (
                [one("Claude Code")], ["server"], "Claude Code is at work in server now",
                "Claude Code şu an server deposunda çalışıyor"
            ),
            (
                [one("Codex", waits: true)], ["server"], "Codex waits for you in server",
                "Codex server deposunda sizi bekliyor"
            ),
            (
                [one("Codex", waits: true), one("Pi", waits: true)], ["web", "server"],
                "Codex and Pi wait for you in web and server", "Codex ve Pi web ve server depolarında sizi bekliyor"
            ),
            (
                [one("Pi"), one("Pi"), one("Pi")], ["a", "b", "c", "d"], "3 agents are at work in 4 repositories now",
                "Şu an 4 depoda 3 ajan çalışıyor"
            ),
        ] {
            #expect(PlaceWords.busy(there, within: within, bundle: english) == says)
            #expect(try PlaceWords.busy(there, within: within, bundle: turkish) == local)
        }
    }

    @Test func theProjectsOwnAlwaysTakesPartAndOneWithoutACommitNever() throws {
        let page = try page()
        let several = try #require(read(on: page).several)
        #expect(several.ones.map(\.ticked) == [true, true, false] && several.taking.map(\.name) == ["web", "server"])
        #expect(several.ones.map { several.fixed($0) } == [.own, nil, .never])
        #expect(several.ones[2].why == "Make the first commit there to start branches.")
        #expect(several.turned(several.ones[1]).on == [id(1)])
        #expect(several.turned(several.ones[0]).on == [id(1), id(2)])
        #expect(several.turned(several.ones[2]).on == [id(1), id(2)])
        page.fleet.startDraft.ticks = several.turned(several.ones[1])
        let without = try #require(StartNow(page.fleet).several)
        #expect(without.taking.map(\.name) == ["web"] && without.turned(without.ones[1]).on == [id(1), id(2)])

        // In a folder without Git there is no such one, but the last tick stays.
        let acme = try self.page("inside a folder")
        let both = try #require(read("bases in a folder", on: acme).several)
        #expect(both.ones.map { both.fixed($0) } == [nil, nil])
        acme.fleet.startDraft.ticks = both.turned(both.ones[0])
        let last = try #require(StartNow(acme.fleet).several)
        #expect(last.ones.map { last.fixed($0) } == [nil, .last] && last.taking.map(\.name) == ["web"])
        #expect(last.turned(last.ones[1]).on == last.asked(named: true).on)
        // Whatever was kept, it starts somewhere.
        acme.fleet.startDraft.ticks = StartTicks(on: [])
        #expect(StartNow(acme.fleet).several?.taking.map(\.name) == ["api"])
    }

    @Test func aBranchIsChosenForEachAndStaysChosenWhereItsTickIsOff() throws {
        let page = try page()
        let several = try #require(read(on: page).several)
        let server = several.ones[1]
        let next = branch("next")
        #expect(server.starts(from: branch("develop")) && !server.starts(from: next))
        let ticks = several.starting(server, from: next)
        #expect(ticks == StartTicks(from: [id(2): "next"]))
        page.fleet.startDraft.ticks = ticks
        let chosen = try #require(StartNow(page.fleet).several)
        #expect(chosen.ones[1].from == "next" && chosen.ones[1].starts(from: next))
        #expect(try ways(StartNow(page.fleet))[0][0] == "From main in web, next in server")
        // Its tick off and on again: it still starts there. The branch it
        // would start from anyway is no choice.
        #expect(chosen.turned(chosen.ones[1]).from == [id(2): "next"])
        #expect(try chosen.starting(chosen.ones[1], from: #require(server.usual)).from.isEmpty)

        // Where its own folder stands, by the commit where that is on no branch.
        page.fleet.startDraft.ticks = StartTicks(from: [id(2): "HEAD"])
        let here = try read(
            on: page,
            at(1) {
                $0["here"] = ($0["here"] as? [String: Any])?.merging(["name": "HEAD", "short": "1f13b37c0"]) { $1 }
            })
        #expect(here.several?.ones[1].from == "1f13b37")
        #expect(
            try ways(here) == [
                [
                    "From main in web, 1f13b37 in server", "From main and 1f13b37, in 2 repositories",
                    "From 2 starting points, in 2 repositories", "From 2 starting points",
                ],
                [
                    "web main’den, server 1f13b37’den", "main ve 1f13b37’den, 2 depoda",
                    "2 başlangıç noktasından, 2 depoda", "2 başlangıç noktasından",
                ],
            ])
    }

    /// What "@" names files of: of which, by which way, and on which branch.
    private func files(_ now: StartNow) -> [[String]]? {
        now.files?.map { [$0.id.word, $0.at, $0.key?.digits ?? $0.branch ?? "as it is"] }
    }

    /// "@" finds what the work will have: each repository it takes, by the
    /// way its agent goes there.
    @Test func filesAreNamedOfEveryRepositoryTheWorkTakes() throws {
        let page = try page()
        let draft = page.fleet.startDraft
        // Not before it is known what it starts from.
        #expect(files(StartNow(page.fleet)) == nil)
        let now = try read(on: page)
        #expect(files(now) == [[id(1), "", key(2)], [id(2), "../server", key(3)]])
        // One that gets no branch has no files there.
        let alone = StartTicks(on: [id(1)])
        draft.ticks = alone
        #expect(files(now) == [[id(1), "", key(2)]])
        // Of a branch that was chosen only the name may be known.
        draft.ticks = StartTicks(from: [id(1): "half-done", id(2): "next"])
        #expect(files(now) == [[id(1), "", key(1)], [id(2), "../server", "next"]])
        // The project's own folders have all of them, whatever is ticked, as
        // they are.
        (draft.ticks, draft.place) = (alone, .folder)
        #expect(files(now) == [[id(1), "", "as it is"], [id(2), "../server", "as it is"]])
        let gone = try self.page { rows in
            var all = rows[0]["repositories"] as? [[String: Any]] ?? []
            all[1]["missing"] = true
            rows[0]["repositories"] = all
        }
        gone.fleet.startDraft.place = .folder
        #expect(files(StartNow(gone.fleet)) == [[id(1), "", "as it is"]])

        // So has the folder of a work, and one that goes on from it is asked
        // for there.
        let work = try self.page(row: 1)
        work.fleet.startDraft.place = .row
        let there = try read(on: work)
        #expect(files(there) == [[id(3), "", "as it is"], [id(4), "../server", "as it is"]])
        work.fleet.startBranch(from: work.source, on: work.host)
        #expect(files(there) == [[id(3), "", "ms/fix"], [id(4), "../server", "ms/fix"]])
    }

    @Test func inAFolderWithoutGitWhatLiesThereIsNamedToo() throws {
        let acme = try page("inside a folder")
        let ids = acme.source.repos.map(\.id.word)
        func own(_ told: inout [String: Any]) {
            let all = told["repositories"] as? [[String: Any]] ?? []
            told["repositories"] = zip(all, ids).map { one, id in one.merging(["id": id]) { $1 } }
        }
        let now = try read("bases in a folder", on: acme, own)
        #expect(files(now) == [[id(1), "", "as it is"], [ids[0], "api", key(1)], [ids[1], "web", key(2)]])
        acme.fleet.startDraft.place = .folder
        #expect(files(now) == [[id(1), "", "as it is"], [ids[0], "api", "as it is"], [ids[1], "web", "as it is"]])
        // One that holds one repository, which no page names.
        let only = try page("inside a folder", Self.webAlone)
        let one = try read("bases in a folder", on: only) { told in
            told["repositories"] = (told["repositories"] as? [[String: Any]])?.suffix(1).map { $0 }
        }
        #expect(files(one) == [[id(1), "", "as it is"], [ids[1], "web", key(1)]])
        only.fleet.startDraft.place = .folder
        #expect(files(one) == [[id(1), "", "as it is"], [ids[1], "web", "as it is"]])
    }

    @Test func withOneRepositoryItsFilesAreNamedAsTheWorkHasThem() throws {
        let page = try page { $0[0]["repositories"] = nil }
        let now = try read(on: page) { $0["repositories"] = nil }
        #expect(files(now) == [[id(1), "", key(2)]])
        for (place, said) in [
            (.from("half-done"), [[id(1), "", key(1)]]), (.folder, [[id(1), "", "as it is"]]), (.from("gone"), nil),
        ] as [(StartPlace, [[String]]?)] {
            page.fleet.startDraft.place = place
            #expect(files(now) == said, "\(place)")
        }
    }

    @Test func aFileIsBeingNamedWhileItsWordIsWritten() throws {
        let draft = try page().fleet.startDraft
        for (words, mention) in [
            ("@", ""), ("Fix @dr", "dr"), ("Fix @dr ", nil), ("Fix\n@src/d", "src/d"), ("ada@work", nil), ("Fix", nil),
            ("Fix @", ""), ("", nil),
        ] {
            draft.words = words
            #expect(draft.mention?.typed == mention, "\(words)")
        }
    }

    @Test func aRepositoryThatCannotBeReadKeepsNoOtherFromBeingNamed() async throws {
        let bases = Told.text(try Told.repositories("works", "bases"))
        let docs = String(format: "%032x", 0xa0)
        let there = try await ToldRepositories(
            "beside", row: 1, more: ["docs", "old", "gone"],
            make: { answers in
                try await ScriptedComputer(
                    answers.merging([
                        "bases": { _ in bases },
                        "files": { [self] words in
                            switch Array(words.dropFirst()) {
                            case [id(3)]: "README.md\nsrc/draw.rs\n"
                            case [id(4), key(3)]: "src/draw.rs\nsrc/page.rs\n"
                            case [docs, key(1)]: "next.md\n"
                            default: "These files cannot be read."
                            }
                        },
                    ]) { $1 })
            })
        defer { there.stop() }
        let bridge = try #require(there.host.bridge)
        let ids = try #require(there.host.projects.catalog?.workspaces[1]).repos.map(\.id)
        let all = [
            StartFiles(id: ids[0]), StartFiles(id: ids[1], at: "../server", key: Data(digits: key(3))),
            // By its name, which one of them has and the other has not.
            StartFiles(id: ids[2], at: "../docs", branch: "half-done"),
            StartFiles(id: ids[3], at: "../old", branch: "old"), StartFiles(id: ids[4], at: "../gone"),
        ]
        var soon = [[String]]()
        let named = try await all.named(over: bridge) { soon.append($0.named("")) }
        #expect(named.named("draw") == ["src/draw.rs", "../server/src/draw.rs"])
        #expect(named.named("page") == ["../server/src/page.rs"] && named.named("next") == ["../docs/next.md"])
        // Five files, and the folders they are in.
        #expect(named.named("").count { !$0.hasSuffix("/") } == 5)
        // Its own are there before the others.
        #expect(soon == [["README.md", "src/draw.rs", "src/"]])
        // Without those of the folder its agent starts in there is nothing
        // to say.
        await #expect(throws: BridgeFailure.self) { try await [all[4], all[0]].named(over: bridge) { _ in } }
    }

    /// What a page keeps of the files that "@" names, and all it ever kept.
    @MainActor @Observable fileprivate final class Naming {
        var asks = true
        @ObservationIgnored private(set) var seen = [String]()
        var told: StartNames.Told? {
            didSet {
                let files = told?.files?.named("") ?? []
                seen.append((told?.note?.words ?? "–") + " " + files.joined(separator: ", "))
            }
        }
    }

    private struct NamingPage: View {
        let now: StartNow
        @Bindable var it: Naming
        var body: some View {
            Color.clear.modifier(StartNames(now: now, asks: it.asks, names: [], told: $it.told))
        }
    }

    /// Before the first are here, and where they do not come, the page says so;
    /// those it knows stay while they are read anew.
    @Test func whileTheFilesOfTheProjectAreReadThatIsSaid() async throws {
        var files: String?
        let there = try await ToldRepositories(
            "beside", row: 1, only: ["web"],
            make: { answers in
                try await ScriptedComputer(
                    answers.merging(["files": { _ in files ?? "These files cannot be read." }]) { $1 })
            })
        defer { there.stop() }
        let fleet = Fleet(windows: ProfileWindows())
        fleet.computers = [there.host]
        fleet.focused = there.host.id
        fleet.openPage(at: try #require(there.host.projects.catalog?.workspaces.last), on: there.host)
        let now = StartNow(fleet)
        try #require(now.place == .row && now.files?.map(\.id.word) == [there.row])

        let naming = Naming()
        let scene = try #require(UIApplication.shared.connectedScenes.lazy.compactMap { $0 as? UIWindowScene }.first)
        let window = UIWindow(windowScene: scene)
        window.rootViewController = UIHostingController(rootView: NamingPage(now: now, it: naming))
        window.isHidden = false
        defer {
            window.isHidden = true
            window.rootViewController = nil
        }
        let reads = String(localized: "Reading the files…")
        let none = String(localized: "The files could not be read.")
        try await there.computer.until { naming.seen.count == 2 }
        #expect(naming.seen == [reads + " ", none + " "])

        // The next "@" asks for them again, and has what is known meanwhile.
        for (told, kept) in [("README.md\n", ""), ("README.md\nnext.md\n", "README.md")] {
            files = told
            naming.asks = false
            try await Task.sleep(for: .milliseconds(50))
            let before = naming.seen.count
            naming.asks = true
            try await there.computer.until { naming.seen.count >= before + 2 && naming.told?.reads == false }
            #expect(naming.seen[before] == reads + " " + kept)
            #expect(naming.seen.last == "– " + (kept.isEmpty ? "README.md" : "next.md, README.md"))
        }
    }

    @Test func whatIsAskedForSaysWhichOnlyWhereThatIsChosen() throws {
        let page = try page()
        // The next new branch of the project is made in the same ones, so its
        // own page says which these are.
        let order = try #require(read(on: page).order)
        #expect(order.place == .main && order.ask.ticks == StartTicks(on: [id(1), id(2)]))
        // In the project's own folder there is nothing to say of it, and what
        // was chosen is kept.
        page.fleet.startDraft.ticks = StartTicks(on: [id(1)])
        page.fleet.startDraft.place = .folder
        let beside = try #require(StartNow(page.fleet).order)
        #expect(beside.place == .folder && beside.ask.ticks == StartTicks(on: [id(1)]))

        // The page of a work leaves it as the project has it, unless a tick
        // was turned here.
        let work = try self.page(row: 1)
        work.fleet.startBranch(from: work.source, on: work.host)
        let from = StartTicks(from: [id(1): "ms/fix", id(2): "ms/fix"])
        #expect(work.fleet.startDraft.ticks == from && work.fleet.startDraft.place == .main)
        let now = try read(on: work)
        #expect(now.order?.place == .main && now.order?.ask.ticks == from)
        work.fleet.startDraft.ticks = StartTicks(on: [id(1)], from: from.from)
        #expect(now.order?.ask.ticks?.on == [id(1)])
    }

    @Test func aWorkGoesOnFromItsOwnBranchInEach() throws {
        let work = try page(row: 1)
        work.fleet.startBranch(from: work.source, on: work.host)
        let several = try #require(read(on: work).several)
        #expect(several.taking.map(\.from) == ["ms/fix", "ms/fix"])
        // Its branches are asked for where it has them, by the id of its own
        // there; those of one it does not have, of the project's.
        #expect(several.ones.map(\.name) == ["web", "server", "notes"])
        #expect(several.ones.map(\.asks.word) == [work.source.id.word, id(4), id(3)])

        // A work of before there were others has the project's own alone, and
        // a project with one says nothing of this.
        let before = try page(row: 1) { $0[1]["repositories"] = nil }
        let project = before.host.projects.catalog?.workspaces.first
        #expect(StartTicks(goingOnFrom: before.source, in: project) == StartTicks(from: [id(1): "ms/fix"]))
        #expect(try #require(read(on: before).several).ones.map(\.asks.word) == [id(3), id(2), id(3)])
        let one = try page("one")
        #expect(StartTicks(goingOnFrom: one.source, in: one.source) == nil)
        one.fleet.startBranch(from: one.source, on: one.host)
        #expect(one.fleet.startDraft.ticks == nil && one.fleet.startDraft.place == .main)
        // Nor does a folder without Git that holds one: the next one starts
        // from the branch that is checked out in it.
        let sketch = try page("inside a folder", row: 1, Self.webAlone)
        sketch.fleet.startBranch(from: sketch.source, on: sketch.host)
        #expect(sketch.fleet.startDraft.ticks == nil && sketch.fleet.startDraft.place == .from("ms/fix"))
        // On no branch it goes on from its commit.
        let off = try page(row: 1) { rows in
            var all = rows[1]["repositories"] as? [[String: Any]] ?? []
            all[1]["branch"] = ""
            rows[1]["repositories"] = all
        }
        off.fleet.startBranch(from: off.source, on: off.host)
        #expect(off.fleet.startDraft.ticks?.from == [id(1): "ms/fix", id(2): "HEAD"])
    }

    @Test func aProjectThatHadOneRepositoryKeepsWhatWasChosenForIt() throws {
        let page = try page()
        page.fleet.startDraft.place = .from("half-done")
        let now = try read(on: page)
        #expect(try ways(now)[0][0] == "From half-done in web, develop in server")
        #expect(now.order?.place == .main && now.order?.ask.ticks?.from == [id(1): "half-done"])
        // What is chosen on the sheet later holds.
        page.fleet.startDraft.ticks = StartTicks(from: [id(1): "main"])
        #expect(StartNow(page.fleet).several?.ones[0].from == "main")
    }

    @Test func withoutACommitWhereItHasToStartThereIsOnlyTheFolder() throws {
        let web = try page()
        let own = try read(on: web, at(0, Self.unborn))
        #expect(own.place == .folder && own.halves.count == 1 && !own.git)
        #expect(own.halves[0].says == .words(PlaceWords.alone("/home/dev/web", git: true, busy: nil, lacks: "web")))
        #expect(
            PlaceWords.alone("~/web", git: true, busy: nil, lacks: "web", bundle: english)
                == "Works in ~/web itself. Make the first commit in web to start branches.")
        #expect(
            try PlaceWords.alone("~/web", git: true, busy: nil, lacks: "web", bundle: turkish)
                == "~/web klasörünün kendisinde çalışır. Dal açmak için web deposunda ilk commit’i yapın.")

        // In a folder without Git one is enough.
        let acme = try page("inside a folder")
        let one = try #require(read("bases in a folder", on: acme, at(0, Self.unborn)).several)
        #expect(one.taking.map(\.name) == ["web"] && one.fixed(one.ones[1]) == .last && one.first == one.ones[1].id)
        // And none is not.
        let none = try read("bases in a folder", on: acme) { told in
            self.at(0, Self.unborn)(&told)
            self.at(1, Self.unborn)(&told)
        }
        #expect(none.place == .folder && none.halves.count == 1)
        #expect(none.halves[0].says == .words(PlaceWords.alone("/home/dev/acme", git: true, busy: nil, lacks: "")))
        #expect(
            PlaceWords.alone("~/acme", git: true, busy: nil, lacks: "", bundle: english)
                == "Works in ~/acme itself. Make the first commit in one of its repositories to start branches.")
        // The computer may refuse the question itself then.
        acme.fleet.startDraft.branches = .init(
            computer: acme.host.id, root: acme.source.root, source: acme.source.id.key, bases: [])
        #expect(StartNow(acme.fleet).place == .folder)
        #expect(
            StartNow(acme.fleet).halves[0].says == .words(PlaceWords.alone("/home/dev/acme", git: true, busy: nil)))
    }

    @Test func whatLiesBesideThemGoesAlong() throws {
        let acme = try page("inside a folder")
        let several = try #require(read("bases in a folder", on: acme).several)
        #expect(several.beside == ["README.md", "docs"] && several.left == ["recording.mov"])
        #expect(
            PlaceWords.along(true, large: several.left, bundle: english) == [
                "Files beside the repositories are copied: a change to them stays in this work.",
                "recording.mov is not copied: it is too large.",
            ])
        #expect(
            try PlaceWords.along(false, large: ["a.mov", "b.mov"], bundle: turkish)
                == ["a.mov ve b.mov kopyalanmaz: çok büyükler."])
        #expect(PlaceWords.along(false, large: []).isEmpty)
    }

    @Test func withOneRepositoryThePageIsAsItWas() throws {
        // On a computer of an earlier Moonship, and in a project that has one.
        for page in [
            try page("an earlier version"), try page { $0[0]["repositories"] = nil },
        ] {
            let now = try read(on: page) { $0["repositories"] = nil }
            #expect(now.several == nil && now.repositories.isEmpty)
            #expect(now.halves[1].says == .branch(from: "main"))
            #expect(now.halves[0].says == .words(PlaceWords.folder(.branch("half-done"), changed: 0)))
            #expect(now.order?.ask.ticks == nil && now.order?.place == .main)
        }
        // So has a folder without Git that holds one: it is on that one's
        // branch.
        let acme = try self.page("inside a folder", Self.webAlone)
        #expect(StartNow(acme.fleet).halves[0].says == .words(PlaceWords.folder(.branch("main"), changed: nil)))
        // One of several that is told alone is one.
        let page = try page()
        let alone = try read(on: page) { told in
            told["repositories"] = (told["repositories"] as? [[String: Any]])?.prefix(1).map { $0 }
        }
        #expect(alone.several == nil && alone.halves[1].says == .branch(from: "main"))
    }

    @Test func whatWasChosenOfThemIsKeptWithTheWords() throws {
        let ticks = StartTicks(on: [id(1), id(2)], from: [id(2): "next"])
        #expect(try JSONDecoder().decode(StartTicks.self, from: JSONEncoder().encode(ticks)) == ticks)
        let page = try page()
        let draft = page.fleet.startDraft
        draft.words = "Fix login"
        draft.ticks = ticks
        let ask = draft.ask
        #expect(ask.ticks == ticks)
        var other = ask
        other.ticks = nil
        #expect(ask.same(as: ask) && !ask.same(as: other))
        // The same project from another of its rows keeps them, another
        // project has others.
        draft.choose(page.source, on: page.host.id)
        #expect(draft.ticks == ticks)
        draft.choose(try #require(page.host.projects.catalog?.workspaces[1]), on: page.host.id)
        #expect(draft.ticks == nil)
    }

    // MARK: Over a computer

    /// A computer with the list "beside", and what it answers of the
    /// branches: those of the project, and those of the second one by its id.
    private func computer(
        _ answers: [String: ([String]) -> String?] = [:]
    ) async throws -> (fleet: Fleet, computer: ScriptedComputer) {
        var list = try Told.repositories("lists", "beside")
        var rows = try #require(list["workspaces"] as? [[String: Any]])
        rows[0]["terminals"] = [1]
        (list["workspaces"], list["agents"], list["taskAgents"]) = (rows, ["claude"], ["claude"])
        let listed = Told.text(list)
        let bases = Told.text(try Told.repositories("works", "bases"))
        let created = Told.text(try Told.repositories("works", "created"))
        let next = ["key": key(7), "name": "next", "detail": "Local branch", "short": "123456789"]
        let develop = ["key": key(3), "name": "develop", "detail": "Current branch", "short": "000000000"]
        let server = Told.text(["version": 1, "bases": [develop, next]])
        let (second, theirs) = (id(2), id(4))
        return try await scripted(
            [
                "list": { _ in listed }, "create": { _ in created },
                "bases": { [second, theirs].contains($0[1]) ? server : bases },
            ].merging(answers) { $1 })
    }

    /// The branch is made in those that are ticked, and starts where that was
    /// chosen; where nothing was, the computer has it start.
    @Test func aStartNamesTheRepositoriesAndWhereItBeginsInEach() async throws {
        let (fleet, computer) = try await computer()
        let host = computer.host
        let project = try #require(host.projects.catalog?.workspaces.first)
        func start(_ words: String, _ ticks: StartTicks?) async throws -> [String] {
            let before = computer.asked("create").count
            fleet.openPage(of: project, on: host)
            fleet.startDraft.choose(agent: "")
            fleet.startDraft.words = words
            fleet.startDraft.place = .main
            fleet.startDraft.ticks = ticks
            fleet.startDraft.branches = .init(project, on: host.id, try bases(on: project))
            fleet.sendNewWork()
            try await computer.until { computer.asked("create").count > before && host.projects.starts.isEmpty }
            return try #require(computer.asked("create").last)
        }
        #expect(
            try await start("Fix login", nil)
                == ["create", id(1), "Fix login", "--repositories", id(1) + "," + id(2)])
        // The branches of the second are read as the start needs one of them.
        #expect(!computer.asked("bases").contains(["bases", id(2)]))
        #expect(
            try await start("Fix logout", StartTicks(from: [id(2): "next"])) == [
                "create", id(1), "Fix logout", "--repositories", id(1) + "," + id(2), "--from", id(2), key(7),
            ])
        #expect(computer.asked("bases").contains(["bases", id(2)]))
        // One whose tick is off starts nowhere, whatever was chosen for it.
        #expect(
            try await start("Fix both", StartTicks(on: [id(1)], from: [id(2): "next"]))
                == ["create", id(1), "Fix both", "--repositories", id(1)])
    }

    /// From a work's row it goes on from that work's branches, by what is
    /// checked out there, and leaves the project's ticks as they are.
    @Test func aStartFromAWorkGoesOnFromItsBranches() async throws {
        let work = #"{"key":"\#(key(8))","name":"ms/fix","detail":"Current branch","short":"000000000"}"#
        let main = #"{"key":"\#(key(2))","name":"main","detail":"Default branch","short":"000000000"}"#
        let own = [(id(1), "web"), (id(2), "server")].map { id, name in
            #"{"id":"\#(id)","name":"\#(name)","ticked":true,"from":\#(main),"here":\#(work)}"#
        }.joined(separator: ",")
        let (fleet, computer) = try await computer([
            "bases": { _ in #"{"version":1,"bases":[\#(work),\#(main)],"changed":0,"repositories":[\#(own)]}"# }
        ])
        let host = computer.host
        let fix = try #require(host.projects.catalog?.workspaces.last)
        fleet.startBranch(from: fix, on: host)
        fleet.startDraft.choose(agent: "")
        fleet.startDraft.words = "Fix it further"
        fleet.sendNewWork()
        try await computer.until { !computer.asked("create").isEmpty }
        #expect(
            computer.asked("create") == [
                ["create", fix.id.word, "Fix it further", "--from", id(1), key(8), "--from", id(2), key(8)]
            ])
    }

    /// A branch that was chosen and is gone since: nothing is made, and it is
    /// said in which repository it was.
    @Test func aBranchThatIsGoneIsSaidWithItsRepository() async throws {
        let (fleet, computer) = try await computer()
        let host = computer.host
        let project = try #require(host.projects.catalog?.workspaces.first)
        fleet.openPage(of: project, on: host)
        fleet.startDraft.choose(agent: "")
        fleet.startDraft.words = "Fix login"
        fleet.startDraft.place = .main
        fleet.startDraft.ticks = StartTicks(from: [id(2): "gone"])
        fleet.startDraft.branches = .init(project, on: host.id, try bases(on: project))
        fleet.sendNewWork()
        try await computer.until { host.projects.starts.first?.failure != nil }
        #expect(
            host.projects.starts.first?.failure
                == String(localized: "That branch of \("server") is gone. Choose another one to start from."))
        #expect(computer.asked("create").isEmpty)
        #expect(
            try Told.turkish("That branch of %@ is gone. Choose another one to start from.", "server")
                == "server deposundaki o dal artık yok. Başlamak için başka bir dal seçin.")
    }

    /// What a computer said of a start, that it refused it or what it could
    /// not do in one of several, stands in the list and over the window in
    /// this device's language.
    @Test func whatAComputerSaysOfAStartIsSaidInTurkish() throws {
        let table = try #require(
            Bundle.main.path(forResource: "Engine", ofType: "strings", inDirectory: nil, forLocalization: "tr"))
        let words = ChatWords(try #require(NSDictionary(contentsOfFile: table) as? [String: String]))
        let (fleet, host) = try window()
        let refused = start(StartAsk(words: "Fix it"), on: host, in: try item("orbit", on: host))
        refused.failure = "Make the first commit there to start branches."
        var list = ListComputer(rows: [], facts: [:], layout: Sidebar(), starts: [refused])
        list.words = words
        #expect(list.entries().map(\.line) == ["Dal açmak için orada ilk commit’i yapın."])
        host.notice = "Its folder is not there."
        #expect(fleet.told(words) == "Klasörü yerinde değil.")
        // A notice of the window's own comes before that of a computer.
        fleet.notice = "No branch was made in server. Its folder is not there."
        #expect(fleet.told(words) == "server deposunda dal açılmadı. Klasörü yerinde değil.")
        #expect(fleet.told(ChatWords([:])) == fleet.notice)
    }

    /// A tick, the name beside it and the branch it starts from have their
    /// place at every size of the text, on the narrowest phone too: one line
    /// where there is room for both, else the branch under the name.
    @Test func aTickHasItsPlaceAtEverySize() throws {
        let page = try page()
        func one(_ name: String, from base: String) throws -> StartSeveral.One {
            let now = try read(on: page) { told in
                var all = told["repositories"] as? [[String: Any]] ?? []
                let from = (all[1]["from"] as? [String: Any] ?? [:]).merging(["name": base]) { $1 }
                (all[1]["name"], all[1]["from"], all[1]["here"]) = (name, from, from)
                told["repositories"] = all
            }
            return try #require(now.several?.ones[1])
        }
        func size(_ type: DynamicTypeSize, _ width: CGFloat, _ one: StartSeveral.One, _ why: String?) -> CGSize {
            UIHostingController(rootView: RepositoryTick(one: one, why: why, turn: {}, open: {}).dynamicTypeSize(type))
                .sizeThatFits(in: CGSize(width: width, height: 10_000))
        }
        let short = try one("server", from: "main")
        let long = try one("customer-notifications-service", from: "feature/a-branch-of-its-own")
        for width in [320.0, 402, 820] {
            for type in [DynamicTypeSize.large, .xxxLarge, .accessibility1, .accessibility5] {
                for one in [short, long] {
                    #expect(size(type, width, one, nil).width <= width, "\(one.name) in \(width) at \(type)")
                    // What keeps the tick as it is takes a line of its own.
                    let why = size(type, width, one, "The project’s own").height
                    #expect(why > size(type, width, one, nil).height, "\(one.name) in \(width) at \(type)")
                }
            }
            #expect(size(.large, width, short, nil).height == Measure.target)
        }
        // Beside each other they had no room.
        #expect(size(.large, 320, long, nil).height > 1.5 * Measure.target)
        #expect(size(.accessibility5, 320, long, nil).height > size(.accessibility5, 820, short, nil).height)
    }

    /// The branches are read with the page, by one question, and again as the
    /// project gets another repository.
    @Test func theBranchesAreReadAgainAsTheProjectGetsAnother() async throws {
        let (fleet, computer) = try await computer()
        let host = computer.host
        let project = try #require(host.projects.catalog?.workspaces.first)
        fleet.openPage(of: project, on: host)
        let close = try show(fleet)
        defer { close() }
        try await computer.until { StartNow(fleet).several?.ones.count == 3 }
        let before = computer.asked("bases").count

        var list = try Told.repositories("lists", "beside")
        var rows = try #require(list["workspaces"] as? [[String: Any]])
        rows[0]["terminals"] = [1]
        rows[0]["repositories"] =
            (rows[0]["repositories"] as? [[String: Any]] ?? []) + [
                [
                    "id": id(9), "name": "docs", "at": "../docs", "folder": "/home/dev/docs",
                    "source": "/home/dev/docs", "branch": "main",
                ]
            ]
        list["workspaces"] = rows
        let listed = Told.text(list)
        computer.answers["list"] = { _ in listed }
        host.projects.refresh(on: host)
        try await computer.until { StartNow(fleet).repositories.count == 3 }
        try await computer.until { computer.asked("bases").count > before }
    }
}

private final class Here {}
