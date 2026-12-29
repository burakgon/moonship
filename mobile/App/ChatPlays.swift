import AVKit
import MoonshipBridge
import SwiftUI

/// What plays in a chat: one film or sound at a time. Where its row goes out of sight, a sound goes on, and a film
/// that is in the small window of the system.
@MainActor @Observable final class ChatPlays {
    /// The one that was begun last.
    private(set) var one: ChatPlayed?
    /// The picture of each film, as far as its computer had one.
    private(set) var stills: [String: UIImage] = [:]
    @ObservationIgnored private var asked = Set<String>()
    /// Where each stood as another was begun.
    @ObservationIgnored private var stood: [String: CMTime] = [:]
    @ObservationIgnored let session: ChatSession

    init(_ session: ChatSession) { self.session = session }

    func isAt(_ media: ChatMedia) -> ChatPlayed? { one?.media == media ? one : nil }

    /// Play was pressed on it.
    func play(_ media: ChatMedia) {
        if let one, one.media == media, one.lost == nil { return one.goOn() }
        let from = one?.media == media ? one?.player.currentTime() : stood[media.id]
        put(away: one)
        do {
            let session = session
            let road = try ChatMediaRoad(media) { from, most, key in
                try await session.media(media, from: from, most: most, key: key)
            } give: { session.drop($0) }
            let made = ChatPlayed(media, over: road, from: from)
            made.isAnother = { [weak self, weak made] in
                guard let self, let made, one === made else { return }
                // The file was written anew: it is played as it is now, from its beginning.
                (one, stood[media.id]) = (nil, nil)
                made.end()
                play(media)
            }
            one = made
            made.goOn()
        } catch {}
    }

    private func put(away played: ChatPlayed?) {
        guard let played else { return }
        stood[played.media.id] = played.isAtEnd ? nil : played.player.currentTime()
        played.end()
        one = nil
    }

    /// The row of it went out of sight.
    func leaves(_ media: ChatMedia) {
        guard let one = isAt(media), media.play == .film, !one.isSmall else { return }
        one.pause()
    }

    /// Nobody looks at the chat any more.
    func leaves() { if let one, !one.isSmall { one.pause() } }

    /// The chat is gone.
    func end() { put(away: one) }

    /// A film came in sight.
    func bringStill(of media: ChatMedia) {
        guard media.play == .film, stills[media.id] == nil, asked.insert(media.id).inserted else { return }
        Task {
            do {
                let data = try await session.still(of: media)
                if let picture = await UIImage(data: data)?.byPreparingForDisplay() { stills[media.id] = picture }
            } catch is CancellationError {
                // The line broke: it is asked for as it is seen again.
                asked.remove(media.id)
            } catch {}
        }
    }
}

/// One that was begun: its player, how far it is, and why it stands still.
@MainActor @Observable final class ChatPlayed: NSObject {
    let media: ChatMedia
    private(set) var runs = false
    /// It would go on, and waits for more of it to come.
    private(set) var waits = false
    private(set) var now = 0.0
    private(set) var length: Double
    private(set) var lost: String?
    private(set) var isSmall = false
    @ObservationIgnored let player: AVPlayer
    /// Of a film: the system's player, which goes on in its small window after its row is gone.
    @ObservationIgnored private(set) var screen: AVPlayerViewController?
    @ObservationIgnored var isAnother: (() -> Void)?
    @ObservationIgnored private let road: ChatMediaRoad
    @ObservationIgnored private var watching = [NSKeyValueObservation]()
    @ObservationIgnored private var time: Any?
    /// The person moves its place.
    @ObservationIgnored private var isMoved = false

    var isAtEnd: Bool { length > 0 && now >= length - 0.3 }

    init(_ media: ChatMedia, over road: ChatMediaRoad, from: CMTime?) {
        (self.media, self.road) = (media, road)
        length = media.ms.map { Double($0) / 1000 } ?? 0
        let item = AVPlayerItem(asset: road.asset)
        player = AVPlayer(playerItem: item)
        super.init()
        if media.play == .film {
            let screen = AVPlayerViewController()
            screen.player = player
            screen.allowsPictureInPicturePlayback = true
            screen.canStartPictureInPictureAutomaticallyFromInline = true
            screen.delegate = self
            screen.view.backgroundColor = .black
            self.screen = screen
        }
        road.told = { [weak self] in self?.roadTold() }
        if let from, from.isNumeric, from.seconds > 1 { player.seek(to: from) }
        watching = [
            player.observe(\.timeControlStatus, options: [.initial]) { [weak self] _, _ in
                Task { @MainActor in self?.looks() }
            },
            item.observe(\.status) { [weak self] _, _ in Task { @MainActor in self?.looks() } },
            item.observe(\.duration) { [weak self] _, _ in Task { @MainActor in self?.looks() } },
        ]
        time = player.addPeriodicTimeObserver(forInterval: CMTime(value: 1, timescale: 4), queue: .main) { [weak self] at in
            MainActor.assumeIsolated { self?.passes(at) }
        }
    }

