import MoonshipLink
import Observation
import SwiftUI

/// The screen or window a person chose to watch, by the address and the
/// session of the computer that listed it.
struct LiveChoice: Equatable {
    let surface: SharedSurface
    let route: DirectDestination
    let connection: UUID
    /// The same each time its picture starts anew, so the computer gives a
    /// broken one's place to the next; another for every choice.
    let viewer = UUID()
}

/// Why nothing is seen of what was being watched.
enum LiveEnd: Equatable {
    /// The picture ended and nothing else is known: it can be resumed.
    case stopped
    /// Closed on the Mac, or hidden there.
    case gone
    /// Screens are not shared any more, or macOS took its permission back.
    case off, permission
    /// The Mac does not take this device's key.
    case refused
    /// The computer cannot be reached.
    case away

    /// What the computer's list, asked for once more, says of it.
    init(of source: String, answer: Result<ScreenCatalog, any Error>, reachable: Bool) {
        switch answer {
        case .success(let catalog):
            switch catalog.state {
            case .off: self = .off
            case .permission: self = .permission
            case .available: self = catalog.sources.contains { $0.id == source } ? .stopped : .gone
            }
        case .failure(let error):
            self = !reachable ? .away : LinkFailure.refusesKey(error) ? .refused : .stopped
        }
    }

    /// Something done on the Mac brings it back: the list is asked for
    /// meanwhile, and it is shown again by itself.
    var waits: Bool { self == .off || self == .permission || self == .gone }
}

/// What Screens shows of one computer, for as long as it is open: the list as
/// the computer last gave it, what is watched and how, and what was written
/// for it. It is kept above the list and the viewer, so a fold, a turn or a
/// moment without a connection loses none of it.
@MainActor @Observable
final class LiveScreensModel {
    enum Trouble: Equatable {
        /// The computer did not answer, or did not take this device's key.
        case silent, refused
    }

    /// What stands in the list's place, or the list.
    enum Page: Equatable {
        /// This device has no key for the computer: where to get one.
        case unpaired
        case refused, away, silent, off, permission
        /// Asked, and not answered yet.
        case reading
        /// Shared, and there is none: a Mac without a display that is on.
        case nothing
        case list

        init(
            catalog: ScreenCatalog.State?, empty: Bool = false, paired: Bool, reachable: Bool, online: Bool,
            trouble: Trouble?, asking: Bool = false
        ) {
            if !paired {
                self = .unpaired
            } else if trouble == .refused {
                self = .refused
            } else if catalog == .available {
                self = empty ? .nothing : .list
            } else if !reachable {
                self = online ? .reading : .away
            } else if trouble == .silent {
                self = asking ? .reading : .silent
            } else {
                switch catalog {
                case .off: self = .off
                case .permission: self = .permission
                default: self = .reading
                }
            }
        }
    }

    let host: Computer
    let playback = LivePlayback()
    private(set) var catalog: ScreenCatalog?
    private(set) var trouble: Trouble?
    /// It is asked now, not quietly: a page that said it was silent shows that.
    private(set) var asking = false
    private(set) var choice: LiveChoice?
    /// Why the picture ended by itself, once that is known.
    private(set) var end: LiveEnd?
    private var route: DirectDestination?
    private var revision = UUID()
    @ObservationIgnored private var asked = 0
    /// The picture whose window has another shape by now: it is started anew
    /// once, however long the next one takes to come.
    @ObservationIgnored private var outgrown: UUID?

    var quality = LiveQuality.adaptive
    var framing = LiveFraming()
    /// The trackpad under the picture; `nil` where the posture decides.
    var pad: Bool?
    /// A finger on the picture drags, where it scrolls otherwise.
    var drags = false
    /// The field for the Mac stands over the row of controls.
    var typing = false
    /// What was written for each and has not reached it: the window keeps it.
    private let words: FormWords
    var draft: String {
        get { choice.flatMap { words[.screen(host.id, $0.surface.id)] } ?? "" }
        set { if let id = choice?.surface.id { words[.screen(host.id, id)] = newValue.nilIfEmpty } }
    }
    /// Only the picture: the bar and the controls are put away.
    var bare = false
    let pointer = LivePointer()

