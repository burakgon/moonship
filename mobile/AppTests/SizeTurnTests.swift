import OSLog
import SwiftUI
import Testing
import UIKit

@testable import Moonship
@testable import MoonshipBridge

private func size(_ columns: UInt16, _ rows: UInt16, ground: UInt32 = 0x111111) -> GridSize {
    GridSize(columns: columns, rows: rows, cellWidth: 24, cellHeight: 45, colors: [0xe5e5e5, ground, 0xbababa])
}
private let folded = size(49, 40)
private let open = size(100, 44)
private let desk = size(150, 45)
/// What the work passes through while the panel at the side comes, and where it ends.
private let besideThePanel = [size(90, 40), size(81, 40), size(79, 40), size(80, 40)]

/// Whether the app is in front.
@MainActor @Observable private final class Place { var phase = ScenePhase.active }

/// Whose size a Terminal has: the same cases on both phones.
@MainActor @Suite struct SizeTurnTests {
    /// A Terminal as the app goes about it: after everything that happens it
    /// tells the computer at once what is due at once.
    @MainActor private final class Told {
        var turn = SizeTurn()
        var view: GridSize?
        var line: Bool
        /// What went out: a claim with its size, or an offer.
        var said = [Word]()
        init(line: Bool = true) { self.line = line }

        func look() {
            guard line, let view, turn.due(view) == .now else { return }
            said.append(turn.owed ? .claim(view.columns) : .offer(view.columns))
            turn.told(view)
        }
        @discardableResult func come(rest: Bool = false) -> Self {
            turn.come(rest: rest)
            look()
            return self
        }
        @discardableResult func measured(_ size: GridSize) -> Self {
            view = size
            look()
            return self
        }
        @discardableResult func comes(_ size: GridSize) -> Bool { turn.came(size.columns, size.rows) }
        @discardableResult func left() -> Bool { turn.left() }
        @discardableResult func lost() -> Bool { turn.lost() }
        func joined() {
            line = true
            look()
        }
    }

    /// One that stands in this phone's size, claimed and answered.
    private func standing() -> Told {
        let told = Told().come().measured(folded)
        told.comes(folded)
        told.said = []
        return told
    }