    private func passes(_ at: CMTime) {
        guard !isMoved, at.isNumeric else { return }
        now = at.seconds
        // Over: whoever was silenced for it goes on.
        if isAtEnd, player.timeControlStatus == .paused { Self.quiet() }
    }

    private func looks() {
        let status = player.timeControlStatus
        (runs, waits) = (status != .paused, status == .waitingToPlayAtSpecifiedRate)
        if let item = player.currentItem {
            if item.duration.isNumeric, item.duration.seconds > 0 { length = item.duration.seconds }
            if item.status == .failed, !road.isAnother {
                lost = road.lost ?? String(localized: "This cannot be played here.")
                Self.quiet()
            }
        }
    }

    private func roadTold() {
        if road.isAnother { isAnother?() } else if let why = road.lost { lost = why }
    }

    func goOn() {
        try? AVAudioSession.sharedInstance().setCategory(.playback, mode: media.play == .film ? .moviePlayback : .default)
        try? AVAudioSession.sharedInstance().setActive(true)
        if isAtEnd { player.seek(to: .zero) }
        player.play()
    }

    func pause() { player.pause() }

    func toggle() { if runs { pause() } else { goOn() } }

    /// The person moves its place, and lets go of it.
    func moves(to seconds: Double) { (isMoved, now) = (true, seconds) }
    func moved() {
        player.seek(to: CMTime(seconds: now, preferredTimescale: 600), toleranceBefore: .zero, toleranceAfter: .zero) { [weak self] _ in
            Task { @MainActor in self?.isMoved = false }
        }
    }

    func end() {
        if let time { player.removeTimeObserver(time) }
        (time, watching) = (nil, [])
        player.pause()
        player.replaceCurrentItem(with: nil)
        screen?.player = nil
        road.end()
        Self.quiet()
    }

    private static func quiet() { try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation) }

    /// The picture of a film at the moment it stands at, as large as it is.
    func frame() async -> (picture: UIImage, at: Double)? {
        guard media.play == .film else { return nil }
        let maker = AVAssetImageGenerator(asset: road.asset)
        maker.appliesPreferredTrackTransform = true
        (maker.requestedTimeToleranceBefore, maker.requestedTimeToleranceAfter) = (.zero, CMTime(value: 1, timescale: 10))
        let at = player.currentTime()
        guard at.isNumeric, let made = try? await maker.image(at: at) else { return nil }
        return (UIImage(cgImage: made.image), at.seconds)
    }
}

extension ChatPlayed: @MainActor AVPlayerViewControllerDelegate {
    func playerViewControllerWillStartPictureInPicture(_ screen: AVPlayerViewController) { isSmall = true }
    func playerViewControllerDidStopPictureInPicture(_ screen: AVPlayerViewController) { isSmall = false }
    func playerViewController(_ screen: AVPlayerViewController, failedToStartPictureInPictureWithError error: any Error) { isSmall = false }
}

/// The films and sounds of an answer, a message or a turn, one under the other.
struct ChatPlaysStrip: View {
    let all: [ChatMedia]
    let feed: ChatFeed
    var room: CGFloat?
    var side: HorizontalAlignment = .leading

    var body: some View {
        VStack(alignment: side, spacing: 10) {
            ForEach(all) { ChatPlayRow(media: $0, feed: feed, room: room) }
        }
    }
}

/// One of them: it plays where it stands. What this phone cannot play is a file, as any other.
struct ChatPlayRow: View {
    let media: ChatMedia
    let feed: ChatFeed
    /// The most of the column it may take; none: that of an answer.
    var room: CGFloat?
    @Environment(\.chatWidth) private var width
    @Environment(\.chatInset) private var inset
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure

    var body: some View {
        let room = room ?? ChatType.room(width, measure: measure, inset: inset)
        Group {
            if !ChatMediaRoad.plays(media) || feed.state?.can.contains("media") != true {
                ChatFileCard(file: file, feed: feed, widest: room)
            } else if media.play == .film {
                ChatFilmRow(media: media, feed: feed, room: room)
            } else {
                ChatSoundRow(media: media, feed: feed, room: room)
            }
        }
        .contextMenu {
            Button("Open", systemImage: "eye") { feed.fetched.press(file) }
            Button("Share…", systemImage: "square.and.arrow.up") { feed.fetched.press(file, .share) }
            Button("Copy Path", systemImage: "doc.on.doc") { UIPasteboard.general.string = media.file }
        }
    }

