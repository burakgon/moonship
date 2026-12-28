import Foundation
import Testing

@testable import MoonshipBridge

private let hello = Data("MOONBR01".utf8) + Data(0..<28)

/// A computer that answers what is asked of its projects by the first word,
/// as JSON or by refusing with other words, and keeps what it was asked.
@MainActor private final class Answering {
    private(set) var bridge: Bridge!
    private(set) var asked = [[String]]()
    var answers: [String: String]

    init(_ answers: [String: String]) throws {
        self.answers = answers
        bridge = Bridge(send: { [weak self] in self?.take($0) }, stop: {})
        try bridge.receive(hello)
    }

    /// Those asked with this first word.
    func asked(_ word: String) -> [[String]] { asked.filter { $0.first == word } }

    private func take(_ sent: Data) {
        var packets = Reader(sent)
        while packets.available > 0, let kind = try? packets.u8(), let channel = try? packets.u32(),
            let body = try? packets.blob()
        {
            var r = Reader(Data(body.dropFirst(4)))
            guard kind == 2, (try? r.u8()) == 56, let count = try? r.u32() else { continue }
            let words = (0..<count).compactMap { _ in try? r.string() }
            asked.append(words)
            let said = answers[words.first ?? ""] ?? "Unknown Projects command."
            var answer = Writer()
            // A list, a name to a line, is an answer too.
            answer.tag(said.hasPrefix("{") || said.hasSuffix("\n") ? 18 : 4)
            answer.string(said)
            var whole = Writer()
            whole.blob(answer.data)
            let packet = Packet.make(2, channel, whole.data)
            Task { [bridge] in try? bridge?.receive(packet) }
        }
    }
}

/// What a computer tells of a project with several Git repositories, by the
/// examples that its own tests hold it to.
@Suite struct RepositoriesTests {
    private func told(_ part: String, _ name: String) throws -> [String: Any] {
        var file = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { file.deleteLastPathComponent() }
        file.append(path: "crates/moonship/tests/repositories/told.json")
        let all = try #require(JSONSerialization.jsonObject(with: Data(contentsOf: file)) as? [String: Any])
        let answers = try #require(all[part] as? [String: Any])
        return try #require(answers[name] as? [String: Any])
    }

    private func list(_ name: String, _ change: (inout [String: Any]) -> Void = { _ in }) throws -> ProjectCatalog {
        var list = try told("lists", name)
        change(&list)
        return try ProjectCatalog(reading: JSONSerialization.data(withJSONObject: list))
    }

    @Test func aRowNamesItsRepositoriesTheOneItsAgentsStartInFirst() throws {
        let list = try list("beside")
        #expect(list.holdsRepositories)
        let (project, work) = (list.workspaces[0], list.workspaces[1])
        #expect(project.repos.map(\.name) == ["web", "server"] && project.repos.map(\.branch) == ["main", "develop"])
        #expect(project.repos.map(\.at) == [".", "../server"])
        // The first is the row's own folder, by the row's own id.
        #expect(project.repos[0].id == project.id && work.repos[0].id == work.id)
        #expect(work.repos[1].folder == "/home/dev/Moonship Workspaces/web-0000/fix/server")
        #expect(work.repos[1].source == "/home/dev/server" && !work.repos[1].isMissing)
        // As the agents there name a file of each.
        #expect(work.repos.map { $0.path("src/a.rs") } == ["src/a.rs", "../server/src/a.rs"])
    }

    @Test func aRepositoryOfARowStandsAloneForWhatIsDoneInIt() throws {
        let work = try list("beside").workspaces[1]
        #expect(work.alone(work.repos[0]) == work)
        let server = work.alone(work.repos[1])
        #expect(server.id == work.repos[1].id && server.repos.isEmpty && server.isGit)
        #expect([server.folder, server.root, server.branch] == [work.repos[1].folder, "/home/dev/server", "ms/fix"])
        #expect(server.terminals == work.terminals && server.canDelete == work.canDelete && server.name == work.name)
    }

    @Test func aFolderWithoutGitHasNoRepositoryByItsOwnId() throws {
        let list = try list("inside a folder")
        for row in list.workspaces {
            #expect(!row.isGit && row.repos.map(\.name) == ["api", "web"] && row.repos.map(\.at) == ["api", "web"])
            #expect(!row.repos.contains { $0.id == row.id })
        }
    }

    /// It is on the branch that its repositories are on, as long as that is
    /// one, and is found by that of each.
    @Test func aFolderWithoutGitIsOnTheBranchOfItsRepositories() throws {
        #expect(try list("beside").workspaces.map(\.on) == ["main", "ms/fix"])
        #expect(try list("inside a folder").workspaces.map(\.on) == ["main", "ms/fix"])
        // One without any Git is on none.
        #expect(try list("one").workspaces.map(\.on) == ["main", ""])
        func apart(missing: Bool) throws -> ProjectWorkspace {
            try list("inside a folder") { list in
                var rows = list["workspaces"] as? [[String: Any]] ?? []
                var repos = rows[0]["repositories"] as? [[String: Any]] ?? []
                repos[0].merge(["branch": "next", "missing": missing]) { $1 }
                rows[0]["repositories"] = repos
                list["workspaces"] = rows
            }.workspaces[0]
        }
        let two = try apart(missing: false)
        #expect(two.on.isEmpty && two.branches == ["next", "main"])
        #expect(try apart(missing: true).on == "main")
        // The work's own says it for the others beside it.
        #expect(try list("beside").workspaces[0].branches == ["main", "develop"])
        #expect(try list("one").workspaces[0].branches == ["main"])
    }

