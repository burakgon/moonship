import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

struct ProjectTests {
    @Test @MainActor func projectMentionsRequireAnExplicitTokenAndKeepTheConfirmedComputerAndFileBytes() throws {
        let draft = AgentDraft()
        for text in ["mail@example.com", "check @me now", "use @@word", "normal text"] {
            draft.text = text
            #expect(draft.fileQuery == nil)
        }
        let fleet = Fleet(windows: ProfileWindows())
        func reference(_ name: String, _ path: String) throws -> AttachmentReference {
            let host = fleet.add(Profile(name: name, endpoint: .init(host: "private.invalid", user: name)))
            let terminal = Terminal(id: 1, host: host)
            return try AttachmentReference(name: path, path: "/project/" + path, source: ProjectSource(host, terminal))
        }
        let first = try reference("first", "Café.swift")
        let current = try reference("current", "Café.swift")
        let other = try reference("other", "Cafe\u{301}.swift")
        #expect(first.id != other.id && first.source != current.source)
        draft.text = "Review @caf"
        #expect(draft.fileQuery == "caf")
        draft.mention(first, replacing: "c")
        #expect(draft.files.isEmpty && draft.text == "Review @caf")
        draft.mention(first, replacing: "caf")
        #expect(draft.files == [first] && draft.body == "Review \n" + first.quoted)
        draft.text += "@caf"
        draft.mention(current, replacing: "caf")
        #expect(draft.files == [current])
    }

    @Test func taskBoardAndStatusFilterShareTheSameSearchResults() throws {
        func task(_ number: Int, _ kind: String, _ state: String, _ title: String, author: String = "Ada") throws
            -> GitHubTask
        {
            let segment = kind == "pr" ? "pull" : "issues"
            let json = """
                {"number":\(number),"kind":"\(kind)","state":"\(state)","title":"\(title)",
                 "author":"\(author)","url":"https://github.com/a/b/\(segment)/\(number)"}
                """
            return try JSONDecoder().decode(GitHubTask.self, from: Data(json.utf8))
        }

        let tasks = try [
            task(1, "issue", "open", "Fix orbit"), task(2, "pr", "open", "Fix title"),
            task(3, "pr", "draft", "Draft orbit", author: "Ben"), task(4, "issue", "closed", "Close orbit"),
            task(5, "pr", "closed", "Old fix"), task(6, "pr", "merged", "Merge orbit"),
        ]
        let groups = GitHubTask.State.columns
        let all = GitHubResults(tasks, query: "")
        #expect(groups == [.open, .draft, .closed, .merged])
        #expect(groups.map { all.items(in: $0).map(\.number) } == [[1, 2], [3], [4, 5], [6]])
        #expect(all.items(in: nil) == tasks)
        let filtered = GitHubResults(tasks, query: "orbit ada")
        #expect(filtered.items(in: nil).map(\.number) == [1, 4, 6])
        #expect(groups.map { filtered.items(in: $0).map(\.number) } == [[1], [], [4], [6]])
    }