    @Test func whoComesToItHasItInWhateverOrderItsViewAndTheLineCome() {
        let steps: [(String, (Told) -> Void)] = [
            ("come", { $0.come() }), ("measured", { $0.measured(folded) }), ("joined", { $0.joined() }),
        ]
        for order in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
            let told = Told(line: false)
            for step in order { steps[step].1(told) }
            let names = order.map { steps[$0].0 }.joined(separator: ", ")
            #expect(told.said.last == .claim(49), "\(names)")
            #expect(told.turn.due(folded) == .nothing, "\(names)")
        }
    }

    @Test func whatChangesByItselfOffers() {
        #expect(Told().measured(folded).said == [.offer(49)])
        // Another size of the same view waits until it has come to rest.
        let told = standing().measured(open)
        #expect(told.turn.due(open) == .soon && !told.turn.owed && told.said.isEmpty)
        told.turn.told(open)
        #expect(told.turn.due(open) == .nothing)
        // Another look alone is told as well.
        #expect(told.turn.due(size(100, 44, ground: 0xffffff)) == .soon)
    }

    @Test func oneThatWasLeftIsClaimedAnew() {
        let told = standing()
        #expect(told.left())
        #expect(!told.left(), "told once")
        #expect(!told.comes(desk))
        #expect(told.come().said == [.claim(49)] && told.turn.asked)
        #expect(told.comes(folded) && !told.turn.asked)
    }

    @Test func aScreenThatWasNotReadWhileTheAppStoodStillIsNoAnswer() {
        let told = standing()
        told.left()
        // The system stops the app, somebody opens a window at the computer, and
        // the person is back before the app has read of it.
        told.come()
        #expect(told.turn.asked)
        #expect(!told.comes(desk) && told.turn.asked)
        #expect(told.comes(folded) && !told.turn.asked)
    }

    @Test func aWindowOfAnotherSizeClaimsItOnceItsViewIsAtRest() {
        let told = standing().come(rest: true)
        #expect(told.said.isEmpty && told.turn.due(folded) == .soon)
        told.measured(open)
        #expect(told.said.isEmpty && told.turn.due(open) == .soon && told.turn.owed)
        told.turn.told(open)
        #expect(told.turn.claimed && told.turn.due(open) == .nothing)
        // A person who comes to it meanwhile does not wait.
        #expect(standing().come(rest: true).come().said == [.claim(49)])
    }

    @Test func anotherLineGetsWhatThisPhoneHadAndNothingOfAnotherViewer() {
        // It was this phone's.
        let had = standing()
        #expect(had.lost())
        had.look()
        #expect(had.said == [.claim(49)])
        // It was another's, and nobody touched it here.
        let taken = standing()
        taken.comes(desk)
        taken.lost()
        taken.look()
        #expect(taken.said == [.offer(49)])
        // The person had just come to it, and the line went before the answer.
        let asked = standing()
        asked.left()
        asked.comes(desk)
        asked.come()
        asked.said = []
        // Two hear of it: the one that the list had not named yet, and the list.
        asked.lost()
        asked.lost()
        asked.look()
        #expect(asked.said == [.claim(49)])
        // It was never told of anything.
        let fresh = Told()
        #expect(!fresh.lost() && !fresh.turn.owed)
    }

    @Test func aSizeOfAMomentAgoIsThisPhonesTooAndNoAnswerIsWaitedForForEver() {
        let told = standing().measured(open)
        told.turn.told(open)
        // The keyboard came while the first answer was on its way.
        #expect(told.comes(folded) && told.comes(open))
        told.comes(desk)
        told.come()
        #expect(told.turn.asked && told.turn.claimed)
        told.turn.gaveUp()
        #expect(!told.turn.asked)
    }

    // MARK: What is in sight meanwhile

    private final class Frame {
        let name: String
        init(_ name: String) { self.name = name }
    }
    @MainActor private final class Shown {
        var fitting = FittingScreen<Frame>()
        var live: Frame?
        var fits = false
        var name: String? { (fitting.holds ? fitting.kept : live)?.name }

        func came(_ name: String, fits: Bool, waits: Bool = false) {
            fitting.came(after: live, fitted: self.fits, fits: fits, waits: waits)
            (live, self.fits) = (Frame(name), fits)
        }
        func leave() { fitting.leave(fits: fits) }
    }

    @Test func whatFittedStaysInSightUntilTheNextThatFits() {
        let shown = Shown()
        shown.came("own 1", fits: true)
        #expect(shown.name == "own 1")
        // Nobody looks, and another viewer has it, in one size after another.
        shown.leave()
        #expect(shown.name == "own 1" && !shown.fitting.holds)
        shown.came("window 1", fits: false, waits: true)
        shown.came("window 2", fits: false, waits: true)
        #expect(shown.name == "own 1" && shown.fitting.holds)
        shown.came("own 2", fits: true)
        #expect(shown.name == "own 2" && !shown.fitting.holds && shown.fitting.kept == nil)
    }

    @Test func itStaysForAMomentOnlyAndIsThereAgainForWhoComesBack() {
        let shown = Shown()
        shown.came("own", fits: true)
        shown.came("window", fits: false, waits: true)
        shown.fitting.show()
        #expect(shown.name == "window")
        shown.leave()
        #expect(shown.name == "own")
    }

    @Test func whoLooksOnSeesThatAnotherTookIt() {
        let shown = Shown()
        shown.came("own", fits: true)
        shown.came("window", fits: false)
        #expect(shown.name == "window")
        // An answer is waited for, but what fitted before does not come back
        // over what goes on.
        shown.came("wider", fits: false, waits: true)
        #expect(shown.name == "wider")
    }

    @Test func whereNothingFittedYetNothingIsSeenForThatMoment() {
        let shown = Shown()
        shown.came("window", fits: false, waits: true)
        #expect(shown.name == nil && shown.fitting.holds)
        shown.fitting.show()
        #expect(shown.name == "window")
        // With nothing that fitted there is nothing to come back to.
        shown.leave()
        #expect(shown.name == "window")
    }
}