    @Test func aRepositoryWhoseFolderIsGoneIsStillNamed() throws {
        let repos = try list("inside a repository").workspaces[0].repos
        #expect(repos.map(\.name) == ["app", "engine", "site"] && repos.map(\.isMissing) == [false, false, true])
    }

    @Test func aProjectOfOneRepositoryNamesNone() throws {
        let one = try list("one")
        #expect(one.holdsRepositories && one.workspaces.allSatisfy(\.repos.isEmpty))
        let earlier = try list("an earlier version")
        #expect(!earlier.holdsRepositories && earlier.workspaces.map(\.repos.count) == [0])
    }

    /// What cannot be read takes no row out of the list: it goes on as one
    /// of a project of one repository.
    @Test func aRowWhoseRepositoriesCannotBeReadIsStillThere() throws {
        func broken(_ change: (inout [[String: Any]]) -> Void) throws -> ProjectCatalog {
            try list("beside") { list in
                var rows = list["workspaces"] as? [[String: Any]] ?? []
                var repos = rows[1]["repositories"] as? [[String: Any]] ?? []
                change(&repos)
                rows[1]["repositories"] = repos
                list["workspaces"] = rows
            }
        }
        for change: (inout [[String: Any]]) -> Void in [
            { $0[1]["id"] = $0[0]["id"] }, { $0[1]["folder"] = "server" }, { $0[1]["source"] = "" },
            { $0[1]["name"] = "" },
            { $0[1]["at"] = nil }, { $0[1]["branch"] = 3 }, { $0[1]["folder"] = "/a\u{0}" },
            { repos in
                repos = (0..<65).map { at in
                    repos[1].merging(["id": String(format: "%032x", at)]) { $1 }
                }
            },
        ] {
            let list = try broken(change)
            #expect(list.workspaces.map(\.repos.count) == [2, 0])
            #expect(list.workspaces[1].name == "ms/fix")
        }
    }