    @Test func draftReviewRequiresTheLatestSuccessfulHistoryEvenBetweenTwoAnswers() throws {
        let decoder = JSONDecoder()
        let connection = try #require(CodingUserInfoKey(rawValue: "projectConnection"))
        decoder.userInfo[connection] = UUID()
        func bot(_ revision: String) throws -> ProjectBot {
            try decoder.decode(
                ProjectBot.self,
                from: Data(
                    """
                    {"id":"observer","workspace":"app","name":"Observer","agent":"local","minutes":0,
                     "instructions":"Describe the folder.","terminal":4,"next":0,"status":"answered","revision":"\(revision)"}
                    """.utf8))
        }

        let retry = UUID()
        let original = BotHistoryRead(bot: try bot("first"), retry: retry, changes: 1)
        let updated = BotHistoryRead(bot: try bot("second"), retry: retry, changes: 2)
        let retrying = BotHistoryRead(bot: updated.bot, retry: UUID(), changes: 2)
        let message = try decoder.decode(
            BotMessage.self, from: Data(#"{"role":"assistant","text":"Newest answer."}"#.utf8))
        var history = BotTranscript()
        #expect(!history.canReview(original))
        history.begin(original)
        history.received(.success([]), for: original)
        #expect(history.canReview(original))
        #expect(history.canSchedule(.daily, for: original))
        #expect(!history.canReview(updated))
        #expect(!history.canSchedule(.daily, for: updated))
        history.begin(updated)
        #expect(!history.canSchedule(.hourly, for: updated))
        #expect(history.canSchedule(.manual, for: updated))
        history.received(.success([message]), for: original)
        #expect(!history.canReview(updated))
        history.received(.failure(BridgeFailure.disconnected), for: updated)
        #expect(!history.canSchedule(.weekly, for: updated))
        #expect(history.canSchedule(.manual, for: updated))
        #expect(!history.canReview(updated))
        #expect(!history.canReview(original))
        history.begin(retrying)
        history.received(.success([message]), for: retrying)
        #expect(history.canReview(retrying))
        #expect(history.canSchedule(.weekly, for: retrying))
        #expect(!history.canSchedule(.hourly, for: updated))
        #expect(history.messages.last?.text == "Newest answer.")
        #expect(!history.canReview(updated))
        #expect(history.canReview(BotHistoryRead(bot: updated.bot, retry: retrying.retry, changes: 3)))
    }

    @Test func matchesDesktopRankingAndScopesRecentFilesToTheCheckout() async throws {
        let names = [
            "README", "a/test.rs", "b/test.rs", "src/test.rs/demo", "src/tést/ok", "src/İçerik.swift", "test.rs",
        ]
        var recent = RecentProjectFiles()
        let key = Data(repeating: 5, count: 32)
        recent.remember(names[2], in: key)
        recent.remember(names[1], in: Data(repeating: 8, count: 32))
        let search = try await ProjectSearch.build(names, recent: recent.paths(in: key))
        #expect(try await search.matches(ProjectQuery("")) == [2, 0, 1, 3, 4, 5, 6])
        #expect(try await search.matches(ProjectQuery("test.rs:87")) == [6, 2, 1, 3])
        #expect(try await search.matches(ProjectQuery("icerik")) == [5])
        #expect(try await search.matches(ProjectQuery("./src/io")).isEmpty)
        #expect(try await search.matches(ProjectQuery("rdm")) == [0, 3])
        #expect(try await search.matches(ProjectQuery("b/tsrs")) == [2])
        #expect(ProjectQuery(" name:part:53 ").term == "name:part")
        #expect(ProjectQuery(" name:part:53 ").line == 53)
        #expect(ProjectQuery("abc:0").term == "abc:0")
        #expect(ProjectQuery("a:-1").line == nil)
        #expect(ProjectQuery("a:18446744073709551615").line == nil)
    }

    @Test func recentFilesPreserveDifferentNamesWithTheSameAppearance() async throws {
        var recent = RecentProjectFiles()
        let key = Data(repeating: 7, count: 32)
        let paths = ["e\u{301}.md", "é.md"]
        recent.remember(paths[0], in: key)
        recent.remember(paths[1], in: key)
        recent.remember(paths[1], in: key)
        let list = recent.paths(in: key)
        #expect(list.count == 2 && list[0] == Data(paths[1].utf8))
        let index = try await ProjectSearch.build(paths, recent: list)
        #expect(try await index.matches(ProjectQuery("e.md")) == [1, 0])
        #expect(try await index.matches(ProjectQuery("")) == [1, 0])
    }

    @Test func sourceReferencesUseUTF16AndQuoteOnlyTheSelection() throws {
        let text = "one\n👩🏽‍💻\tİstanbul is calling\nthree\n"
        let path = "src/İlk.swift"
        let selection = (text as NSString).range(of: "👩🏽‍💻\tİstanbul is calling\nthree\n")
        let quote = try SourceSelection(text, range: selection)
        let source = try quote.quote(path, unsaved: false)
        #expect(source == String(localized: "Source") + " · src/İlk.swift:2-3\n> 👩🏽‍💻\tİstanbul is calling\n> three\n\n")
        let phrase = try SourceSelection(text, range: (text as NSString).range(of: "İstanbul"))
        let excerpt = try phrase.quote(path, unsaved: true)
        #expect(excerpt == String(localized: "Unsaved draft") + " · src/İlk.swift:2\n> İstanbul\n\n")
        let cursor = NSRange(location: SourceSelection.offset(3, in: text), length: 0)
        #expect(try SourceSelection(text, range: cursor).content == "three")
        #expect(SourceSelection.offset(.max, in: text) == text.utf16.count)
        #expect(throws: ProjectFileIssue.changed) { try SourceSelection(text, range: NSRange(location: 5, length: 0)) }
        #expect(throws: BridgeFailure.self) {
            try SourceSelection(text, range: NSRange(location: text.utf16.count, length: 0)).quote(path, unsaved: false)
        }
        let prose = String(repeating: "a\n", count: 6000)
        #expect(throws: BridgeFailure.self) {
            try SourceSelection(prose, range: NSRange(location: 0, length: prose.utf16.count)).quote(
                path, unsaved: false)
        }
    }

    @Test func cancelADeepSearchBeforeItReplacesNewResults() async throws {
        let names = (0..<10_000).map { "app/views/Window\($0).swift" }
        let index = try await ProjectSearch.build(names, recent: [])
        let stale = Task { try await index.matches(ProjectQuery("wnsw")) }
        stale.cancel()
        await #expect(throws: CancellationError.self) { try await stale.value }
        #expect(try await index.matches(ProjectQuery("Window5210")) == [5210])
    }
}
