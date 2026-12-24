import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// What the question before a deletion says. Its English is the window's,
/// whose own tests hold the same sentences, as Android's do.
struct LossWordsTests {
    private final class Here {}
    private let words = LossWords(bundle: Bundle(for: Here.self))
    private var local: LossWords {
        get throws {
            LossWords(
                bundle: try #require(Bundle.main.path(forResource: "tr", ofType: "lproj").flatMap(Bundle.init(path:))))
        }
    }

    private func says(_ plan: DeletionPreview, _ words: LossWords) -> [String] {
        words.lost(plan) + [words.goes(plan)] + [words.gone(plan), words.stash(plan)].compactMap { $0 }
    }

    private struct Part {
        let name: String
        var commits = 0, uncommitted = 0
        var lost = [String]()
        var more = 0
        var branch = "ms/fix"
    }

    private func decoded<T: Decodable>(_ answer: [String: Any], as type: T.Type = T.self) throws -> T {
        let decoder = JSONDecoder()
        decoder.userInfo[try #require(CodingUserInfoKey(rawValue: "projectConnection"))] = UUID()
        return try decoder.decode(T.self, from: Data(Told.text(answer).utf8))
    }

    /// As a computer tells it: the sums first, then each of `parts`, where
    /// there are any.
    private func told(
        _ folder: String, _ sums: Part, _ parts: [Part] = [], loose: [String] = []
    ) throws -> DeletionPreview {
        func fields(_ part: Part) -> [String: Any] {
            [
                "uncommitted": part.uncommitted, "branch": part.branch, "commits": part.commits, "lost": part.lost,
                "more": part.more,
            ]
        }
        var answer = fields(sums).merging([
            "version": 1, "workspace": "w", "key": String(repeating: "0", count: 64), "name": "Fix login",
            "folder": folder,
            "terminals": [Int](),
        ]) { $1 }
        if !parts.isEmpty {
            answer["loose"] = loose
            answer["repositories"] = parts.enumerated().map { at, part in
                fields(part).merging([
                    "id": String(format: "%032x", at + 1), "name": part.name, "folder": "/w/fix/" + part.name,
                ]) { $1 }
            }
        }
        return try decoded(answer)
    }

    private func deletion(_ parts: [Part], loose: [String] = [], more: Int = 0) throws -> DeletionPreview {
        let lost = parts.flatMap { part in part.lost.map { part.name + "/" + $0 } } + loose
        let sums = Part(
            name: "", commits: parts.map(\.commits).reduce(0, +), uncommitted: parts.map(\.uncommitted).reduce(0, +),
            lost: lost, more: parts.map(\.more).reduce(0, +) + more, branch: parts.first?.branch ?? "")
        return try told("deleted", sums, parts, loose: loose)
    }

    @Test func ofSeveralRepositoriesItIsSaidWhatEachLosesAndKeeps() throws {
        let plan: DeletionPreview = try decoded(Told.repositories("works", "deletion"))
        #expect(
            says(plan, words) == [
                "Lost for good, as Git ignores them: server/.env.local.",
                "Lost for good, made or changed beside the repositories: notes.md.",
                "Their folders go. The branch ms/fix-login goes too in server and notes; web’s stays: 1 commit is nowhere else.",
                "1 uncommitted file of server is kept in Git’s stash.",
            ])
        #expect(
            try says(plan, local) == [
                "Git bunları yok saydığı için kalıcı olarak kaybolur: server/.env.local.",
                "Depoların yanında eklenen ya da değişen şunlar kalıcı olarak kaybolur: notes.md.",
                "Klasörleri silinir. ms/fix-login dalı server ve notes depolarında da silinir; web deposundaki kalır: 1 commit başka hiçbir yerde yok.",
                "server deposundaki 1 commit edilmemiş dosya Git’in stash’inde saklanır.",
            ])
        // Each repository has a word before any has a second.
        let all = try deletion([
            Part(name: "web", uncommitted: 1, lost: ["a", "b", "c", "d", "e"], more: 2),
            Part(name: "server", commits: 2, uncommitted: 3, lost: [".env.local"]), Part(name: "docs"),
        ])
        #expect(
            says(all, words) == [
                "Lost for good, as Git ignores them: web/a, web/b, web/c, server/.env.local and 4 more.",
                "Their folders go. The branch ms/fix goes too in web and docs; server’s stays: 2 commits are nowhere else.",
                "1 uncommitted file of web and 3 of server are kept in Git’s stash.",
            ])
        let turkish = try says(all, local)
        #expect(
            turkish[0]
                == "Git bunları yok saydığı için kalıcı olarak kaybolur: web/a, web/b, web/c, server/.env.local ve 4 tane daha."
        )
        #expect(
            turkish[2] == "web deposundaki 1 ve server deposundaki 3 commit edilmemiş dosya Git’in stash’inde saklanır."
        )
        let many = try deletion(
            [("a", 1), ("b", 2), ("c", 3), ("d", 3), ("e", 0)].map { Part(name: $0, uncommitted: $1) })
        #expect(words.stash(many) == "9 uncommitted files of 4 repositories are kept in Git’s stash.")
        #expect(try local.stash(many) == "4 depodaki commit edilmemiş 9 dosya Git’in stash’inde saklanır.")
    }

    @Test func theirBranchIsSaidAsOneWhereItIsOne() throws {
        func part(_ name: String, _ commits: Int = 0, on branch: String = "ms/fix") -> Part {
            Part(name: name, commits: commits, branch: branch)
        }
        let cases: [([Part], String, String)] = [
            (
                [part("web"), part("server")], "The folders and branches of web and server go.",
                "web ve server depolarının klasörleri ve dalları silinir."
            ),
            (
                [part("web"), part("server", 2)],
                "Their folders go. web’s branch ms/fix goes too; server’s stays: 2 commits are nowhere else.",
                "Klasörleri silinir. web deposundaki ms/fix dalı da silinir; server deposundaki kalır: 2 commit başka hiçbir yerde yok."
            ),
            (
                [part("docs"), part("web", 1), part("server", 2)],
                "Their folders go. docs’ branch ms/fix goes too; it stays in web and server: 3 commits are nowhere else.",
                "Klasörleri silinir. docs deposundaki ms/fix dalı da silinir; web ve server depolarında kalır: 3 commit başka hiçbir yerde yok."
            ),
            (
                [part("web", 1), part("server", 2)],
                "Their folders go. The branch ms/fix stays in web and server: 3 commits are nowhere else.",
                "Klasörleri silinir. ms/fix dalı web ve server depolarında kalır: 3 commit başka hiçbir yerde yok."
            ),
            (
                [part("a"), part("b"), part("c"), part("d"), part("e", 1)],
                "Their folders go. The branch ms/fix goes too in 4 repositories; e’s stays: 1 commit is nowhere else.",
                "Klasörleri silinir. ms/fix dalı 4 depoda da silinir; e deposundaki kalır: 1 commit başka hiçbir yerde yok."
            ),
            // A branch of another name was checked out in one of them, or none.
            (
                [part("web"), part("server", 2, on: "try")],
                "Their folders go. web’s branch ms/fix goes too; server’s branch try stays: 2 commits are nowhere else.",
                "Klasörleri silinir. web deposundaki ms/fix dalı da silinir; server deposundaki try dalı kalır: 2 commit başka hiçbir yerde yok."
            ),
            (
                [part("web", on: ""), part("server", 2, on: "try")],
                "Their folders go. server’s branch try stays: 2 commits are nowhere else.",
                "Klasörleri silinir. server deposundaki try dalı kalır: 2 commit başka hiçbir yerde yok."
            ),
            (
                [part("web"), part("api", on: "try"), part("docs", 1), part("server", 1)],
                "Their folders go. The branches of web and api go too; the branches of docs and server stay: 2 commits are nowhere else.",
                "Klasörleri silinir. web ve api depolarının dalları da silinir; docs ve server depolarının dalları kalır: 2 commit başka hiçbir yerde yok."
            ),
            (
                [part("web", 1), part("api", 1, on: "try")],
                "Their folders go. The branches of web and api stay: 2 commits are nowhere else.",
                "Klasörleri silinir. web ve api depolarının dalları kalır: 2 commit başka hiçbir yerde yok."
            ),
            (
                [part("web", on: ""), part("server", on: "")], "The folders of web and server go.",
                "web ve server depolarının klasörleri silinir."
            ),
            (
                ["a", "b", "c", "d"].map { part($0, on: "") }, "The folders of 4 repositories go.",
                "4 deponun klasörleri silinir."
            ),
        ]
        for (parts, says, turkish) in cases {
            let plan = try deletion(parts)
            #expect(words.goes(plan) == says)
            #expect(try local.goes(plan) == turkish)
        }
    }

    /// Nothing is deleted of one whose folder was gone before: the others go
    /// by their names then, also where one is left.
    @Test func ofOneWhoseFolderIsGoneAlreadyItIsSaidThatNothingIsDeleted() throws {
        // Those of the list, of which the computer's answer has the first.
        func all(_ names: [String], _ words: LossWords) throws -> LossWords {
            let rows = names.enumerated().map { at, name in
                [
                    "id": String(format: "%032x", at + 1), "name": name, "at": name, "folder": "/w/fix/" + name,
                    "source": "/w/" + name, "branch": "ms/fix",
                ]
            }
            let decoder = JSONDecoder()
            decoder.userInfo[try #require(CodingUserInfoKey(rawValue: "projectConnection"))] = UUID()
            var words = words
            words.all = try decoder.decode(
                [ProjectRepository].self, from: JSONSerialization.data(withJSONObject: rows))
            return words
        }
        let (web, server) = (Part(name: "web"), Part(name: "server"))
        #expect(
            try says(deletion([web]), all(["web", "server"], words)) == [
                "The folder and the branch of web go.",
                "server’s folder is gone already: nothing of it is deleted.",
            ])
        #expect(
            try says(deletion([web]), all(["web", "server"], local)) == [
                "web deposunun klasörü ve dalı silinir.",
                "server deposunun klasörü zaten yok: ondan hiçbir şey silinmez.",
            ])
        let one = try deletion([Part(name: "web", commits: 2, uncommitted: 1)])
        #expect(
            try says(one, all(["web", "server", "docs"], words)) == [
                "The folder of web goes. Its branch ms/fix stays: 2 commits are nowhere else.",
                "The folders of server and docs are gone already: nothing of them is deleted.",
                "1 uncommitted file of web is kept in Git’s stash.",
            ])
        #expect(
            try says(one, all(["web", "server", "docs"], local)) == [
                "web deposunun klasörü silinir. ms/fix dalı kalır: 2 commit başka hiçbir yerde yok.",
                "server ve docs depolarının klasörleri zaten yok: onlardan hiçbir şey silinmez.",
                "web deposundaki 1 commit edilmemiş dosya Git’in stash’inde saklanır.",
            ])
        #expect(
            try says(deletion([Part(name: "web", branch: "")]), all(["web", "a", "b", "c", "d"], words)) == [
                "The folder of web goes.",
                "The folders of 4 repositories are gone already: nothing of them is deleted.",
            ])
        let two = try deletion([web, server])
        #expect(
            try says(two, all(["web", "server", "docs"], words)) == [
                "The folders and branches of web and server go.",
                "docs’ folder is gone already: nothing of it is deleted.",
            ])
        // All of them are there, or the folder stays: not a word more.
        #expect(try all(["web", "server"], words).gone(two) == nil)
        #expect(try all(["web", "server"], words).gone(told("shared", web, [web])) == nil)
        // An earlier computer names none of them.
        #expect(try all(["web", "server"], words).gone(told("deleted", web)) == nil)
    }

    /// One repository alone in a folder of its own is no more than that; what
    /// lies beside it there is named all the same.
    @Test func oneRepositoryWithFilesBesideItSaysWhatIsLostOfBoth() throws {
        let one = try deletion([Part(name: "api", lost: [".env"])], loose: ["notes.md", "plan.md"])
        #expect(
            says(one, words) == [
                "Lost for good, as Git ignores them: .env.",
                "Lost for good, made or changed beside the repository: notes.md, plan.md.",
                "Its folder and its branch go.",
            ])
        #expect(
            try says(one, local)[1]
                == "Deponun yanında eklenen ya da değişen şunlar kalıcı olarak kaybolur: notes.md, plan.md.")
        // More lies beside them than has a name in the answer.
        let many = try deletion(
            [Part(name: "api"), Part(name: "web")], loose: ["a", "b", "c", "d", "e"], more: 3)
        #expect(
            says(many, words)[0] == "Lost for good, made or changed beside the repositories: a, b, c, d and 4 more.")
    }

    @Test func withOneRepositoryItSaysWhatItSaid() throws {
        func plan(_ folder: String, _ sums: Part = Part(name: "", branch: "")) throws -> DeletionPreview {
            try told(folder, sums)
        }
        let idle = Part(
            name: "", commits: 2, uncommitted: 3, lost: [".env", "a", "b", "c", "d"], more: 7, branch: "ms/idle")
        #expect(
            try says(plan("deleted", idle), words) == [
                "Lost for good, as Git ignores them: .env, a, b, c and 8 more.",
                "Its folder goes. The branch ms/idle stays: 2 commits are nowhere else.",
                "3 uncommitted files are kept in Git’s stash.",
            ])
        #expect(
            try local.goes(plan("deleted", Part(name: "", commits: 1, branch: "ms/idle")))
                == "Klasörü silinir. ms/idle dalı kalır: 1 commit başka hiçbir yerde yok.")
        #expect(
            try says(plan("deleted", Part(name: "", branch: "ms/idle")), words) == ["Its folder and its branch go."])
        #expect(try says(plan("deleted"), words) == ["Its folder goes."])
        #expect(
            try ["missing", "shared", "kept"].map { words.goes(try plan($0)) } == [
                "Its folder is gone already.", "The folder stays: another workspace uses it.",
                "The folder and everything in it stay where they are.",
            ])
        #expect(
            try words.stash(plan("deleted", Part(name: "", uncommitted: 1, branch: "")))
                == "1 uncommitted file is kept in Git’s stash.")
    }

    @Test func whatIsKeptIsSaidWithTheRepositoryItIsIn() throws {
        func kept(_ stash: String, _ branch: String, _ each: [(String, String, String)] = []) throws -> [String] {
            var answer: [String: Any] = ["version": 1, "deleted": true, "stash": stash, "branch": branch]
            if !each.isEmpty {
                answer["repositories"] = each.enumerated().map { at, one in
                    ["id": String(format: "%032x", at + 1), "name": one.0, "stash": one.1, "branch": one.2]
                }
            }
            return try decoded(answer, as: DeletedWorkspace.self).kept
        }
        let done: DeletedWorkspace = try decoded(Told.repositories("works", "deleted"))
        #expect(done.kept == ["web: ms/fix-login", "server: Moonship workspace \"Fix login\""])
        #expect(try kept("s", "b", [("web", "s", "b"), ("api", "", "")]) == ["web: s, b"])
        #expect(try kept("", "", [("web", "", ""), ("api", "", "")]).isEmpty)
        // Of one it is as it was.
        #expect(try kept("s", "b") == ["s", "b"])
        #expect(try kept("", "b", [("api", "", "b")]) == ["b"])
        #expect(try kept("", "").isEmpty)
    }
}