/// What the computer is told of a Terminal's size, a word each.
private enum Word: Equatable {
    case claim(UInt16), offer(UInt16)
    /// It has it back.
    case back
    /// Its screens are asked for.
    case view
    /// It is asked whether the line still goes.
    case ping
}

/// How a Terminal comes by this phone's size again, and gives it back.
@MainActor @Suite(.serialized) struct SizeReturnTests {
    /// A computer that keeps what it is told and answers nothing by itself.
    private final class Wire: BridgePipe {
        let stream = AsyncThrowingStream<SSHOutput, Error>.makeStream()
        var output: AsyncThrowingStream<SSHOutput, Error> { stream.stream }
        private let frames = OSAllocatedUnfairLock(initialState: [Data]())
        func write(_ data: Data) { frames.withLock { $0.append(data) } }
        func close() { stream.continuation.finish() }

        /// How often it was asked just that.
        func asked(_ request: Request) -> Int {
            guard let words = try? request.encode() else { return 0 }
            return frames.withLock { $0 }.count { $0.count > words.count && $0.suffix(words.count) == words }
        }

        var said: [Word] {
            let known: [(Word, Data?)] =
                ([folded, open, desk] + besideThePanel).flatMap { size in
                    [
                        (Word.claim(size.columns), try? Request.present(1, size, claim: true).encode()),
                        (Word.offer(size.columns), try? Request.present(1, size, claim: false).encode()),
                    ]
                } + [
                    (.back, try? Request.present(1, nil, claim: false).encode()),
                    (.view, try? Request.attach(1).encode()),
                ]
            return frames.withLock { $0 }.compactMap { frame in
                if frame.first == 5 { return .ping }
                return known.first { $0.1.map { frame.count > $0.count && frame.suffix($0.count) == $0 } == true }?.0
            }
        }
    }

    /// Terminal 1 of a computer, in front.
    @MainActor private final class Stand {
        let host = Computer(Profile(name: "Studio", endpoint: .init(host: "host.invalid", user: "test")))
        let terminal: Terminal
        private(set) var wire = Wire()
        private var running: Task<Void, Never>?

        init() async throws {
            terminal = Terminal(id: 1, host: host)
            host.terminals = [1: terminal, 2: Terminal(id: 2, host: host)]
            host.layout.rows = [.terminal(1), .terminal(2)]
            host.selected = 1
            host.showing = true
            try await joins()
        }

        /// A line, or the next one after it broke.
        func joins() async throws {
            running?.cancel()
            wire = Wire()
            let (wire, bridge) = (wire, Bridge(wire))
            host.bridge = bridge
            running = Task { try? await bridge.run(wire, device: nil, keeper: nil) { _ in } }
            wire.stream.continuation.yield(.bytes(Data("MOONBR01".utf8) + Data(0..<28)))
            _ = try await comes { bridge.ready }
            try #require(bridge.ready)
            host.state = .online
            host.reconcile()
        }

        func ends() {
            host.disconnect()
            running?.cancel()
        }

        /// What the computer was told since it was asked last.
        private var told = 0
        func news() -> [Word] {
            defer { told = wire.said.count }
            return Array(wire.said.dropFirst(told))
        }

        func screen(_ size: GridSize) { terminal.ingest(.attached(size.columns, size.rows, 0)) }

        /// Somebody read some rows back in it. The first one that is seen.
        func readsBack() throws -> UInt64 {
            terminal.ingest(.output(Data((0..<120).map { "row \($0)\r\n" }.joined().utf8)))
            try #require(terminal.beginPan())
            _ = terminal.pages.move(-18, on: terminal)
            terminal.finishPan()
            return try #require(terminal.historyTop)
        }

        /// It stands in this phone's size.
        func settles() {
            terminal.fit(folded)
            screen(folded)
            _ = news()
        }

        func until(_ condition: () -> Bool) async throws {
            _ = try await comes { condition() }
            #expect(condition())
        }
    }

