import MoonshipBridge
import SwiftUI

/// The copy of a chat that this device keeps (`KeptChats`): it is read as the chat is opened, so that the
/// conversation stands there before its computer answers, and written while that goes on.
@MainActor @Observable
final class ChatKeeping {
    /// How long nothing is said of what is on its way: most of it is here before.
    static var patience = Duration.milliseconds(600)
    /// How soon a change is written. While the agent works more follows, and the last of it counts.
    static var soon = Duration.milliseconds(1200), working = Duration.seconds(15)

    /// What stands there is the copy: its computer has not told yet what changed since.
    private(set) var isCopy = false
    /// And that for so long that it is shown paler.
    private(set) var isPale = false
    /// Its computer is reached, and what is new needs so long that it is said.
    private(set) var isLate = false
    /// When all of the conversation was here last; none while it is.
    private(set) var asOf: Date?

    /// The copy that is being read: what changed since is asked for only then.
    @ObservationIgnored private(set) var reading: Task<Void, Never>?
    /// What the conversation goes by, and the one that what stands there is of.
    @ObservationIgnored private var chat: String?
    @ObservationIgnored private var shown: String?
    @ObservationIgnored private var written: Sign?
    @ObservationIgnored private var writing: Task<Void, Never>?
    @ObservationIgnored private var due: (at: ContinuousClock.Instant, task: Task<Void, Never>)?
    @ObservationIgnored private var waiting: Task<Void, Never>?
    /// When its computer was heard last, and when the app was left: a connection that is found dead as the
    /// app comes back told nothing in between.
    @ObservationIgnored private var heard = Date.distantPast
    private static var left: Date?
    private static let leaves: Void = {
        NotificationCenter.default.addObserver(
            forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main
        ) { _ in MainActor.assumeIsolated { left = .now } }
    }()

    /// What a copy says, in short: the same is not written again.
    private struct Sign: Equatable {
        let chat, epoch: String
        let n, items, left: Int
        let floor: Double?
    }

    init() { _ = Self.leaves }

    /// The feed shows this conversation from here on.
    func goes(on feed: ChatFeed, with chat: String) {
        guard chat != self.chat else { return }
        (self.chat, written) = (chat, nil)
        due?.task.cancel()
        due = nil
        feed.visuals.goes(on: chat, home: feed.home)
        guard let home = feed.home else { return }
        feed.shelf.kept = (chat, home)
        // It is of another one, which stood in this Terminal before. A stream that is open by now was asked for
        // what changed in that since: all of this one is asked for.
        let isOpen = isCopy && feed.session.connected
        if isCopy {
            confirmed()
            feed.session.disconnect()
            feed.session.forget()
        }
        defer { if isOpen { feed.begins() } }
        guard feed.session.hello == nil, KeptChats.shared.holds(chat, on: home) else { return }
        reading = Task { [weak self, weak feed] in
            let kept = await KeptChats.shared.read(chat, on: home)
            // How high its pages are is known before the first of them is laid out.
            await feed?.visuals.readHeights()
            guard let self, self.chat == chat else { return }
            reading = nil
            guard let feed, let kept, feed.session.hello == nil else { return }
            (isCopy, asOf, shown) = (true, kept.at, chat)
            guard feed.session.begin(with: kept) else { return confirmed() }
            waits(for: feed)
        }
    }

    /// Its computer is reached, or its stream is opened anew: what is new comes over that.
    func waits(for feed: ChatFeed) {
        waiting?.cancel()
        waiting = Task { [weak self, weak feed] in
            try? await Task.sleep(for: Self.patience)
            guard !Task.isCancelled, let self, let feed, !feed.ready else { return }
            if isCopy, !isPale { isPale = true }
            if feed.reaches, !isLate { isLate = true }
        }
    }

    /// Whether what stands there stays while another beginning of the same conversation comes in parts, as
    /// after its program started anew: until all of that is here.
    func holds(_ feed: ChatFeed) -> Bool {
        !feed.items.isEmpty && !feed.session.ready && chat != nil && chat == shown
            && feed.session.hello?.epoch != feed.hello?.epoch
    }

