import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// The tests' own bundle has no table: its words are English.
private final class ResumingMarker {}

struct ResumingTests {
    private func talk(
        _ title: String, _ agent: String = "claude", in folder: String, used: UInt64 = 1_797_000_000_000,
        chat: Bool = true, running: Bool = false, terminal: TerminalID? = nil
    ) -> Conversation {
        Conversation(
            agent: agent, id: title, title: title, folder: folder, used: used, chat: chat, running: running,
            terminal: terminal)
    }

    /// Orbit in front, with a workspace of its own elsewhere; Atlas beside it.
    private let places = ConversationPlaces(
        projects: [
            .init(root: "/w/orbit", folders: ["/w/orbit", "/w/trees/orbit-fix"], name: "orbit"),
            .init(root: "/w/atlas", folders: ["/w/atlas"], name: "atlas"),
        ], front: "/w/orbit")

    private var all: [Conversation] {
        [
            talk("Flaky bridge test", in: "/w/orbit"),
            talk("Profile the startup", in: "/w/atlas", running: true),
            talk("Skip idle frames", in: "/w/trees/orbit-fix/src", terminal: 4),
            talk("Rename the socket", "codex", in: "/w/orbit-old"),
            talk("Seçiciyi yeniden çiz 🎨", in: "/w/orbit"),
            talk("Outline the talk", "antigravity", in: "/Users/me/notes", chat: false),
        ]
    }

    @Test func thoseOfTheProjectInFrontComeFirstAndTheRestUnderTheirOwnHeading() {
        let rows = ResumeRows(all, places: places, query: "")
        // Its root, a workspace's folder and what is below them; not a
        // folder that only begins with the same letters.
        #expect(rows.here.map(\.title) == ["Flaky bridge test", "Skip idle frames", "Seçiciyi yeniden çiz 🎨"])
        #expect(rows.others.map(\.title) == ["Profile the startup", "Rename the socket", "Outline the talk"])
        // Another project's name, or the last part of a folder of none.
        #expect(rows.others.map { places.name(of: $0.folder) } == ["atlas", "orbit-old", "notes"])
        #expect(places.name(of: "/w/trees/orbit-fix/src") == "orbit")
        #expect(places.frontName == "orbit")
        // Without a project in front: one list, with nothing over it.
        let none = ConversationPlaces(projects: places.projects, front: nil)
        let rest = ResumeRows(all, places: none, query: "")
        #expect(rest.here.isEmpty && rest.others.count == 6 && none.frontName == nil)
    }