    @Test func whoComesBackToTheAppHasItBeforeTheLineHasProvenThatItGoes() async throws {
        let stand = try await Stand()
        defer { stand.ends() }
        stand.settles()
        let own = try #require(stand.terminal.live)
        stand.host.active(false)
        #expect(stand.news() == [.back])
        // The window at the computer has its own size again, and nobody here
        // meets that in letters too small to read.
        stand.screen(desk)
        #expect(stand.terminal.shown === own && stand.terminal.live?.columns == 150)
        stand.host.active(true)
        #expect(stand.host.checking)
        #expect(stand.news() == [.ping, .claim(49)])
        #expect(stand.terminal.shown === own)
        stand.screen(folded)
        #expect(stand.terminal.shown === stand.terminal.live && stand.terminal.live?.columns == 49)
        // The line proves itself, and that claims nothing more.
        stand.host.reconcile()
        #expect(stand.news().isEmpty)
    }

    @Test func itsSizeGoesAheadOfTheQuestionForItsScreens() async throws {
        let stand = try await Stand()
        defer { stand.ends() }
        stand.settles()
        stand.host.showing = false
        stand.host.reconcile()
        stand.host.showing = true
        stand.host.reconcile()
        #expect(stand.news() == [.back, .claim(49), .view])
    }

    @Test func aLineThatComesBackClaimsWhatThisPhoneHadAndNothingOfAnother() async throws {
        for another in [false, true] {
            let stand = try await Stand()
            defer { stand.ends() }
            stand.settles()
            if another { stand.screen(desk) }
            stand.host.disconnect()
            try await stand.joins()
            // A new line asks first whether it goes, and nothing waits for the answer.
            #expect(stand.wire.said == [.ping, another ? .offer(49) : .claim(49), .view])
        }
    }

    @Test func whoTurnsToItAgainTakesItBackOnlyFromAnother() async throws {
        let stand = try await Stand()
        defer { stand.ends() }
        stand.settles()
        stand.host.attended()
        #expect(stand.news().isEmpty)
        // An older window at the computer can have it for a moment as it is chosen.
        try await Task.sleep(for: .milliseconds(420))
        stand.screen(desk)
        // Who looks on sees that another took it.
        #expect(stand.terminal.shown === stand.terminal.live)
        stand.host.attended()
        #expect(stand.news() == [.claim(49)])
    }

    @Test func whatFittedStaysForAMomentAtTheMost() async throws {
        let stand = try await Stand()
        defer { stand.ends() }
        stand.settles()
        stand.host.showing = false
        stand.host.reconcile()
        let own = try #require(stand.terminal.live)
        stand.host.showing = true
        stand.host.reconcile()
        let before = ContinuousClock.now
        stand.screen(desk)
        #expect(stand.terminal.shown === own)
        try await stand.until { !stand.terminal.holds }
        #expect(ContinuousClock.now - before >= .milliseconds(390))
        #expect(stand.terminal.shown === stand.terminal.live && stand.terminal.live?.columns == 150)
    }

    @Test func aChatInItsPlaceHasNoSize() async throws {
        let stand = try await Stand()
        defer { stand.ends() }
        stand.settles()
        let own = try #require(stand.terminal.live)
        stand.host.layout.talks[1] = "one"
        stand.host.showTalk(1, as: .chat)
        #expect(stand.news() == [.back])
        stand.screen(desk)
        stand.host.reconcile()
        #expect(stand.news().isEmpty)
        // Its history is read while a chat is searched: it is seen for that.
        stand.terminal.isFinding = true
        #expect(stand.news() == [.claim(49)])
        stand.terminal.endFind()
        #expect(stand.news() == [.back])
        stand.screen(desk)
        stand.host.showTalk(1, as: .terminal)
        #expect(stand.news() == [.claim(49)] && stand.terminal.shown === own)
    }

    @Test func rowsThatAreReadBackStayAsTheyAre() async throws {
        let stand = try await Stand()
        defer { stand.ends() }
        stand.settles()
        _ = try stand.readsBack()
        _ = stand.news()
        stand.host.active(false)
        #expect(!stand.news().contains(.back))
        stand.host.active(true)
        #expect(!stand.news().contains(.claim(49)))
        // At its end again it is claimed.
        stand.terminal.bottom()
        #expect(stand.news().contains(.claim(49)))
    }