    private var file: ChatSentFile { ChatSentFile(name: media.name, bytes: media.bytes, path: media.file) }
}

private struct ChatFilmRow: View {
    let media: ChatMedia
    let feed: ChatFeed
    let room: CGFloat

    private var size: CGSize {
        ChatShownPictures.size(CGSize(width: media.width ?? 1280, height: media.height ?? 720), room: room)
    }

    var body: some View {
        let plays = feed.plays
        let at = plays.isAt(media)
        // So narrow a one would leave its buttons no room.
        let size = CGSize(width: max(size.width, min(room, 200)), height: max(size.height, 112))
        VStack(alignment: .leading, spacing: 4) {
            Group {
                if let at, let screen = at.screen {
                    ChatFilmScreen(screen: screen).accessibilityIdentifier("chat-film-plays")
                } else {
                    Button { plays.play(media) } label: { still(plays.stills[media.id], size) }
                        .buttonStyle(.plain)
                        .accessibilityLabel(Text("Play \(ChatVisible.text(media.name))")).accessibilityIdentifier("chat-film")
                }
            }
            .frame(width: size.width, height: size.height).clipShape(.rect(cornerRadius: 12))
            ChatPlayWords(media: media, at: at, feed: feed).frame(maxWidth: max(size.width, 160), alignment: .leading)
            if let at, !at.runs, at.lost == nil, at.now > 0 { ChatFrameNote(at: at, feed: feed) }
        }
        .onAppear { plays.bringStill(of: media) }
        .onDisappear { plays.leaves(media) }
    }

    private func still(_ picture: UIImage?, _ size: CGSize) -> some View {
        ZStack {
            Rectangle().fill(Plane.field)
            if let picture { Image(uiImage: picture).resizable().scaledToFill().frame(width: size.width, height: size.height) }
            Image(systemName: "play.fill").font(.system(size: 22)).foregroundStyle(.white).frame(width: 56, height: 56)
                .background(.black.opacity(0.55), in: .circle)
        }
        .contentShape(.rect)
    }
}

/// The system's player in the place of the film's picture: it is the same one where the row is made anew.
/// It stands there as a view: a cell of the chat's list draws no controller, but a sign that says no.
struct ChatFilmScreen: UIViewRepresentable {
    let screen: AVPlayerViewController

    func makeUIView(context: Context) -> Holder { Holder() }
    func updateUIView(_ holder: Holder, context: Context) { holder.hold(screen) }
    static func dismantleUIView(_ holder: Holder, coordinator: ()) { holder.letGo() }

    /// A player that another row had before is taken over by this one.
    final class Holder: UIView {
        private weak var screen: AVPlayerViewController?

        func hold(_ screen: AVPlayerViewController) {
            if self.screen !== screen { letGo() }
            self.screen = screen
            stand()
        }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            stand()
        }

        /// The controller of the page that this is on has the player, once it is on one.
        private func stand() {
            guard window != nil, let screen, let page = sequence(first: next, next: { $0?.next }).lazy.compactMap({ $0 as? UIViewController }).first,
                screen.parent !== page || screen.view.superview !== self
            else { return }
            Self.away(screen)
            page.addChild(screen)
            screen.view.frame = bounds
            screen.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            addSubview(screen.view)
            screen.didMove(toParent: page)
        }

        func letGo() {
            if let screen, screen.view.superview === self { Self.away(screen) }
            screen = nil
        }

        private static func away(_ screen: AVPlayerViewController) {
            screen.willMove(toParent: nil)
            screen.view.removeFromSuperview()
            screen.removeFromParent()
        }
    }
}

/// A sound: play, its name, where it is, and how long it is.
private struct ChatSoundRow: View {
    let media: ChatMedia
    let feed: ChatFeed
    let room: CGFloat
    @ScaledMetric(relativeTo: .body) private var width: CGFloat = 340