    init(host: Computer, words: FormWords = FormWords()) {
        self.host = host
        self.words = words
    }

    // MARK: The list

    var page: Page {
        Page(
            catalog: catalog?.state, empty: catalog?.sources.isEmpty ?? true,
            paired: host.profile.activeDirect != nil, reachable: host.canRequestVideo, online: host.online,
            trouble: trouble, asking: asking)
    }

    /// Asks the computer for its screens and windows. What was listed stays
    /// until it answers, and while it does not. `quietly`: by itself, while
    /// something done on the Mac is awaited; its silence says nothing new.
    func refresh(quietly: Bool = false) async {
        guard host.canRequestVideo else { return }
        asked += 1
        let turn = asked
        if !quietly { asking = true }
        defer { if turn == asked { asking = false } }
        let connection = host.connectionID
        let answer = await ask()
        guard !Task.isCancelled, turn == asked, connection == host.connectionID, host.canRequestVideo else { return }
        switch answer {
        case .success(let found): take(found)
        case .failure(let error):
            if LinkFailure.refusesKey(error) {
                trouble = .refused
            } else if !quietly {
                trouble = .silent
            }
        }
    }

    typealias Answer = (catalog: ScreenCatalog, route: DirectDestination)

    private func ask() async -> Result<Answer, any Error> {
        let answer = await askOnce()
        // A computer that stops at this very moment closes the way as one
        // does that turns the key away. Then it is silent the next time.
        guard case .failure(let error) = answer, LinkFailure.refusesKey(error) else { return answer }
        guard (try? await Task.sleep(for: .milliseconds(600))) != nil else { return answer }
        return await askOnce()
    }

    private func askOnce() async -> Result<Answer, any Error> {
        do {
            let answer = try await host.readPairedService { destination in
                let stream: DirectStream
                do {
                    stream = try await destination.open(.displays)
                } catch LinkFailure.rejected {
                    // A Mac whose screens are not shared does not list them.
                    return ScreenCatalog(state: .off)
                }
                defer { stream.close() }
                do {
                    return try await stream.limited(to: .seconds(6)) { try await stream.message(ScreenCatalog.self) }
                } catch {
                    // It took the key, whatever cut it short then.
                    throw LinkFailure.disconnected
                }
            }
            guard answer.0.valid else { throw LinkFailure.invalid }
            return .success((answer.0, answer.1))
        } catch { return .failure(error) }
    }

    func take(_ answer: Answer) {
        catalog = answer.catalog
        route = answer.route
        trouble = nil
        // What was watched is there again, or was listed under a key that has
        // been replaced since: it is shown anew.
        if let choice, end?.waits == true || end == .refused || choice.route.ticket != answer.route.ticket,
            let surface = answer.catalog.sources.first(where: { $0.id == choice.surface.id })
        {
            choose(surface)
        }
    }

    // MARK: What is watched

    /// `nil` too while the app is in the background, which ends nothing.
    private var routes: VideoRoutes? {
        choice.flatMap { VideoRoutes(host: host, selection: $0.route, origin: $0.connection) }
    }

    /// What is said in the picture's place.
    var ended: LiveEnd? {
        guard choice != nil, !host.inBackground else { return nil }
        if routes == nil { return host.profile.activeDirect == nil ? .refused : .away }
        // Its picture stopped as the computer went out of reach.
        if end == .stopped, !host.canRequestVideo, !host.online { return .away }
        return end
    }

    /// The bar and the controls are away, and there is a picture to see.
    var isBare: Bool { bare && ended == nil && playback.header != nil }

    /// Something done on the Mac is awaited, on either page.
    var waits: Bool { ended?.waits == true || (choice == nil && [.off, .permission, .nothing].contains(page)) }

    /// The picture stands still, or the Mac refused a gesture: the list tells why.
    var doubts: Bool {
        choice != nil && end == nil && playback.header != nil && (!playback.live || playback.controlNotice == .window)
    }