    /// Whoever left it while they read some rows back found it in the window's size as they opened it again, in letters
    /// too small to read, until they had gone to its end.
    @Test func whatWasReadBackComesInThisPhonesSizeToo() async throws {
        let stand = try await Stand()
        defer { stand.ends() }
        stand.settles()
        let top = try stand.readsBack()
        stand.host.select(2)
        stand.host.select(1)
        #expect(stand.news() == [.back, .claim(49), .view])
        #expect(stand.terminal.historyTop == top)
        // The window's comes first, and its rows are asked for in the one that fits.
        stand.screen(desk)
        #expect(stand.wire.asked(.scroll(1, top)) == 0)
        stand.terminal.ingest(.attached(49, 40, 0))
        stand.terminal.ingest(.numbered(81))
        try await stand.until { stand.wire.asked(.scroll(1, top)) == 1 }
        #expect(stand.news().isEmpty)
    }

    /// And so did who was away for a moment while somebody worked at the computer.
    @Test func whatIsReadBackIsTakenBackFromAnother() async throws {
        let stand = try await Stand()
        defer { stand.ends() }
        stand.settles()
        _ = try stand.readsBack()
        stand.host.active(false)
        _ = stand.news()
        stand.screen(desk)
        stand.host.active(true)
        #expect(stand.news() == [.ping, .claim(49)])
    }

    /// Nor does a finger have to go to its end first.
    @Test func aFingerOnWhatIsReadBackTakesItFromAnother() async throws {
        let stand = try await Stand()
        defer { stand.ends() }
        stand.settles()
        _ = try stand.readsBack()
        _ = stand.news()
        stand.screen(desk)
        #expect(stand.terminal.showingHistory)
        stand.terminal.reclaimSize()
        #expect(stand.news() == [.claim(49)])
        // In its own size nothing is taken from under who reads.
        stand.screen(folded)
        stand.terminal.reclaimSize()
        #expect(stand.news().isEmpty)
    }

    /// Until its chat says in which form it goes on, a session is taken for a chat, which has no size here. One that
    /// went on in its agent's own program stood in the window's size as it was opened, until something else changed.
    @Test func aChatThatGoesOnInItsTerminalHasItsSizeWithThatWord() async throws {
        let stand = try await Stand()
        defer { stand.ends() }
        let chat = "chat-" + UUID().uuidString
        stand.host.layout.chats[1] = chat
        stand.host.reconcile()
        #expect(stand.terminal.covered && stand.terminal.showsChatView)
        stand.screen(desk)
        _ = stand.news()
        func says(_ form: String) throws {
            for told in [
                #"{"hello":1,"epoch":"e","chat":"\#(chat)"}"#, #"{"n":0,"state":{"phase":"quiet","form":"\#(form)"}}"#,
            ] {
                let line = try JSONDecoder().decode([String: ChatValue].self, from: Data(told.utf8))
                stand.terminal.chatFeed().session.apply(line)
            }
        }
        try says("terminal")
        #expect(!stand.terminal.covered && !stand.terminal.showsChatView)
        // Its view comes for the chat's, and measures itself.
        stand.terminal.fit(folded)
        #expect(stand.news() == [.claim(49)])
        stand.screen(folded)
        #expect(stand.terminal.shown === stand.terminal.live && stand.terminal.live?.columns == 49)
        // As a chat again it has none: who looks at it at the computer has it back.
        try says("chat")
        #expect(stand.terminal.covered && stand.news() == [.back])
    }

    @Test func aViewThatMeasuresItselfIsInSightWhateverWasTold() async throws {
        let stand = try await Stand()
        defer { stand.ends() }
        stand.settles()
        for chat in [true, false] {
            if chat { stand.terminal.cover(true) } else { stand.terminal.setPreviewOnly(true) }
            #expect(stand.news() == [.back])
            stand.terminal.fit(folded)
            #expect(!stand.terminal.covered && !stand.terminal.previewOnly && stand.news() == [.claim(49)])
            stand.screen(folded)
        }
        // Where a chat does stand in its place it has none.
        stand.host.layout.talks[1] = "one"
        stand.host.showTalk(1, as: .chat)
        _ = stand.news()
        stand.terminal.fit(open)
        #expect(stand.terminal.covered && stand.news().isEmpty)
    }