    @Test func oneLookTellsWhatWaitsInEach() throws {
        func looks(_ name: String, row: Int, _ list: String? = nil) throws -> [RepositoryLook] {
            let work = try self.list(list ?? name).workspaces[row]
            let looks = try #require(RepositoryLook.all(ChatValue(told("changes", name)), of: work.id))
            return try work.repos.map { try #require(looks[$0.id.key]) }
        }
        let beside = try looks("beside", row: 1)
        #expect(beside.map(\.files) == [3, 0] && beside.map(\.staged) == [2, 0] && beside.map(\.ahead) == [0, 1])
        #expect(beside[0].added == 42 && beside[0].removed == 7 && beside[0].complete && beside[0].paused.isEmpty)
        #expect(beside.map(\.pull?.number) == [12, 8] && beside.map(\.pull?.checks) == ["passing", "failing"])
        #expect(beside[1].pull?.page?.absoluteString == "https://github.com/acme/server/pull/8")
        let folder = try looks("inside a folder", row: 1)
        #expect(folder.map(\.conflicts) == [2, 0] && folder.map(\.paused) == ["merge", ""] && folder[0].pull == nil)
        let inside = try looks("inside a repository", row: 0)
        #expect(inside.map(\.complete) == [true, false, true] && inside[1].behind == 2)
        #expect(inside.map(\.problem) == ["", "", "Its folder is not there."] && !inside.contains(where: \.waits))
        // The answer for another row says nothing of this one.
        let other = try list("beside").workspaces[0]
        #expect(RepositoryLook.all(ChatValue(try told("changes", "beside")), of: other.id) == nil)
        // One of its own programs that waits for a yes, which is no problem of
        // it, a word nobody knows, and a count that is none.
        let odd = ChatValue([
            "workspace": other.id.word,
            "repositories": [
                [
                    "id": other.id.word, "branch": "main", "allow": true, "paused": "sleep", "files": -3,
                    "problem": "This repository’s own Git settings run programs.",
                ], ["id": ""],
            ],
        ])
        let look = try #require(RepositoryLook.all(odd, of: other.id)?[other.id.key])
        #expect(look.waits && look.problem.isEmpty)
        #expect(look.paused.isEmpty && look.files == 0 && !look.complete)
    }

    @Test func aRepositoryReadWholeSaysTheSameAsTheLook() throws {
        let id = try list("beside").workspaces[1].repos[1].id
        let seen = PullNote(ChatValue(["number": 8, "state": "open"]), of: id.word)
        func look(_ more: String, before: String = "ms/fix") throws -> RepositoryLook {
            let json =
                #"{"version":1,"branch":"ms/fix","files":2,"added":4,"removed":1,"ahead":1,"behind":3"# + more + "}"
            let ship = try JSONDecoder().decode(ShipStatus.self, from: Data(json.utf8))
            return RepositoryLook(ship, of: id, before: RepositoryLook(branch: before, pull: seen))
        }
        let plain = try look(
            #","changes":[{"path":"a","from":"","status":"M","staged":true,"unstaged":false},{"path":"b","from":"","status":"M","staged":false,"unstaged":true}]"#
        )
        let counts = [plain.files, plain.staged, plain.added, plain.removed, plain.ahead, plain.behind]
        #expect(counts == [2, 1, 4, 1, 1, 3])
        // It asked no server: the pull request that was seen before stays, but
        // not over another branch, nor where the server knows of none.
        #expect(plain.pull?.number == 8 && plain.conflicts == 0 && !plain.waits)
        #expect(try look("", before: "main").pull == nil && look(#","checked":true"#).pull == nil)
        let told = try look(
            #","remoteless":true,"programs":{"allowed":false,"list":[{"key":"pre-commit","hook":true}]},"pr":{"number":9,"title":"Fix","url":"https://x.dev/9","state":"draft","checks":"running"},"paused":{"operation":"rebase","onto":"main","branch":"ms/fix","conflicts":["a","b"],"unresolved":["b"]}"#
        )
        #expect(told.ahead == 0 && told.waits && told.conflicts == 1 && told.paused == "rebase")
        #expect(told.pull?.number == 9 && told.pull?.state == "draft" && told.pull?.checks == "running")
        // A conflict that no operation waits for, as one that came back from
        // the stash: Git has it staged, and it cannot be committed.
        let left = try look(
            #","changes":[{"path":"a","from":"","status":"U","staged":true,"unstaged":false},{"path":"b","from":"","status":"M","staged":true,"unstaged":false}]"#
        )
        #expect(left.conflicts == 1 && left.staged == 1 && left.paused.isEmpty)
        // Of one without a remote both say where its commits are alone.
        let reason = #","reason":"Add a Git remote named origin or set the upstream in Terminal.""#
        let alone = try look(#","remoteless":true"# + reason)
        #expect(alone.ahead == 0 && alone.problem == "Only on this computer")
        #expect(try look(reason).problem.isEmpty && look(#","remoteless":true"#).problem.isEmpty)
    }

    @Test func twoLooksSawTheSameWhereTheyCountTheSame() {
        let one = RepositoryLook(branch: "main", files: 2, added: 4, removed: 1, ahead: 1)
        #expect(one.changed && one.counts(as: RepositoryLook(branch: "main", files: 2, added: 4, removed: 1, ahead: 1)))
        // Lines that one of them did not count to the end say nothing.
        #expect(one.counts(as: RepositoryLook(branch: "main", files: 2, added: 3, complete: false, ahead: 1)))
        #expect(!one.counts(as: RepositoryLook(branch: "main", files: 2, added: 5, removed: 1, ahead: 1)))
        #expect(!one.counts(as: RepositoryLook(branch: "dev", files: 2, added: 4, removed: 1, ahead: 1)))
        #expect(!one.counts(as: RepositoryLook(branch: "main", files: 2, staged: 1, added: 4, removed: 1, ahead: 1)))
        #expect(!RepositoryLook(branch: "main", ahead: 1).changed)
        #expect(RepositoryLook(branch: "main", paused: "merge").changed)
    }

    @Test func theChangesAndTheFilesOfARepositoryAreAskedForByItsId() async throws {
        let repo = try list("beside").workspaces[1].repos[1]
        let name = Data([UInt8](repeating: 0, count: 15) + [4])
        let greeting = try Greeting(hello)
        var review = try GitReview(repo.id, greeting: greeting)
        review.source = .revision(Data("abc".utf8))
        var data = try Request.review(review).encode()
        var r = Reader(data)
        #expect(try r.u32() == UInt32(data.count - 4))
        #expect(try r.u8() == 45)
        #expect(try r.u32() == 0)
        #expect(try r.blob() == name)
        #expect(try r.blob() == Data([2]))
        #expect(try r.blob() == Data("abc".utf8))
        #expect(r.available == 0)

        // One turn of a chat: the trees it began and ended with.
        let (began, ended) = (String(repeating: "1a", count: 20), String(repeating: "f0", count: 20))
        let turn = try #require(ReviewRevision(began: began, ended: ended, name: "turn 1 of the chat"))
        review.source = .init(turn)
        data = try Request.review(review).encode()
        r = Reader(data)
        #expect(try r.u32() == UInt32(data.count - 4))
        #expect(try r.u8() == 45)
        #expect(try r.u32() == 0)
        #expect(try r.blob() == name)
        #expect(try r.blob() == Data([3]))
        #expect(try r.blob() == Data(repeating: 0x1a, count: 20))
        #expect(try r.blob() == Data(repeating: 0xf0, count: 20))
        #expect(r.available == 0)
        // Its notes stay with it: another turn has another id.
        #expect(turn.id.count == 32 && ReviewRevision(began: began, ended: began, name: turn.name)?.id != turn.id)
        for wrong in ["", "1a", String(ended.dropLast(2)), "+" + ended.dropFirst()] {
            #expect(ReviewRevision(began: began, ended: wrong, name: "") == nil, "\(wrong)")
            #expect(ReviewRevision(began: wrong, ended: wrong, name: "") == nil, "\(wrong)")
        }

        let files = try ProjectFileRequest(repo.id, greeting: greeting)
        data = try Request.document(files).encode()
        r = Reader(data)
        #expect(try r.u32() == UInt32(data.count - 4))
        #expect(try r.u8() == 47)
        #expect(try r.u32() == 0)
        #expect(try r.blob() == name)
        #expect(try r.u32() == 0)
        #expect(r.available == 0)

        // What came of it is that repository's, and no Terminal's.
        var listing = Writer()
        listing.tag(1)
        listing.string(repo.folder)
        listing.blob(Data(repeating: 7, count: 32))
        listing.u32(1)
        listing.u32(0)
        let read = try await files.list(listing.data)
        #expect(read.matches(greeting, of: repo.id))
        #expect(try !read.matches(greeting, of: list("beside").workspaces[1].id))
        #expect(!read.matches(nil, of: repo.id) && !read.matches(greeting, terminal: 0, folder: repo.folder))
    }

    /// The table the phone carries, which is Android's word for word.
    private func turkish() throws -> ChatWords {
        var file = URL(fileURLWithPath: #filePath)
        for _ in 0..<4 { file.deleteLastPathComponent() }
        file.append(path: "App/tr.lproj/Engine.strings")
        return ChatWords(try #require(NSDictionary(contentsOf: file) as? [String: String]))
    }

    /// A repository that joined, a branch made in each of several, a fork
    /// over them and their deletion.
    @Test func whatBecameOfABranchInSeveralIsSaidInTurkish() throws {
        let words = try turkish()
        for (english, turkish) in [
            (
                "server was added. Claude Code has it from the next message on.",
                "server eklendi. Claude Code bir sonraki mesajdan itibaren ona erişebilir."
            ),
            (
                "docs and api were added. Codex has them from the next message on.",
                "docs ve api eklendi. Codex bir sonraki mesajdan itibaren onlara erişebilir."
            ),
            (
                "Claude Code did not get the message. The folder server is not trusted.",
                "Claude Code mesajı almadı. server klasörüne güvenilmiyor."
            ),
            (
                "Claude Code did not get the message. The folders api, server and docs are not trusted.",
                "Claude Code mesajı almadı. api, server ve docs klasörlerine güvenilmiyor."
            ),
            (
                "Forked from a conversation with Codex after this answer, into a workspace of its own on branch ms/fix in web and server, with the files as they were then. What is said here does not go there.",
                "Codex ile bir konuşmadan, bu yanıttan sonra, web ve server depolarının ms/fix dalında kendi çalışma alanına, dosyalar o zamanki hâlleriyle çatallandı. Burada söylenenler oraya gitmez."
            ),
            (
                "Forked from “Mend the parser” after this answer, into a workspace of its own on branch ms/fix in web and server, with the files as they were then. What is said here does not go there.",
                "“Mend the parser” konuşmasından, bu yanıttan sonra, web ve server depolarının ms/fix dalında kendi çalışma alanına, dosyalar o zamanki hâlleriyle çatallandı. Burada söylenenler oraya gitmez."
            ),
            (
                "Continues “Mend the parser. Then test it”, a conversation with Codex. What was said there goes along with your first message here.",
                "Codex ile “Mend the parser. Then test it” konuşmasını sürdürür. Orada söylenenler buradaki ilk mesajınızla birlikte gider."
            ),
            (
                "server has a branch ms/fix already. Write another name, or untick server.",
                "server deposunda ms/fix dalı zaten var. Başka bir ad yazın ya da server deposunun işaretini kaldırın."
            ),
            (
                "web has a branch ms/fix already. Write another name. Nothing was made.",
                "web deposunda ms/fix dalı zaten var. Başka bir ad yazın. Hiçbir şey oluşturulmadı."
            ),
            (
                "web, server and 2 more in this folder are Git repositories already.",
                "Bu klasördeki web, server ve 2 klasör daha zaten Git deposu."
            ),
            (
                "Git couldn’t delete the folder of web. Deleted so far: server, docs.",
                "Git, web deposunun klasörünü silemedi. Şimdiye kadar silinenler: server, docs."
            ),
            (
                "No branch was made in server. Its folder is not there.",
                "server deposunda dal açılmadı. Klasörü yerinde değil."
            ),
            (
                "No branch was made in notes. Make the first commit there to start branches.",
                "notes deposunda dal açılmadı. Dal açmak için orada ilk commit’i yapın."
            ),
            (
                "server is not at /home/dev/server any more. Add it to the project from where it is now first.",
                "server artık burada değil: /home/dev/server. Önce onu şimdi bulunduğu yerden projeye ekleyin."
            ),
            (
                "The project’s folder is not at /home/dev/acme any more. Say on its page where it is now first.",
                "Projenin klasörü artık burada değil: /home/dev/acme. Önce projenin sayfasında şimdi nerede olduğunu söyleyin."
            ),
            (
                "server is a worktree of the same repository as web, which is in this project already.",
                "server, bu projede zaten olan web ile aynı deponun bir worktree’si."
            ),
            // What is said of one begins with its name, which stays as it is,
            // and so does what the table does not know.
            (
                "server: No space left on the disk. Nothing was made.",
                "server: Diskte yer kalmadı. Hiçbir şey oluşturulmadı."
            ),
            (
                "server: This branch or folder already exists. Choose another name.",
                "server: Bu dal ya da klasör zaten var. Başka bir ad seçin."
            ),
            (
                "server: Git could not make its folder: invalid reference. The branch ms/fix is still in web, server and docs.",
                "server: Git klasörünü oluşturamadı: invalid reference. ms/fix dalı hâlâ web, server ve docs depolarında."
            ),
            (
                "server: Git can’t read this worktree. Check /home/dev/server in a Terminal.",
                "server: Git bu worktree’yi okuyamıyor. /home/dev/server klasörüne bir Terminal’de bakın."
            ),
            ("server: fatal: bad object.", "server: fatal: bad object."),
        ] {
            #expect(words.sentences(english) == turkish)
        }
    }

    /// What the computer says of several repositories.
    @Test func whatTheComputerSaysOfSeveralIsSaidInTurkish() throws {
        let words = try turkish()
        for (english, turkish) in [
            ("Setting up server: uv sync", "server kuruluyor: uv sync"),
            ("Setting up: pnpm install: twice", "Kuruluyor: pnpm install: twice"),
            ("Setting up server", "server kuruluyor"),
            ("Set up acme/server", "acme/server kurulumu"),
            ("Setup of server failed", "server kurulumu başarısız oldu"),
            ("Setup of server ended with 4.", "server kurulumu 4 koduyla bitti."),
            ("Setup of server was stopped.", "server kurulumu durduruldu."),
            ("Setup of server may have run.", "server kurulumu çalışmış olabilir."),
            ("Moonship could not run the setup of server: No such file", "Moonship server kurulumunu çalıştıramadı: No such file"),
            ("Go On", "Devam Et"),
            ("web and server are still open.", "web ve server hâlâ açık."),
            ("server is still open.", "server hâlâ açık."),
            ("4 other repositories are still open.", "4 depo daha açık."),
            (
                "Went back to before “Fix it”. The files were taken back too, in web. Those in server and docs stay as they are.",
                "“Fix it” öncesine dönüldü. web deposundaki dosyalar da geri alındı. server ve docs depolarındakiler olduğu gibi kalıyor."
            ),
            // A reason the table knows is said with the sentence it stands in; another as it came.
            (
                "server could not be taken back: That checkpoint is no longer kept. Nothing was changed.",
                "server geri alınamadı: O kontrol noktası artık tutulmuyor. Hiçbir şey değişmedi."
            ),
            (
                "Those in server stay as they are: Git could not keep the files.",
                "server deposundakiler olduğu gibi kalıyor: Git dosyaları tutamadı."
            ),
            (
                "Those in server stay as they are: fatal: bad object.",
                "server deposundakiler olduğu gibi kalıyor: fatal: bad object."
            ),
            (
                "Those in server stay as they are: its Git repository has too many files to keep at every message.",
                "server deposundakiler olduğu gibi kalıyor: Git deposunda her mesajda tutulamayacak kadar çok dosya var."
            ),
            (
                "server could not be taken back: none of its files could be written. Nothing was changed.",
                "server geri alınamadı: dosyalarının hiçbiri yazılamadı. Hiçbir şey değişmedi."
            ),
            (
                "server could not be taken back: it is in a partial clone, whose files Git may fetch from the network to read them. Nothing was changed.",
                "server geri alınamadı: kısmi bir klonda; Git dosyaları okumak için onları ağdan indirebilir. Hiçbir şey değişmedi."
            ),
            (
                "Turns here cannot be taken back with their files in server: it is in a partial clone, whose files Git may fetch from the network to read them.",
                "Buradaki turlar server deposundaki dosyalarıyla birlikte geri alınamaz: kısmi bir klonda; Git dosyaları okumak için onları ağdan indirebilir."
            ),
            (
                "This turn could not be recorded in web, so its files there cannot be taken back: it was typed in the Terminal, where its files are not kept as a turn begins.",
                "Bu tur web deposunda kaydedilemedi, bu yüzden oradaki dosyaları geri alınamaz: Terminal’de yazıldı; orada bir tur başlarken dosyaları tutulmuyor."
            ),
            // Other agents work in the repositories beside the conversation's own.
            (
                "Those in server stay as they are: another agent worked in it at the same time.",
                "server deposundakiler olduğu gibi kalıyor: aynı anda orada başka bir ajan çalıştı."
            ),
            (
                "Those in server stay as they are: Moonship could not tell whether another agent worked in it at the same time.",
                "server deposundakiler olduğu gibi kalıyor: Moonship aynı anda orada başka bir ajanın çalışıp çalışmadığını öğrenemedi."
            ),
            (
                "The files cannot be taken back in web: another agent worked in it at the same time.",
                "web deposundaki dosyalar geri alınamaz: aynı anda orada başka bir ajan çalıştı."
            ),
            (
                "A deletion that was cut off left its files at /home/dev/.fix. There are others at /home/dev/fix by now: move those away first.",
                "Yarıda kalan bir silmenin dosyaları şurada duruyor: /home/dev/.fix. Şurada artık başka dosyalar var: /home/dev/fix. Önce onları başka yere taşıyın."
            ),
            (
                "Only on this computer",
                "Yalnızca bu bilgisayarda"
            ),
            (
                "web: Everything is pushed.",
                "web: Her şey gönderildi."
            ),
            // What an agent was told of them: our words to it stay as it got them.
            (
                "Kimi was told: This work has several Git repositories: web (here), server (../server). Each has its own branch and commits.",
                "Kimi ajanına şu söylendi: This work has several Git repositories: web (here), server (../server). Each has its own branch and commits."
            ),
            (
                "Kimi was told where server is. It may ask before it changes files there.",
                "server deposunun yeri Kimi ajanına söylendi. Oradaki dosyaları değiştirmeden önce sorabilir."
            ),
            (
                "Kimi was told where api, server and docs are. It may ask before it changes files there.",
                "api, server ve docs depolarının yeri Kimi ajanına söylendi. Oradaki dosyaları değiştirmeden önce sorabilir."
            ),
            (
                "This Codex works in one folder. It may ask before it changes files in server.",
                "Bu Codex tek bir klasörde çalışıyor. server deposundaki dosyaları değiştirmeden önce sorabilir."
            ),
            (
                "This Codex works in one folder. It may ask before it changes files in api, server and docs.",
                "Bu Codex tek bir klasörde çalışıyor. api, server ve docs depolarındaki dosyaları değiştirmeden önce sorabilir."
            ),
        ] {
            #expect(words.sentences(english) == turkish)
        }
    }

    private func id(_ at: Int) -> String { String(format: "%032x", at) }
    private func key(_ at: Int) -> String { String(format: "%064x", at) }

    /// One of the answers about work in several, with a change made to it.
    private func works(_ name: String, _ change: (inout [String: Any]) -> Void = { _ in }) throws -> String {
        var answer = try told("works", name)
        change(&answer)
        return String(decoding: try JSONSerialization.data(withJSONObject: answer), as: UTF8.self)
    }

    /// A computer with the list "beside", and its two rows: the project and
    /// a piece of work.
    @MainActor private func computer(_ answers: [String: String]) async throws
        -> (computer: Answering, project: ProjectWorkspace, work: ProjectWorkspace)
    {
        let list = String(
            decoding: try JSONSerialization.data(withJSONObject: told("lists", "beside")), as: UTF8.self)
        let computer = try Answering(answers.merging(["list": list]) { $1 })
        let rows = try await computer.bridge.projects().workspaces
        return (computer, rows[0], rows[1])
    }

    @Test @MainActor func eachRepositorySaysWhereANewBranchWouldStart() async throws {
        let (computer, project, _) = try await computer(["bases": works("bases")])
        let bridge = try #require(computer.bridge)
        let read = try await bridge.bases(of: project.id)
        #expect(computer.asked("bases") == [["bases", id(1)]])
        #expect(read.bases.map(\.name) == ["half-done", "main"] && read.changed == 0)
        #expect(read.bases.map(\.current) == [true, false] && read.bases.map(\.main) == [false, true])
        #expect(read.repos.map(\.name) == ["web", "server", "notes"])
        #expect(read.repos.map(\.ticked) == [true, true, false])
        #expect(read.repos.map(\.from?.name) == ["main", "develop", nil])
        #expect(read.repos.map(\.here?.name) == ["half-done", "develop", nil])
        #expect(read.repos.map(\.why) == ["", "", "Make the first commit there to start branches."])
        #expect(read.repos.map(\.at) == [".", "../server", "../notes"])
        #expect(read.repos[0].id == project.id && read.beside.isEmpty && read.left.isEmpty)

        computer.answers["bases"] = try works("bases in a folder")
        let folder = try await bridge.bases(of: project.id)
        #expect(folder.beside == ["README.md", "docs"] && folder.left == ["recording.mov"])
        #expect(folder.repos.map(\.from?.id.digits) == [key(1), key(2)] && folder.repos.map(\.at) == ["api", "web"])

        // One without a place to start from has no tick, whatever is told.
        func change(_ at: Int, _ what: @escaping (inout [String: Any]) -> Void) throws -> String {
            try works("bases") { told in
                var all = told["repositories"] as? [[String: Any]] ?? []
                what(&all[at])
                told["repositories"] = all
            }
        }
        computer.answers["bases"] = try change(2) { $0["ticked"] = true }
        #expect(try await bridge.bases(of: project.id).repos[2].ticked == false)
        // The way there is for names alone: one it is not told of can start
        // all the same.
        for way in ["a\nb", 3, nil] as [Any?] {
            computer.answers["bases"] = try change(1) { $0["at"] = way }
            #expect(try await bridge.bases(of: project.id).repos[1].at == "")
        }
        // One that says neither where nor why cannot be offered.
        for told in try [
            change(1) { $0["from"] = nil }, change(1) { $0["here"] = "main" }, change(2) { $0["why"] = nil },
            change(1) { $0["id"] = "00000000000000000000000000000001" },
            change(1) { $0["from"] = ["key": "main", "name": "main", "detail": "", "short": "0"] },
        ] {
            computer.answers["bases"] = told
            await #expect(throws: BridgeFailure.malformed) { try await bridge.bases(of: project.id) }
        }
        // One repository, and a computer that keeps one for each project.
        computer.answers["bases"] = try works("bases") { $0["repositories"] = nil }
        #expect(try await bridge.bases(of: project.id).repos.isEmpty)
        // Nothing was committed anywhere yet.
        computer.answers["bases"] = "Make the first commit before creating a workspace."
        await #expect(throws: WorkspaceIssue.noHistory) { try await bridge.bases(of: project.id) }
    }

    @Test @MainActor func theFilesOfARepositoryAreToldAsTheyAreThereAndAsTheyAreOnABranch() async throws {
        let (computer, project, _) = try await computer(["files": "README.md\nsrc/a b.rs\nsrc/ı\r.rs\n"])
        let bridge = try #require(computer.bridge)
        let server = project.repos[1].id
        let names = ["README.md", "src/a b.rs", "src/ı\r.rs"]
        #expect(try await bridge.files(of: server) == names)
        #expect(try await bridge.files(of: server, on: Data(digits: key(3))) == names)
        #expect(computer.asked("files") == [["files", id(2)], ["files", id(2), key(3)]])
        computer.answers["files"] = nil
        await #expect(throws: BridgeFailure.remote("Unknown Projects command.")) { try await bridge.files(of: server) }
        // The ids of another connection name nothing on this one.
        let (_, other, _) = try await self.computer([:])
        await #expect(throws: WorkspaceIssue.changed) { try await bridge.files(of: other.id) }
    }

    @Test @MainActor func aStartNamesTheRepositoriesAndWhereItBeginsInEach() async throws {
        let (computer, project, _) = try await computer(["bases": works("bases"), "create": works("created")])
        let bridge = try #require(computer.bridge)
        let bases = try await bridge.bases(of: project.id)
        let develop = try #require(bases.repos[1].here)
        func start(_ several: BranchInEach?, base: Data? = nil) async throws -> StartedWorkspace {
            try await bridge.start(
                from: project, name: "Fix login", base: base, latest: true, agent: "claude", task: "Fix it",
                several: several)
        }
        let made = try await start(BranchInEach(in: nil))
        #expect(made.terminal == 1)
        #expect(made.name == "Fix login")
        _ = try await start(
            BranchInEach(in: bases.repos.prefix(2).map(\.id), from: [.init(bases.repos[1].id, from: develop)]))
        _ = try await start(nil, base: bases.bases[1].id)
        let end = ["--agent", "claude", "--task", "Fix it"]
        #expect(
            computer.asked("create") == [
                ["create", id(1), "Fix login"] + end,
                ["create", id(1), "Fix login", "--repositories", id(1) + "," + id(2), "--from", id(2), key(3)] + end,
                ["create", id(1), "Fix login", "--latest", key(2)] + end,
            ])

        // A name that is taken in one of them is taken: another is tried.
        computer.answers["create"] = "server has a branch ms/fix-login already. Write another name, or untick server."
        await #expect(throws: WorkspaceIssue.conflict) { try await start(BranchInEach(in: nil)) }
        // Somebody made that branch in this moment: the next one is tried only
        // where nothing is left of this one.
        let taken = "server has a branch ms/fix-login already. Write another name, or untick server."
        computer.answers["create"] = taken + " Nothing was made."
        await #expect(throws: WorkspaceIssue.conflict) { try await start(BranchInEach(in: nil)) }
        for left in [
            " The branch ms/fix-login is still in web.",
            " What was made of it is still in /home/dev/Moonship Workspaces/web-0000/fix-login.",
        ] {
            computer.answers["create"] = taken + left
            await #expect(throws: BridgeFailure.remote(taken + left)) { try await start(BranchInEach(in: nil)) }
        }
        computer.answers["create"] = "server: No space left on the disk. Nothing was made."
        await #expect(throws: BridgeFailure.remote("server: No space left on the disk. Nothing was made.")) {
            try await start(BranchInEach(in: nil))
        }
        // The ids of another connection name nothing on this one.
        let (_, other, _) = try await self.computer([:])
        await #expect(throws: WorkspaceIssue.changed) { try await start(BranchInEach(in: [other.id])) }
    }

    @Test @MainActor func oneMoreJoinsAPieceOfWork() async throws {
        let (computer, project, work) = try await computer(["join": works("joined")])
        let bridge = try #require(computer.bridge)
        let server = project.repos[1].id
        let joined = try await bridge.join(server, to: work.id)
        #expect(joined.name == "notes" && joined.warning == nil)
        #expect(joined.folder == "/home/dev/Moonship Workspaces/web-0000/fix-login/notes")
        #expect(computer.asked("join") == [["join", work.id.word, id(2)]])
        computer.answers["join"] = try works("joined") { $0["warning"] = "notes could not be copied." }
        #expect(try await bridge.join(server, to: work.id).warning == "notes could not be copied.")
        computer.answers["join"] = try works("joined") { $0["folder"] = "notes" }
        await #expect(throws: BridgeFailure.malformed) { try await bridge.join(server, to: work.id) }
    }

    @Test @MainActor func aDeletionTellsWhatGoesOfEachAndWhatIsKept() async throws {
        let (computer, _, work) = try await computer([:])
        let bridge = try #require(computer.bridge)
        func seen(_ change: (inout [String: Any]) -> Void = { _ in }) async throws -> DeletionPreview {
            computer.answers["delete"] = try works("deletion") {
                $0["workspace"] = id(3)
                change(&$0)
            }
            return try await bridge.previewDeletion(work.id)
        }
        let plan = try await seen()
        #expect(plan.uncommitted == 1 && plan.commits == 1 && plan.terminals.count == 1)
        #expect(plan.lost == ["server/.env.local", "notes.md"] && plan.beside == ["notes.md"])
        #expect(plan.repos.map(\.name) == ["web", "server", "notes"])
        #expect(plan.repos.map(\.commits) == [1, 0, 0] && plan.repos.map(\.uncommitted) == [0, 1, 0])
        #expect(plan.repos.map(\.lost) == [[], [".env.local"], []])
        #expect(plan.repos.allSatisfy { $0.branch == "ms/fix-login" && $0.more == 0 })
        computer.answers["delete"] = try works("deleted")
        let done = try await bridge.delete(plan)
        #expect(done.stash == "Moonship workspace \"Fix login\"" && done.branch == "ms/fix-login")
        #expect(
            done.repos == [
                RepositoryKept(name: "web", stash: "", branch: "ms/fix-login"),
                RepositoryKept(name: "server", stash: done.stash, branch: ""),
                RepositoryKept(name: "notes", stash: "", branch: ""),
            ])
        #expect(computer.asked("delete").last == ["delete", work.id.word, plan.key])
        // With one repository there is none of it.
        let one = try await seen { ($0["repositories"], $0["loose"]) = (nil, nil) }
        #expect(one.repos.isEmpty && one.beside.isEmpty && one.lost.count == 2)
        computer.answers["delete"] = try works("deleted") { $0["repositories"] = nil }
        #expect(try await bridge.delete(one).repos.isEmpty)
    }

    @Test func aRepositoryThatCannotBeReadSaysWhy() throws {
        let call = try GitReview(list("beside").workspaces[0].id, greeting: Greeting(hello))
        func refusal(_ words: String) -> Data {
            var w = Writer()
            w.tag(0)
            w.string(words)
            return w.data
        }
        #expect(throws: NoLines.notText) { try call.response(refusal("This file has no lines to show."), 2) }
        #expect(throws: BridgeFailure.remote("Its folder is not there.")) {
            try call.response(refusal("This workspace or its folder is gone. Refresh Changes."), 1)
        }
    }

    @Test func ofSeveralPullRequestsTheOneThatNeedsALookComesFirst() throws {
        func note(_ number: Int, _ state: String = "open", _ more: [String: Any] = [:]) throws -> PullNote {
            try #require(PullNote(ChatValue(["number": number, "state": state].merging(more) { $1 }), of: "w"))
        }
        let merged = try note(1, "merged")
        let plain = try note(2)
        let running = try note(3, "open", ["checks": "running"])
        let waits = try note(4, "open", ["checks": "waiting"])
        let failing = try note(5, "draft", ["checks": "failing"])
        let conflict = try note(6, "open", ["conflict": true])
        let order = [failing, conflict, waits, running, plain, merged, try note(8, "closed")]
        for at in order.indices { #expect(PullNote.first(of: order[at...].reversed()) == order[at]) }
        #expect(PullNote.first(of: []) == nil)
        // Of two alike the one that comes first.
        let asked = try note(9, "open", ["checks": "passing", "review": "changes"])
        #expect(PullNote.first(of: [plain, asked]) == plain && PullNote.first(of: [asked, plain]) == asked)
        // One that is over says nothing of its checks.
        #expect(try PullNote.first(of: [note(7, "closed", ["checks": "failing"]), plain]) == plain)
    }
}