    /// The feed took in what its session has now.
    func told(_ feed: ChatFeed) {
        guard feed.ready else {
            if !feed.reaches, isLate { isLate = false }
            guard asOf == nil, heard != .distantPast else { return }
            asOf = Self.left.map { heard < $0 ? $0 : .now } ?? .now
            if feed.reaches { waits(for: feed) }
            // Until then nothing changed: that is known of it now.
            write(feed)
            return
        }
        (heard, shown) = (.now, chat)
        if asOf != nil || isLate { confirmed() }
        changes(feed)
    }

    private func confirmed() {
        waiting?.cancel()
        (isCopy, isPale, isLate, asOf) = (false, false, false, nil)
    }

    // MARK: Writing it

    private func changes(_ feed: ChatFeed) {
        guard chat != nil, feed.home != nil else { return }
        let at = ContinuousClock.now + (feed.works ? Self.working : Self.soon)
        if let due, due.at <= at { return }
        due?.task.cancel()
        due = (
            at,
            Task { [weak self, weak feed] in
                try? await Task.sleep(until: at)
                // Whoever scrolls has the phone for that.
                while !Task.isCancelled, feed?.isScrolled == true { try? await Task.sleep(for: .milliseconds(400)) }
                guard !Task.isCancelled, let self, let feed else { return }
                due = nil
                write(feed)
            }
        )
    }

    /// Nobody looks at it any more; `sleeps`: the app is left, which may be its end.
    func leaves(_ feed: ChatFeed, sleeps: Bool) {
        guard feed.ready || due != nil else { return }
        due?.task.cancel()
        due = nil
        let awake = sleeps ? Awake() : nil
        write(feed) { awake?.end() }
    }

    private func write(_ feed: ChatFeed, _ done: @escaping @MainActor () -> Void = {}) {
        guard let chat, chat == shown, let home = feed.home, !isCopy, let kept = feed.session.kept(at: asOf ?? .now)
        else { return done() }
        let sign = Sign(
            chat: chat, epoch: feed.session.hello?.epoch ?? "", n: kept.n, items: kept.items.count,
            left: feed.session.left.count, floor: feed.session.floor)
        let (isSame, before) = (sign == written, writing)
        written = sign
        writing = Task.detached(priority: .utility) {
            await before?.value
            if isSame {
                await KeptChats.shared.stands(chat, on: home, at: kept.at)
            } else {
                await KeptChats.shared.keep(kept, of: chat, on: home)
            }
            await done()
        }
    }

    /// All that was to be written is.
    func settled() async { await writing?.value }
}

/// The line over the field while the chat is not up to date: how its computer is reached, or that what is new
/// is on its way; and how old what stands there is, where that is more than a moment.
struct ChatNetLine: View {
    let host: Computer
    let feed: ChatFeed

    var body: some View {
        let asOf = feed.items.isEmpty ? nil : feed.keeping.asOf
        TimelineView(.periodic(from: (asOf ?? .now).addingTimeInterval(60), by: 60)) { tick in
            let note = asOf.flatMap { tick.date.timeIntervalSince($0) < 59 ? nil : Text("As of \(Self.when($0, now: tick.date))") }
            if host.online {
                NetLine(.dialing, text: Text("Catching up…"), note: note)
            } else {
                ComputerLine(host: host, id: "chat-connect", note: note)
            }
        }
    }

    /// "10:32" today, "Fri 10:32" within the week, "22 Dec" before.
    static func when(_ date: Date, now: Date = .now, calendar: Calendar = .current) -> String {
        let days = calendar.dateComponents([.day], from: calendar.startOfDay(for: date), to: calendar.startOfDay(for: now)).day ?? 0
        let time = Clock.time(date, zone: calendar.timeZone)
        return switch days {
        case ...0: time
        case 1...6: date.formatted(.dateTime.weekday(.abbreviated)) + " " + time
        default: date.formatted(.dateTime.day().month(.abbreviated))
        }
    }
}