    /// The line over the keys says what is in the way of typing, and takes three rows. Who
    /// comes back to the app does not see it at once for what lasted while nobody was there:
    /// the Terminal would have been claimed in two sizes, one right after the other.
    @Test func whatWasInTheWayWhileTheAppWasAwayIsNotSaidAtOnce() async throws {
        struct Foot: View {
            let stand: Stand
            let place: Place
            let fleet: Fleet
            var body: some View {
                InputBar(
                    host: stand.host, terminal: stand.terminal, circle: false, keyboardKey: false, height: 600
                )
                .environment(\.scenePhase, place.phase).environment(fleet).environment(Preferences.shared)
            }
        }
        let (stand, place) = (try await Stand(), Place())
        defer { stand.ends() }
        stand.settles()
        let scene = try #require(UIApplication.shared.connectedScenes.lazy.compactMap { $0 as? UIWindowScene }.first)
        let window = UIWindow(windowScene: scene)
        let root = UIHostingController(rootView: Foot(stand: stand, place: place, fleet: Fleet()))
        window.rootViewController = root
        window.isHidden = false
        defer {
            window.isHidden = true
            window.rootViewController = nil
        }
        // The computer here answers nothing, which would count as a line that broke after two seconds.
        stand.host.bridge?.pauseHeartbeat()
        func tall() -> CGFloat { root.sizeThatFits(in: CGSize(width: 390, height: 600)).height }
        func tall(after time: Int) async throws -> CGFloat {
            try await Task.sleep(for: .milliseconds(time))
            return tall()
        }
        let keys = try await tall(after: 100)
        place.phase = .background
        stand.host.state = .stopped("")
        #expect(try await tall(after: 700) == keys)
        let back = ContinuousClock.now
        place.phase = .active
        let soon = try await tall(after: 150)
        // On a busy Mac the look itself can come too late to tell.
        #expect(soon == keys || .now - back > .milliseconds(400))
        try await stand.until { tall() > keys }
        // It stands where it stood for who goes and comes back.
        place.phase = .background
        #expect(try await tall(after: 150) > keys)
        place.phase = .active
        #expect(try await tall(after: 50) > keys)
        stand.host.state = .online
        try await stand.until { tall() == keys }
    }

    /// The panel at the side pushes the work together over half a second, slowly at its end and
    /// a little too far, and on a busy phone it begins late: the program drew itself anew for up
    /// to three sizes on the way.
    @Test func whileThePanelComesOnlyTheSizeAtTheEndIsTold() async throws {
        let stand = try await Stand()
        defer { stand.ends() }
        stand.settles()
        stand.host.slides()
        try await Task.sleep(for: .milliseconds(250))
        for size in besideThePanel {
            stand.terminal.fit(size)
            try await Task.sleep(for: .milliseconds(120))
        }
        #expect(stand.news().isEmpty)
        try await stand.until { stand.wire.said.last == .offer(80) }
        try await Task.sleep(for: .milliseconds(100))
        #expect(stand.news() == [.offer(80)])
        // After that another size is told as soon as it has come to rest.
        stand.terminal.fit(open)
        try await stand.until { stand.wire.said.last == .offer(100) }
        #expect(stand.news() == [.offer(100)])
    }

    @Test func aWindowOfAnotherSizeIsClaimedOnceItsViewIsAtRest() async throws {
        let stand = try await Stand()
        defer { stand.ends() }
        stand.settles()
        let view = UIView()
        stand.terminal.observe(view) {}
        stand.host.reshaped()
        stand.host.reconcile()
        stand.terminal.fit(open)
        #expect(stand.news().isEmpty)
        try await stand.until { stand.wire.said.contains(.claim(100)) }
        try await Task.sleep(for: .milliseconds(100))
        #expect(stand.news() == [.claim(100)])
        // What was measured in the last window is no size of this one.
        stand.terminal.observe(view, nil)
        stand.host.reshaped()
        #expect(stand.terminal.grid == nil)
        withExtendedLifetime(view) {}
    }
}
