import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// The files of a project with several Git repositories, as `Told` has them:
/// each repository has a README.md and a file in src that has its name.
@MainActor @Suite(.serialized) struct RepositoryFilesTests {
    /// What Files knows once every repository is listed.
    private func names(_ there: ToldRepositories, _ count: Int) async throws -> ProjectNames {
        let files = there.terminal.files
        // The Terminal's own folder is there first, without waiting for others.
        let first = try await files.project(fresh: true)
        #expect(first.parts.count == 1)
        try await there.computer.until { files.names?.parts.count == count }
        return try #require(files.names)
    }

    private func found(_ words: String, _ names: ProjectNames) async throws -> [FolderRow] {
        try await names.index.matches(ProjectQuery(words)).compactMap(names.row)
    }

    @Test func aFileIsFoundInEveryRepositoryByItsName() async throws {
        let there = try await ToldRepositories("beside", row: 1)
        defer { there.stop() }
        let names = try await names(there, 2)
        #expect(names.parts.map { $0.repository?.name } == ["web", "server"])
        let work = "/home/dev/Moonship Workspaces/web-0000/fix"
        let both = try await found("readme.md", names)
        // The name says which one it is of; the agent's own comes first.
        #expect(both.map(\.path) == [work + "/web/README.md", work + "/server/README.md"])
        #expect(both.map(\.place) == ["web", "server"])
        let one = try await found("server/readme.md", names)
        #expect(one.map(\.path) == [work + "/server/README.md"])
        #expect(try await found("server/src/server.rs", names).first?.place == "server/src")
        #expect(try #require(names.parts.last).shown("src/server.rs") == "server/src/server.rs")
    }

    /// Copied, told to an agent or put into its words, a file has the way from
    /// where that works by now, as a folder has.
    @Test func aFileIsNamedFromWhereTheAgentWorks() async throws {
        let there = try await ToldRepositories("beside", row: 1)
        defer { there.stop() }
        let work = "/home/dev/Moonship Workspaces/web-0000/fix"
        let files = ["/web/src/web.rs", "/server/src/server.rs", "/server"].map { work + $0 }
        for (folder, told) in [
            (work + "/web", ["src/web.rs", "../server/src/server.rs", "../server"]),
            (work + "/web/src", ["src/web.rs", "../server/src/server.rs", "../server"]),
            (work + "/server", ["../web/src/web.rs", "src/server.rs", files[2]]),
            // The project's own copy is another one, and so is any folder
            // elsewhere. Where it works may not have been told at all.
            ("/home/dev/server", files), ("/", files), ("", files),
        ] {
            there.host.facts[1]?.folder = folder
            #expect(files.map { there.terminal.near($0) } == told, "\(folder)")
        }
        // What is beside the project has a short way from its own folder alone.
        there.host.facts[1]?.folder = "/home/dev/other"
        #expect(there.terminal.near("/home/dev/other/a.rs") == "a.rs")
        #expect(there.terminal.near("/etc/hosts") == "/etc/hosts")
    }

    /// With one repository it is as it was, wherever its Terminal went.
    @Test func aFileOfTheOnlyRepositoryIsNamedFromItsFolder() async throws {
        let there = try await ToldRepositories("beside", row: 1, only: [])
        defer { there.stop() }
        let own = there.terminal.workspaceFolder
        for folder in [own, own + "/src"] {
            there.host.facts[1]?.folder = folder
            #expect(there.terminal.near(own + "/src/web.rs") == "src/web.rs", "\(folder)")
        }
        there.host.facts[1]?.folder = "/"
        #expect(there.terminal.near(own + "/src/web.rs") == own + "/src/web.rs")
    }

