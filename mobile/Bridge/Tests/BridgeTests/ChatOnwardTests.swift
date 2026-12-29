import Foundation
import Testing

@testable import MoonshipBridge

private func line(_ json: String) -> [String: ChatValue] {
    ChatValue(try! JSONSerialization.jsonObject(with: Data(json.utf8))).object ?? [:]
}

/// What a chat tells since 0.54, as `docs/chat.md` has it.
@MainActor @Suite struct ChatOnwardTests {
    private func chat(_ lines: String...) -> ChatSession {
        let chat = ChatSession(terminal: 4, app: "test", by: "Test")
        chat.apply(line(#"{"hello":1,"epoch":"e1"}"#))
        for one in lines { chat.apply(line(one)) }
        return chat
    }

    @Test func aChatTellsWhoWasThereBeforeAndWhatIsScheduled() throws {
        let state = try #require(
            chat(
                #"{"n":1,"state":{"phase":"done","follows":true,"had":[{"agent":"codex","name":"Codex"},{"agent":"claude-2"},{"name":"None"}],"tasks":[{"id":"7","name":"Morning look","when":"Every weekday at 09:00","next":1798441200000,"last":{"at":1798354800000,"end":"failed","why":"Plan limit"}},{"id":"8","when":"Once","paused":true,"next":0},{"name":"No id"}]}}"#
            ).state)
        #expect(state.follows && state.had.map(\.agent) == ["codex", "claude-2"] && state.had.map(\.name) == ["Codex", "claude-2"])
        let tasks = state.tasks
        #expect(tasks.map(\.id) == ["7", "8"] && tasks.map(\.isPaused) == [false, true] && tasks.map(\.runs) == [false, false])
        #expect(tasks[0].next == 1_798_441_200_000 && tasks[1].next == nil)
        #expect(tasks[0].last == ChatTask.Last(at: 1_798_354_800_000, end: "failed", why: "Plan limit") && tasks[1].last == nil)
        // One that says nothing of it, as an older Moonship.
        let old = try #require(chat(#"{"n":1,"state":{"phase":"idle"}}"#).state)
        #expect(!old.follows && old.had.isEmpty && old.tasks.isEmpty)
    }

    @Test func aTurnNamesTheProgramThatStoppedItAndNoPerson() {
        let chat = chat(
            #"{"n":1,"set":[{"id":"a","kind":"turn","at":1,"end":"stopped","stopper":{"as":"agent","terminal":7}},{"id":"b","kind":"turn","at":2,"stopper":{"as":"agent","name":"Codex"}},{"id":"c","kind":"turn","at":3,"stopper":{"as":"person"}},{"id":"d","kind":"turn","at":4}]}"#
        )
        #expect(chat.item("a")?.stopper?.terminal == 7 && chat.item("a")?.stopper?.name == nil)
        #expect(chat.item("b")?.stopper?.name == "Codex" && chat.item("c")?.stopper == nil && chat.item("d")?.stopper == nil)
    }

    @Test func whatPlaysIsReadAndWhatIsNotWholeIsLeftOut() throws {
        let chat = chat(
            #"{"n":1,"set":[{"id":"x","kind":"text","at":1,"text":"See the film.","media":[{"n":0,"file":"/orbit/out/run.mp4","name":"run.mp4","type":"video/mp4","play":"film","bytes":900000,"ms":4200,"w":640,"h":360,"as":"out/run.mp4"},{"n":1,"file":"/orbit/a.wav","type":"audio/wav","play":"sound","bytes":2000,"ms":0},{"n":2,"file":"/orbit/b.wav","type":"audio/wav","play":"smell","bytes":1},{"n":3,"file":"/orbit/c.wav","type":"audio/wav","play":"sound","bytes":0}]},{"id":"t","kind":"turn","at":2,"ran":{"media":[{"n":4,"file":"/orbit/d.mp3","name":"d.mp3","type":"audio/mpeg","play":"sound","bytes":10}]}}]}"#
        )
        let media = try #require(chat.item("x")?.media)
        #expect(media.map(\.id) == ["x/0", "x/1"] && media.map(\.play) == [.film, .sound] && media.map(\.name) == ["run.mp4", "a.wav"])
        #expect(media[0].width == 640 && media[0].height == 360 && media[0].ms == 4200 && media[0].written == "out/run.mp4")
        #expect(media[1].width == nil && media[1].ms == nil)
        #expect(chat.item("t")?.ranMedia.map(\.id) == ["t/4"] && chat.item("t")?.media.isEmpty == true)
    }

    @Test func aRepositoryIsToldWithWhatIsKnownOfIt() {
        let told = line(
            #"{"all":[{"id":"r1","name":"orbit","folder":"/w/orbit","branch":"mend","files":3,"add":10,"del":2,"pull":{"number":12,"url":"https://example.com/orbit/pull/12","state":"open"}},{"folder":"/w/notes","pull":{"number":3}},{"name":"Nowhere"}]}"#
        )["all"]?.array?.compactMap(ChatRepository.init) ?? []
        #expect(told.map(\.id) == ["r1", "/w/notes"] && told.map(\.files) == [3, nil] && told[0].pull?.number == 12 && told[1].pull == nil)
        #expect(told[0].branch == "mend" && told[1].name == "/w/notes" && told[0].added == 10 && told[0].removed == 2)
    }
}