    var body: some View {
        let plays = feed.plays
        let at = plays.isAt(media)
        HStack(spacing: 10) {
            Button {
                if let at, at.lost == nil { at.toggle() } else { plays.play(media) }
            } label: {
                Image(systemName: at?.runs == true ? "pause.fill" : "play.fill").font(.system(size: 17, weight: .semibold))
                    .frame(width: 40, height: 40).background(Plane.field, in: .circle)
                    .frame(width: Measure.target, height: Measure.target).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(at?.runs == true ? Text("Pause") : Text("Play \(ChatVisible.text(media.name))"))
            .accessibilityIdentifier("chat-sound")
            VStack(alignment: .leading, spacing: 2) {
                if let at, at.length > 0, at.lost == nil {
                    Text(verbatim: ChatVisible.text(media.name)).chatFont(size: ChatType.line).lineLimit(1).truncationMode(.middle)
                    Slider(
                        value: Binding(get: { min(at.now, at.length) }, set: { at.moves(to: $0) }), in: 0...at.length
                    ) { if !$0 { at.moved() } }
                    .tint(.primary).controlSize(.mini)
                    .accessibilityLabel(Text("Place in the sound"))
                    .accessibilityValue(Text(verbatim: ChatFilm.time(at.now)))
                    HStack {
                        Text(verbatim: ChatFilm.time(at.now))
                        Spacer(minLength: 8)
                        if at.waits { ProgressView().controlSize(.mini) }
                        Text(verbatim: ChatFilm.time(at.length))
                    }
                    .chatFont(size: ChatType.small, digits: true).foregroundStyle(Ink.secondary)
                } else {
                    Text(verbatim: ChatVisible.text(media.name)).chatFont(size: ChatType.line).lineLimit(2).truncationMode(.middle)
                    ChatPlayWords(media: media, at: at, feed: feed, named: false)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.leading, 6).padding(.trailing, 14).padding(.vertical, 8).frame(width: min(width, room))
        .background(Plane.raised, in: .rect(cornerRadius: 12))
        .contentShape(.contextMenuPreview, .rect(cornerRadius: 12))
    }
}

/// What it is called, how long and how large it is, or why it does not play.
private struct ChatPlayWords: View {
    let media: ChatMedia
    let at: ChatPlayed?
    let feed: ChatFeed
    var named = true

    var body: some View {
        // Its whole file may be on its way, to be opened or handed on.
        let transfer = feed.fetched.coming[media.file]
        let long = media.ms.map { ChatFilm.time(Double($0) / 1000) }
        let about = [named ? ChatVisible.text(media.name) : nil, long, FileWords.size(media.bytes)].compactMap(\.self)
        if let transfer, transfer.done > 0 {
            words(String(localized: "\(FileWords.size(transfer.done)) of \(FileWords.size(max(transfer.total, transfer.done)))"))
        } else if let why = at?.lost ?? feed.fetched.lost[media.file] {
            Text(verbatim: why).chatFont(size: ChatType.small).foregroundStyle(Ink.failedText)
                .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("chat-play-lost")
        } else {
            words(about.joined(separator: " · "))
        }
    }

    private func words(_ words: String) -> some View {
        Text(verbatim: words).chatFont(size: ChatType.small, digits: true).foregroundStyle(Ink.secondary).lineLimit(2)
            .truncationMode(.middle)
    }
}

/// Under a film that stands still: something can be said of what is seen there, with its picture.
private struct ChatFrameNote: View {
    let at: ChatPlayed
    let feed: ChatFeed
    @State private var isMade = false

    var body: some View {
        if feed.takesFrameNote(of: at.media) {
            Button {
                isMade = true
                Task {
                    if let (picture, seconds) = await at.frame() { feed.noteFrame(picture, at: seconds, of: at.media) }
                    isMade = false
                }
            } label: {
                Label("Note at \(ChatFilm.time(at.now))", systemImage: "square.and.pencil")
                    .chatFont(size: ChatType.line, weight: .medium).frame(minHeight: Measure.target).contentShape(.rect)
            }
            .buttonStyle(.plain).foregroundStyle(.tint).disabled(isMade)
            .accessibilityIdentifier("chat-frame-note")
        }
    }
}

extension ChatFeed {
    /// What a turn recorded there, where its computer lets it be played.
    func recording(of turn: String, at path: String) -> ChatMedia? {
        guard let item = items.first(where: { $0.id == turn }) else { return nil }
        // One its answer names is told with that.
        return item.ranMedia.first { $0.file == path }
            ?? items.lazy.filter { $0.turn == turn && $0.kind == "text" }.flatMap(\.media).first { $0.file == path }
    }

    /// So many notes a message has of one film.
    private static let frames = 8

    func takesFrameNote(of media: ChatMedia) -> Bool {
        !over && within == nil && attached.filter { $0.name.hasPrefix("frame-") }.count < Self.frames
    }

    /// The picture goes with the message, and the words for it wait in the field.
    func noteFrame(_ picture: UIImage, at seconds: Double, of media: ChatMedia) {
        guard let data = picture.pngData(), data.count <= Attachment.limit else { return }
        let time = ChatFilm.time(seconds)
        attached.append(Attachment(bytes: data, name: "frame-" + time.replacing(":", with: "-") + ".png"))
        let before = draft.isEmpty || draft.hasSuffix("\n") ? draft : draft + "\n"
        // For the agent, in its language: the line is the person's own to change.
        write(before + "At \(time) of \(media.name): ")
        goesOn = true
    }
}