    /// A project in a folder without Git has the files that lie in it
    /// besides; they come last, and have no name before them.
    @Test func theLooseFilesOfAFolderComeAfterItsRepositories() async throws {
        let there = try await ToldRepositories("inside a folder", row: 1)
        defer { there.stop() }
        let names = try await names(there, 3)
        #expect(names.parts.map { $0.repository?.name } == ["api", "web", nil])
        let row = try #require(try await found("notes.md", names).first)
        #expect(row.path == "/home/dev/Moonship Workspaces/acme-0000/fix/notes.md" && row.place == "fix")
        // An agent that works in the folder around them finds each by the name of its own.
        let fix = "/home/dev/Moonship Workspaces/acme-0000/fix"
        #expect(there.terminal.near(fix + "/api/src/api.rs") == "api/src/api.rs")
        #expect(there.terminal.near(fix + "/notes.md") == "notes.md")
        there.host.facts[1]?.folder = fix + "/web"
        #expect(there.terminal.near(fix + "/api/src/api.rs") == "../api/src/api.rs")
        #expect(there.terminal.near(fix + "/notes.md") == "../notes.md")
    }

    /// The only repository in such a folder has its files there too, by their
    /// way from the folder, and its changed ones are marked.
    @Test func theOnlyRepositoryInAFolderIsAFolderOfIt() async throws {
        let there = try await ToldRepositories("inside a folder", row: 1, only: ["web"]) {
            $0[0].files = [("src/web.rs", false)]
        }
        defer { there.stop() }
        let fix = "/home/dev/Moonship Workspaces/acme-0000/fix"
        let names = try await names(there, 2)
        #expect(names.parts.map { $0.repository?.name } == ["web", nil])
        let row = try #require(try await found("web.rs", names).first)
        #expect(row.path == fix + "/web/src/web.rs" && row.place == "web/src")
        #expect(there.terminal.near(fix + "/web/src/web.rs") == "web/src/web.rs")
        #expect(try await found("notes.md", names).first?.path == fix + "/notes.md")
        // A link in a chat that began above it leads into it.
        try await there.host.open(try #require(ChatLink("web/src/web.rs:1")), from: fix, in: there.terminal)
        #expect(there.terminal.projectDrafts.first?.file.path == "src/web.rs")
        there.computer.conflicts = []
        await there.terminal.files.readLetters()
        #expect(there.terminal.files.letters[Data((fix + "/web/src/web.rs").utf8)] == "M")
    }

    /// The repositories in a folder stand above what else is in it, once. One
    /// that holds nothing else says no more, and is not told to be empty.
    @Test func theRepositoriesOfAFolderAreNotListedTwice() async throws {
        let there = try await ToldRepositories("inside a folder", row: 1)
        defer { there.stop() }
        let repositories = there.host.repositories(of: there.terminal)
        #expect(repositories.count > 1)
        let listing = FolderListing("fix")
        func shows(_ rows: [FolderRow], hidden: Bool = false) -> [String]? {
            listing.take("/home/dev/fix", rows)
            return listing.shown(hidden: hidden, under: repositories)?.map(\.name)
        }
        let folders = repositories.map { FolderRow(path: $0.folder, kind: .folder) }
        let (notes, secret) = (FolderRow(path: "/a/notes.md", kind: .file), FolderRow(path: "/a/.env", kind: .file))
        #expect(shows(folders + [notes]) == ["notes.md"])
        #expect(shows(folders) == nil)
        #expect(shows(folders + [secret]) == nil && shows(folders + [secret], hidden: true) == [".env"])
        // With none of them in it, it is as empty as any.
        #expect(shows([])?.isEmpty == true && shows([secret])?.isEmpty == true)
    }

    /// Of a repository inside another a file is the inner one's: it is read
    /// and saved there. One whose folder is gone is left out.
    @Test func aFileBelongsToTheInnerOfTwo() async throws {
        let there = try await ToldRepositories("inside a repository", row: 0)
        defer { there.stop() }
        let names = try await names(there, 2)
        #expect(names.parts.map { $0.repository?.name } == ["app", "engine"])
        let inner = try #require(names.file(at: "/home/dev/app/engine/src/engine.rs"))
        #expect(inner.part.repository?.name == "engine" && inner.path == "src/engine.rs")
        #expect(names.file(at: "/home/dev/app/README.md")?.part.repository?.name == "app")
        #expect(names.file(at: "/home/dev/site/README.md") == nil)
        // A link in a chat leads there, at its line.
        let link = try #require(ChatLink("engine/src/engine.rs:1"))
        try await there.host.open(link, from: "/home/dev/app", in: there.terminal)
        let draft = try #require(there.terminal.projectDrafts.first)
        #expect(draft.file.path == "src/engine.rs" && draft.text.contains("// engine"))
        // One in the outer one stays its own.
        try await there.host.open(try #require(ChatLink("src/app.rs")), from: "/home/dev/app", in: there.terminal)
        #expect(there.terminal.projectDrafts.first?.file.path == "src/app.rs")
        #expect(there.terminal.projectDrafts.first?.text.contains("// app") == true)
    }

    /// What an agent names in a conversation from `folder`: where that opens
    /// and at which line, and nothing where it is refused.
    private func opens(_ named: String, from folder: String, _ there: ToldRepositories) async throws -> String? {
        let link = try #require(ChatLink(named))
        do {
            try await there.host.open(link, from: folder, in: there.terminal)
        } catch is ChatLinkElsewhere {
            return nil
        }
        let draft = try #require(there.host.activeDocument)
        let over = (draft.text as NSString).substring(to: draft.selection.location)
        return "\(draft.root) \(draft.file.path) \(over.count { $0 == "\n" } + 1)"
    }

    /// An agent that works in one repository names a file of another as one
    /// types it there, or by its whole path: it opens in that one.
    @Test func aFileOfAnotherRepositoryOpensInThatOne() async throws {
        let there = try await ToldRepositories("beside", row: 1)
        defer { there.stop() }
        let work = "/home/dev/Moonship Workspaces/web-0000/fix"
        for (named, opened) in [
            ("../server/src/server.rs:2", "server src/server.rs 2"), ("../server/README.md", "server README.md 1"),
            (work + "/server/src/server.rs:1", "server src/server.rs 1"),
            (work + "/server/README.md", "server README.md 1"),
            ("~/Moonship Workspaces/web-0000/fix/server/README.md", "server README.md 1"),
            // That of the one it works in has no way before it.
            ("src/web.rs", "web src/web.rs 1"), ("README.md", "web README.md 1"),
        ] {
            #expect(try await opens(named, from: work + "/web", there) == "\(work)/\(opened)", "\(named)")
        }
        // Each once, however it was named.
        #expect(there.terminal.projectDrafts.count == 4)
        // One of none of them, as in the project's own folder: this work has a copy.
        for named in ["../notes/README.md", "/home/dev/server/README.md", "../../../secret.txt", "src/server.rs"] {
            #expect(try await opens(named, from: work + "/web", there) == nil, "\(named)")
        }
        #expect(there.terminal.projectDrafts.count == 4)
        // The two of one name are told apart in their tabs.
        let paths = there.terminal.projectDrafts.reversed().map { there.host.path(of: $0, in: there.terminal) }
        #expect(paths == ["server/src/server.rs", "server/README.md", "src/web.rs", "README.md"])
        #expect(TabStrip.names(paths) == ["server.rs", "server/README.md", "web.rs", "README.md"])
        // Copied, and told to the agent, each has the way there from where it works.
        let told = there.terminal.projectDrafts.reversed().map { there.host.near($0, in: there.terminal) }
        #expect(told == ["../server/src/server.rs", "../server/README.md", "src/web.rs", "README.md"])
    }

    /// The terminal of a conversation can be elsewhere by now, also where no
    /// file can be listed: what the agent names opens as ever.
    @Test func aFileOpensWhereverTheTerminalIs() async throws {
        let work = "/home/dev/Moonship Workspaces/web-0000/fix"
        let there = try await ToldRepositories("beside", row: 1)
        defer { there.stop() }
        for folder in ["/", work + "/web/src", work + "/server", "/home/dev/other"] {
            there.host.facts[1]?.folder = folder
            // Only in the folder of the other repository are they the terminal's.
            let texts = folder == work + "/server" ? ["src/server.rs": "// server\n"] : [:]
            there.computer.root = (folder, true)
            (there.computer.files, there.computer.texts) = (texts.isEmpty ? nil : Array(texts.keys), texts)
            let (own, other) = ("src/web.rs", "../server/src/server.rs")
            #expect(try await opens(own, from: work + "/web", there) == work + "/web src/web.rs 1", "\(folder)")
            #expect(try await opens(other, from: work + "/web", there) == work + "/server src/server.rs 1", "\(folder)")
        }
        let paths = there.terminal.projectDrafts.map { there.host.path(of: $0, in: there.terminal) }
        #expect(paths.sorted() == ["server/src/server.rs", "src/web.rs"])
        // One of none of its folders does not, though the Terminal is in one that can be listed.
        there.computer.files = ["notes.md"]
        #expect(try await opens("../../secret.txt", from: work + "/web", there) == nil)
    }

    /// So it is in a project of one repository, by its workspace.
    @Test func aFileOfTheOnlyRepositoryOpensWhereverTheTerminalIs() async throws {
        let there = try await ToldRepositories("beside", row: 1, only: [])
        defer { there.stop() }
        let own = there.terminal.workspaceFolder
        #expect(there.host.repositories(of: there.terminal).isEmpty)
        let texts = ["src/web.rs": "// web\n"]
        there.computer.kept[there.row] = .init(folder: own, branch: "main", texts: texts)
        (there.computer.files, there.computer.texts) = (Array(texts.keys), texts)
        #expect(try await opens("src/web.rs", from: own, there) == own + " src/web.rs 1")
        there.host.facts[1]?.folder = own + "/src"
        there.computer.root = (own + "/src", true)
        there.computer.files = nil
        #expect(try await opens("src/web.rs", from: own, there) == own + " src/web.rs 1")
        #expect(try await opens("web.rs", from: own + "/src", there) == own + " src/web.rs 1")
        #expect(try await opens("../web/src/web.rs:2", from: own, there) == own + " src/web.rs 2")
        #expect(there.terminal.projectDrafts.count == 1)
    }

    /// All that a step changed in its file is on the page of that file, in the
    /// repository it is of. Of several files, it is in Changes.
    @Test func aStepLeadsToTheChangesOfItsFile() async throws {
        let there = try await ToldRepositories("beside", row: 1)
        defer { there.stop() }
        let web = there.terminal.workspaceFolder
        func page(_ what: String, _ files: [String], from folder: String) throws -> WorkRoute {
            let diff = files.map { "--- a/\($0)\n+++ b/\($0)\n@@ -1 +1 @@\n-a\n+b\n" }.joined()
            let json: [String: Any] = ["id": "1", "kind": "step", "verb": "edit", "what": what, "diff": diff]
            let step = try #require(ChatItem(json: json))
            return there.host.changes(by: step, from: folder, in: there.terminal)
        }
        func key(_ name: String) throws -> Data {
            try #require(there.host.repositories(of: there.terminal).first { $0.name == name }).id.key
        }
        for (what, path, name) in [
            ("src/web.rs", "src/web.rs", "web"), ("../server/src/My Notes", "src/My Notes", "server"),
            (web + "/README.md", "README.md", "web"),
        ] {
            let page = try page(what, [what], from: web)
            #expect(try page.page == .diff(path, of: nil) && page.repository == key(name), "\(what)")
        }
        #expect(try page("web.rs", ["web.rs"], from: web + "/src").page == .diff("src/web.rs", of: nil))
        // One that says nothing of a file in its lines names it all the same.
        #expect(try page("src/web.rs", [], from: web).page == .diff("src/web.rs", of: nil))
        #expect(try page("a.rs, b.rs", ["a.rs", "b.rs"], from: web).page == .changes)
    }

    /// A tab has the name of its file, and no more of its folders than tell it
    /// from the others.
    @Test func filesOfOneNameAreToldApartInTheirTabs() {
        #expect(TabStrip.names(["src/a/mod.rs", "src/b/mod.rs", "src/lib.rs"]) == ["a/mod.rs", "b/mod.rs", "lib.rs"])
        #expect(TabStrip.names(["src/draw.rs", "server/src/draw.rs"]) == ["src/draw.rs", "server/src/draw.rs"])
        #expect(TabStrip.names(["draw.rs", "redraw.rs", "/etc/hosts"]) == ["draw.rs", "redraw.rs", "hosts"])
        // The same one in two Terminals.
        #expect(TabStrip.names(["src/draw.rs", "src/draw.rs"]) == ["draw.rs", "draw.rs"])
    }

    /// An agent that works in the folder above them names each file by its
    /// repository: that is the one Files opens from its tree.
    @Test func aFileNamedFromTheFolderAboveIsItsRepositorys() async throws {
        let there = try await ToldRepositories("inside a folder", row: 1)
        defer { there.stop() }
        let fix = "/home/dev/Moonship Workspaces/acme-0000/fix"
        #expect(try await opens("web/README.md", from: fix, there) == fix + "/web README.md 1")
        let names = try await names(there, 3)
        let tree = try #require(names.file(at: fix + "/web/README.md"))
        let file = try await there.host.read(tree.path, in: tree.part.files, of: there.terminal)
        #expect(file === there.host.activeDocument)
        #expect(try await opens("api/src/api.rs:2", from: fix, there) == fix + "/api src/api.rs 2")
        #expect(try await opens(fix + "/web/README.md", from: fix, there) == fix + "/web README.md 1")
        // What lies beside them is of the folder itself.
        #expect(try await opens("notes.md", from: fix, there) == fix + " notes.md 1")
        #expect(there.terminal.projectDrafts.count == 3)
        let told = there.terminal.projectDrafts.reversed().map { there.host.near($0, in: there.terminal) }
        #expect(told == ["web/README.md", "api/src/api.rs", "notes.md"])
        #expect(try await opens("../other/README.md", from: fix, there) == nil)
    }

    /// Over an open file stands which repository it is of, whatever room its
    /// folder has.
    @Test func thePlaceOfAFileBeginsWithItsRepository() {
        #expect(ProjectEditor.place("", in: "server", room: 30) == "server")
        #expect(ProjectEditor.place("src/auth", in: "server", room: 30) == "server/src/auth")
        let deep = ProjectEditor.place("src/main/kotlin/auth/tokens", in: "server", room: 30)
        #expect(deep == "server/…/kotlin/auth/tokens")
    }

    /// One that cannot be listed is left out, and what looks for a file says so.
    @Test func theOthersStayWhereOneCannotBeListed() async throws {
        let there = try await ToldRepositories("beside", row: 1, more: ["docs"])
        defer { there.stop() }
        there.computer.kept[there.repositories[2].id] = nil
        let names = try await names(there, 2)
        #expect(names.parts.map { $0.repository?.name } == ["web", "server"] && names.missed == ["docs"])
        let tr = try #require(Bundle.main.path(forResource: "tr", ofType: "lproj").flatMap(Bundle.init(path:)))
        let one = RepositoryWords.notSearched(names.missed, bundle: tr)
        #expect(one == "docs deposunun dosyalarında arama yapılmadı.")
        let both = RepositoryWords.notSearched(["server", "docs"], bundle: tr)
        #expect(both == "server ve docs depolarının dosyalarında arama yapılmadı.")
    }

    /// The marks at changed files are of all repositories with changes, by
    /// the whole path of each.
    @Test func theChangedFilesOfEachAreMarked() async throws {
        let there = try await ToldRepositories("beside", row: 1) { $0[1].files = [("db.rs", false)] }
        defer { there.stop() }
        there.computer.conflicts = []
        let files = there.terminal.files
        await files.readLetters()
        let marked = files.letters.map { "\(String(decoding: $0, as: UTF8.self)) \($1)" }.sorted()
        let work = "/home/dev/Moonship Workspaces/web-0000/fix/"
        #expect(marked == ["server/db.rs M", "web/src/0.rs M", "web/src/1.rs M", "web/src/2.rs M"].map { work + $0 })
    }

    /// What was opened last stands first, in whichever it is.
    @Test func theLastOpenedComesFirst() async throws {
        let there = try await ToldRepositories("beside", row: 1)
        defer { there.stop() }
        let names = try await names(there, 2)
        let server = try #require(names.parts.last)
        there.terminal.recentFiles.remember("README.md", in: server.files.key)
        #expect(there.terminal.files.recent.map(\.place) == ["server"])
        let again = try await ProjectNames.build(
            names.own, [server], among: there.host.repositories(of: there.terminal), recent: there.terminal.recentFiles)
        #expect(try await found("readme.md", again).map(\.place) == ["server", "web"])
        #expect(try await found("", again).first?.place == "server")
    }

    /// The one that is not the first is not shut out by a name that both have.
    @Test func thePathWithoutTheNameFindsItToo() async throws {
        let index = try await ProjectSearch.build(
            [
                .init(name: "web", paths: ["src/a.rs", "src/ab.rs"]),
                .init(name: "server", paths: ["src/a.rs"]),
            ], recent: [])
        #expect(try await index.matches(ProjectQuery("src/a.rs")).prefix(2) == [0, 2])
        #expect(try await index.matches(ProjectQuery("server/a")).first == 2)
        #expect(try await index.matches(ProjectQuery("web/src/ab.rs")) == [1])
    }

    /// An agent can begin in the folder of another repository than its
    /// Terminal did, as after `cd ../server`: a path goes from there.
    @Test func aPathGoesFromTheFolderTheAgentIsIn() async throws {
        let there = try await ToldRepositories("beside", row: 1)
        defer { there.stop() }
        let all = there.host.repositories(of: there.terminal)
        let (web, server) = (try #require(all.first), try #require(all.last))
        #expect(web.name == "web" && server.name == "server")
        #expect(web.path("src/a.rs", from: server) == "../web/src/a.rs")
        #expect(server.path("src/a.rs", from: server) == "src/a.rs")
        #expect(server.path("src/a.rs", from: web) == "../server/src/a.rs")
        #expect(server.path("src/a.rs", from: nil) == "../server/src/a.rs")
    }

    /// "@" in a chat finds the files of all, those of its own folder by
    /// their path there, the others by theirs from it.
    @Test func atOffersTheOthersByTheirPathFromTheAgentsFolder() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.computer.files = ["src/shop.rs"]
        talk.computer.root = ("/shop", true)
        let id = String(repeating: "c", count: 32)
        talk.computer.kept[id] = .init(folder: "/api", branch: "main", texts: ["src/api.rs": ""], changed: [])
        func repository(_ id: String, _ name: String, _ at: String) -> [String: Any] {
            ["id": id, "name": name, "at": at, "folder": "/" + name, "source": "/" + name, "branch": "main"]
        }
        let row: [String: Any] = [
            "id": ScriptedComputer.id, "root": "/shop", "project": "shop", "name": "shop", "folder": "/shop",
            "branch": "main", "terminals": [1, 5], "git": true,
            "repositories": [repository(ScriptedComputer.id, "shop", "."), repository(id, "api", "../api")],
        ]
        let list = Told.text(
            ["version": 1, "projectRepositories": true, "agents": [String](), "workspaces": [row]] as [String: Any])
        talk.computer.answers["list"] = { _ in list }
        talk.host.projects.refresh(on: talk.host)
        try await talk.until { talk.host.repositories(of: talk.terminal).count == 2 }
        try await talk.appear()
        talk.feed.write("@api")
        try await talk.press("suggest-../api/src/api.rs")
        #expect(talk.feed.draft == "@../api/src/api.rs ")
        // The list goes, and with it its row of that file: a press on it as it fades is none.
        try await talk.until { !talk.shows("suggest-src/shop.rs") }
        talk.feed.write("@shop")
        try await talk.press("suggest-src/shop.rs")
        #expect(talk.feed.draft == "@src/shop.rs ")
    }
}