    @Test func newWorkOffersTheProjectsLastConversationsThatRest() {
        // Not one that is open in a tab already, nor one that runs elsewhere.
        #expect(
            ResumeRows.resting(all, in: "/w/orbit", places: places).map(\.title) == [
                "Flaky bridge test", "Seçiciyi yeniden çiz 🎨",
            ])
        // Of the project chosen, whichever is on screen.
        let more = all + [talk("Read the map", in: "/w/atlas/docs")]
        #expect(ResumeRows.resting(more, in: "/w/atlas", places: places).map(\.title) == ["Read the map"])
        #expect(ResumeRows.resting(all, in: "/w/orbit", places: places, most: 1).count == 1)
        #expect(ResumeRows.resting(all, in: "/w/none", places: places).isEmpty)
    }

    @Test func everyWordTypedIsFoundInTheTitleAgentProjectOrFolderAsTurkishAndEnglishWrite() {
        func found(_ query: String) -> [String] {
            let rows = ResumeRows(all, places: places, query: query)
            return (rows.here + rows.others).map(\.title)
        }
        #expect(found("socket") == ["Rename the socket"])
        #expect(found("codex") == ["Rename the socket"])
        #expect(found("CLAUDE atlas") == ["Profile the startup"])
        #expect(found("seciciyi CIZ") == ["Seçiciyi yeniden çiz 🎨"])
        #expect(found("SEÇİCİYİ") == ["Seçiciyi yeniden çiz 🎨"])
        #expect(found("notes talk") == ["Outline the talk"])
        #expect(found("orbit-fix") == ["Skip idle frames"])
        #expect(found("socket atlas").isEmpty)
        #expect(found("nothing like it").isEmpty)
        // The list's search keeps the computer's order, newest first of all.
        #expect(ResumeRows.found(all, places: places, query: "claude").map(\.title) == [
            "Flaky bridge test", "Profile the startup", "Skip idle frames", "Seçiciyi yeniden çiz 🎨",
        ])
    }

    @Test func aPressResumesAsAChatWhereItCanGoesToTheTabThatHasItAndStartsNothingThatRunsElsewhere() {
        let chat = talk("a", in: "/w/orbit")
        let codex = talk("b", "codex", in: "/w/orbit", chat: false)
        let open = talk("c", in: "/w/orbit", running: true, terminal: 7)
        let elsewhere = talk("d", in: "/w/orbit", running: true)
        #expect(ResumePress(chat) == .resume(chat: true))
        #expect(ResumePress(codex) == .resume(chat: false))
        #expect(ResumePress(open) == .show(7))
        #expect(ResumePress(elsewhere) == .refuse(ResumePress.running))
        // A long press offers the Terminal where a press goes on as a chat,
        // and never what a press does anyway.
        #expect(ResumePress.offersTerminal(chat) && !ResumePress.offersTerminal(codex))
        #expect(!ResumePress.offersTerminal(open) && !ResumePress.offersTerminal(elsewhere))
        #expect(ResumePress(chat, chat: false) == .resume(chat: false))
        #expect(ResumePress(codex, chat: true) == .resume(chat: false))
        // An open one whose tab the phone does not have is asked for again:
        // the computer answers with the Terminal that has it, never a second.
        #expect(ResumePress(open, shown: { $0 == 7 }) == .show(7))
        #expect(ResumePress(open, shown: { _ in false }) == .resume(chat: true))
        #expect(ResumePress(open, chat: false, shown: { _ in false }) == .resume(chat: false))
    }

    @Test func theSheetReadsWhenItOpensAndAgainWhereNothingIsThereOnceTheComputerCanBeAsked() {
        func reads(opening: Bool = false, askable: Bool = true, rows: Bool = false, reading: Bool = false) -> Bool {
            ComputerConversations.reads(opening: opening, askable: askable, rows: rows, reading: reading)
        }
        // Anew each time it opens, also over what was read before.
        #expect(reads(opening: true, rows: true))
        // Offline, nothing; back again with nothing there, it reads.
        #expect(!reads(opening: true, askable: false))
        #expect(reads())
        // Not again over what is there, nor over a read on its way.
        #expect(!reads(rows: true) && !reads(reading: true))
    }

    @Test func aRefusalIsTheComputersSentenceInThePhonesLanguage() {
        let words = ChatWords([
            "This conversation is running outside Moonship. Resume it once it has ended there.":
                "Bu konuşma Moonship dışında çalışıyor. Orada bittiğinde sürdürün.",
            "Its folder is gone: %@": "Klasörü artık yok: %@",
        ])
        #expect(
            ResumeCopy.message(BridgeFailure.remote("Its folder is gone: /w/old"), words: words)
                == "Klasörü artık yok: /w/old")
        #expect(
            ResumeCopy.message(ResumePress.running, words: words)
                == "Bu konuşma Moonship dışında çalışıyor. Orada bittiğinde sürdürün.")
        // What the table does not have is said as it came.
        #expect(ResumeCopy.message(BridgeFailure.remote("Something new."), words: words) == "Something new.")
        // Both tables have the computer's sentence.
        #expect(ChatWords.local(ResumePress.running) != ResumePress.running)
    }

    @Test func howLongAgoIsSaidInTheShortWordsOfEachLanguage() throws {
        let now = Date(timeIntervalSince1970: 1_797_000_000)
        let english = Bundle(for: ResumingMarker.self)
        let turkish = try #require(Bundle.main.path(forResource: "tr", ofType: "lproj").flatMap(Bundle.init(path:)))
        func ago(_ seconds: UInt64, _ bundle: Bundle) -> String {
            ConversationAge.words(used: (1_797_000_000 - seconds) * 1000, now: now, bundle: bundle)
        }
        #expect([20, 12 * 60, 3 * 3600, 2 * 86400, 5 * 604_800, 60 * 604_800].map { ago($0, english) } == [
            "1m", "12m", "3h", "2d", "5w", "60w",
        ])
        #expect([12 * 60, 3 * 3600, 2 * 86400, 5 * 604_800].map { ago($0, turkish) } == ["12 dk", "3 sa", "2 gün", "5 hf"])
        // A clock a little ahead of the phone's is not in the future.
        #expect(ConversationAge.words(used: 1_797_000_090_000, now: now, bundle: english) == "1m")
    }

    @Test @MainActor func aComputerThatSaysNothingOfConversationsShowsNothingOfThem() {
        let fleet = Fleet(windows: ProfileWindows())
        let host = fleet.add(Profile(name: "Studio", endpoint: .init(host: "private.invalid", user: "me")))
        #expect(!host.resumes)
        host.conversations.freshen(on: host)
        #expect(host.conversations.rows == nil && !host.conversations.reading)
    }
}