    func choose(_ surface: SharedSurface) {
        guard let route, host.canRequestVideo, host.pairedDestinations.contains(route) else { return }
        if choice?.surface.id != surface.id {
            playback.turnOffInput()
            controlEnded()
            framing = LiveFraming(fill: framing.fill)
            bare = false
        }
        playback.controlNotice = nil
        choice = LiveChoice(surface: surface, route: route, connection: host.connectionID)
        end = nil
    }

    /// Back to the list: the picture and the control end.
    func leave() {
        guard choice != nil else { return }
        playback.stop()
        playback.controlNotice = nil
        controlEnded()
        bare = false
        choice = nil
        end = nil
        // Windows came and went meanwhile.
        Task { await refresh(quietly: true) }
    }

    func resume() {
        end = nil
        revision = UUID()
    }

    /// The computer can be asked again: a picture that ended with the
    /// connection goes on with it.
    func reached() { if end == .stopped || end == .away { resume() } }

    /// What one stream of pictures was started for; it starts anew when this changes.
    struct Run: Equatable {
        let viewer: UUID?
        let revision: UUID
        let quality: LiveQuality
        let on: Bool
        let alternate: String?
    }

    /// `awake`: the app is not in the background. A picture and the control
    /// go on while something lies over it for a moment: a banner, the
    /// Control Centre.
    func run(awake: Bool) -> Run {
        let routes = routes
        return Run(
            viewer: choice?.viewer, revision: revision, quality: quality, on: awake && routes != nil && end == nil,
            alternate: routes?.other?.host)
    }

    /// Shows what was chosen until it ends, and then finds out why it did.
    func play(_ run: Run) async {
        guard run.on, let choice, let routes else {
            let controlled = playback.controlling
            playback.stop()
            // The app went to the background with the control in hand: said on the way back.
            if controlled, self.choice != nil, end == nil { playback.controlNotice = .stopped }
            return
        }
        await playback.run(
            .init(source: choice.surface.id, quality: quality, idleSignals: true, viewer: choice.viewer),
            on: routes, constrained: host.constrainedPath)
        guard !Task.isCancelled, playback.ended, self.choice == choice else { return }
        let answer = await ask()
        guard !Task.isCancelled, self.choice == choice else { return }
        if case .success(let found) = answer { catalog = found.catalog }
        end = LiveEnd(of: choice.surface.id, answer: answer.map { $0.catalog }, reachable: host.canRequestVideo)
    }

    /// The picture stands still, or the Mac did not take a gesture: whether
    /// the window is still there, and still of the shape that is shown. A
    /// stream alone cannot tell a closed window from a bad connection, and a
    /// window that was made larger takes no gesture until it is shown anew.
    func look() async {
        guard let choice, let header = playback.header else { return }
        let answer = await ask()
        guard !Task.isCancelled, self.choice == choice, end == nil else { return }
        guard case .success(let found) = answer else {
            // Without a key no waiting brings the picture back.
            if case .failure(let error) = answer, LinkFailure.refusesKey(error) { end = .refused }
            return
        }
        catalog = found.catalog
        let now = LiveEnd(of: choice.surface.id, answer: .success(found.catalog), reachable: true)
        if now != .stopped {
            end = now
        } else if outgrown != header.id,
            let surface = found.catalog.sources.first(where: { $0.id == choice.surface.id }),
            !header.hasShape(width: surface.width, height: surface.height)
        {
            if playback.controlNotice == .window { playback.controlNotice = .reshaped }
            outgrown = header.id
            revision = UUID()
        }
    }

    // MARK: Control

    func takeControl() { playback.turnOnInput() }

    func releaseControl() {
        playback.turnOffInput()
        controlEnded()
    }

    /// Control ended, whoever ended it. What was written and did not arrive
    /// is in the field again when it is next opened.
    func controlEnded() {
        typing = false
        drags = false
        pointer.cancel()
        let words = playback.takeUnwritten()
        if !words.isEmpty { draft = words + draft }
    }

    func press(_ key: ControlPacket.Key) { playback.send(.init(.key, key: key)) }

    func write() {
        guard playback.controlling, !draft.isEmpty else { return }
        playback.write(draft)
        draft = ""
    }

    func centerPointer() {
        pointer.place(.init(x: 0.5, y: 0.5))
        playback.send(pointer.motion.click(.move))
    }
}
