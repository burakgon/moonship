import Foundation
import Testing

@testable import MoonshipBridge

/// What the page says of a conversation in no project that goes on in one, and where its
/// button leads.
@Suite struct TurnScenes {
    private typealias Scene = StartScene

    private func scene(_ goal: Scene.Goal, _ change: (inout Scene.Turn) -> Void = { _ in }) -> Scene {
        var turn = Scene.Turn()
        change(&turn)
        var scene = Scene(goal)
        scene.turn = turn
        return scene
    }

    private func new(_ name: String, _ change: (inout Scene.New) -> Void = { _ in }) -> Scene.Goal {
        var new = Scene.New(name)
        change(&new)
        return .new(new)
    }

    /// The button turns it into a project, or takes it to one.
    private func ready(_ scene: Scene, _ verb: Scene.Verb) -> Bool { scene.step == nil && scene.verb == verb }

    @Test func theFolderItMadeBecomesAProjectAsItIs() {
        let made = scene(new("")) { $0.own = .made }
        #expect(made.says.sentence == .madeHere && ready(made, .turn))
        let works = scene(new("")) { $0.own = .works }
        #expect(works.says.sentence == .worksThere && ready(works, .turn))
        // A name that was half written for a new one is not asked about then.
        #expect(ready(scene(new("ada/gum")) { $0.own = .made }, .turn))
    }

    @Test func aNewFolderIsNamedFirst() {
        let empty = scene(new(""))
        #expect(empty.says.sentence == .new(git: true, makes: nil, inside: nil) && empty.step == .name)
        #expect(ready(scene(new("fotograflar")), .turn))
        let signs = scene(new("***"))
        #expect(signs.says.sentence == .unnamed && signs.step == .name)
    }

    @Test func aTakenNameIsChangedOrGoneTo() {
        let taken = scene(new("moonship") { $0.taken = true })
        #expect(taken.says.sentence == .taken && taken.says.acts == [.switchTo] && taken.step == .changeName)
        #expect(ready(scene(.project("moonship", .there(nil))), .move))
        #expect(scene(.project("moonship", .there(.made))).says.sentence == .goesOn)
    }

    /// It stays on its computer: nothing is cloned for it.
    @Test func anAddressIsNoNameAndLeadsToNoRepository() {
        for address in ["https://github.com/ada/gum", "git@github.com:ada/gum.git", "https://example.com"] {
            let scene = scene(new(address))
            #expect(scene.says.sentence == .address && scene.step == .name && scene.says.acts.isEmpty)
        }
    }

    @Test func whatStaysWhereItWasIsNamedBefore() {
        let loose = scene(new("")) { ($0.loose, $0.from) = (["rename_photos.py"], "~") }
        #expect(loose.says.sentence == .newBeside(["rename_photos.py"], in: "~", git: true) && loose.step == .name)
        let named = scene(new("foto")) { ($0.loose, $0.from) = (["a.py", "b.py"], "~") }
        #expect(named.says.sentence == .newBeside(["a.py", "b.py"], in: "~", git: true) && ready(named, .turn))
        // Not for the folder it made: what is in that goes on in it.
        let own = scene(new("")) { ($0.loose, $0.from, $0.own) = (["a.py"], "~", .made) }
        #expect(own.says.sentence == .madeHere)
    }

    @Test func noneOfSeveralIsChosenWhereNothingTellsWhereItWorks() {
        let neither = scene(new("")) { $0.neither = true }
        #expect(neither.says.sentence == nil && neither.step == .chooseFolder)
    }

    @Test func noProjectIsChosenForIt() {
        let nothing = scene(.nothing(found: true))
        #expect(nothing.says.sentence == nil && nothing.step == .chooseProject)
        let folder = scene(.folder)
        #expect(folder.says.sentence == .becomes && ready(folder, .turn) && !folder.places)
        #expect(scene(.project("orbit", .there(nil))).places)
        let gone = scene(.project("orbit", .gone))
        #expect(gone.says.sentence == .gone && gone.says.bad && gone.step == .find)
        let coming = Scene.Standing.coming(percent: 4, waits: nil, stopping: false, starts: false)
        #expect(scene(.project("gum", coming)).step == .chooseProject)
    }

    @Test func whatStopsWithItIsSaidWhereItsAgentBeginsAgain() {
        func turn(_ goal: Scene.Goal, moves: Bool, own: Scene.Turn.Own? = nil) -> Scene {
            scene(goal) { ($0.moves, $0.ends, $0.own) = (moves, ["npm run dev"], own) }
        }
        #expect(turn(new("foto"), moves: true).says.ends == ["npm run dev"])
        #expect(turn(.project("orbit", .there(nil)), moves: true).says.ends == ["npm run dev"])
        // Where it stays nothing stops, and before a folder is named nothing is said to.
        #expect(turn(new(""), moves: false, own: .works).says.ends.isEmpty)
        #expect(turn(new(""), moves: true).says.ends.isEmpty)
    }

    @Test func wordsThatStandUnsentInItsTerminalComeFirst() {
        let unsent = scene(new("foto")) { ($0.moves, $0.unsent) = (true, true) }
        #expect(unsent.says.sentence == .unsent && unsent.step == .showTerminal)
        // Its agent is not touched there.
        #expect(ready(scene(new("")) { ($0.unsent, $0.own) = (true, .works) }, .turn))
    }

    @Test func whyNotIsSaidAsItsComputerSaysIt() {
        let waits = scene(new("foto")) { $0.waits = "Its Helper is at work" }
        #expect(waits.says.sentence == .told("Its Helper is at work") && !waits.says.bad && waits.step == .tryAgain)
        let failed = scene(new("foto")) { $0.failed = "Nothing was changed." }
        #expect(failed.says.sentence == .told("Nothing was changed.") && failed.says.bad && ready(failed, .turn))
        var away = scene(new("foto"))
        away.line = .off
        #expect(away.says.sentence == .off && away.step == .connect)
        away.line = .connecting
        #expect(away.step == .connecting)
    }

    @Test func aFolderThatIsThereNoMoreIsSaidToBeGone() {
        let missing = scene(new("")) { $0.missing = "foto-adlari" }
        #expect(missing.says.sentence == .missing("foto-adlari") && missing.says.bad && missing.step == .name)
    }

    /// An agent that is not on this computer is none of its business.
    @Test func whoStartsNewWorkIsNotAskedFor() {
        var turn = scene(new("foto"))
        turn.lacks = true
        #expect(ready(turn, .turn))
    }
}
