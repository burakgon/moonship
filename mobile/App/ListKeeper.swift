import Foundation
import MoonshipBridge

/// The order of a window's list and its drawers, over all the computers it
/// has: what is told of each project goes in, and how the list stands comes
/// out. No drawer opens or shuts by itself while the person uses the window:
/// they are looked at again once they come back from an hour or more without a
/// touch, before they see them.
@MainActor @Observable
final class ListKeeper {
    /// Goes up as a hand does something to the list, or as it is looked at
    /// again for another reason than what the computers tell.
    private(set) var changes = 0
    @ObservationIgnored private var order: ListOrder
    /// By the name of each thing the time its computer told of it, with what
    /// that came to by this device's clock: a clock is never read twice alike,
    /// and a second more would be taken for the person's own writing there.
    @ObservationIgnored private var times: [String: Told]
    /// When each computer without Moonship was in front last.
    @ObservationIgnored private var looks: [String: UInt64]
    @ObservationIgnored private var saved: Kept
    @ObservationIgnored private var touched = Date.distantPast
    /// A finger is on the screen.
    @ObservationIgnored private var down = false
    /// Until then a touch does not hold the drawers yet: the app has just
    /// begun, or come back, and the computers still tell what went on there
    /// meanwhile. And the first touch since.
    @ObservationIgnored private var settles = Date.distantPast
    @ObservationIgnored private var early: UInt64?
    @ObservationIgnored private var again: Task<Void, Never>?
    /// How often its drawers were looked at again for a person who had used it
    /// before: what they saw of it then is somewhere else, and they see it from
    /// its top.
    @ObservationIgnored private(set) var renewals = 0
    /// A hand held them since they were looked at last.
    @ObservationIgnored private var held = false
    @ObservationIgnored private let store: UserDefaults
    /// What time it is; the tests have a clock of their own.
    @ObservationIgnored var now: () -> Date

    /// A computer is not waited for longer than so, and a finger that was
    /// lifted so long ago is about to press nothing.
    static let patience: TimeInterval = 10
    static let rest: TimeInterval = 1
    private static let key = "list-hands"

    struct Told: Codable, Equatable { let told, here: UInt64 }

    private struct Kept: Codable, Equatable {
        var hands = [String: ListOrder.Hand]()
        var times = [String: Told]()
        var looks = [String: UInt64]()
    }

    init(store: UserDefaults = .standard, now: @escaping () -> Date = { .now }) {
        self.store = store
        self.now = now
        saved = store.data(forKey: Self.key).flatMap { try? JSONDecoder().decode(Kept.self, from: $0) } ?? Kept()
        (order, times, looks) = (ListOrder(hands: saved.hands), saved.times, saved.looks)
        returned()
    }

    private var second: UInt64 { UInt64(max(0, now().timeIntervalSince1970)) }

    /// The app begins, or is in sight again.
    func returned() {
        settles = now().addingTimeInterval(Self.patience)
        changes += 1
    }

    /// A finger on the screen, or a key.
    func touch() {
        touched = now()
        if order.free(second), touched < settles {
            early = early ?? second
        } else {
            (early, held) = (nil, true)
            order.touch(second)
        }
    }

    /// A finger came down, or the last one was lifted.
    func hand(down: Bool) {
        self.down = down
        touch()
    }

    /// How the list stands. `waits`: one of its computers is still on its way
    /// and has not told its list yet.
    func take(_ drawers: [ListDrawer], waits: Bool = false) -> [ListOrder.Shown] {
        let told = drawers.map { drawer in
            drawer.told { here($0, $1, ahead: drawer.ahead) }
        }
        defer { save() }
        guard let first = early else {
            renew()
            return order.take(second, told)
        }
        guard !down, now().timeIntervalSince(touched) >= Self.rest else {
            // No drawer opens or shuts under a finger.
            order.touch(second)
            defer { order.release() }
            look(after: Self.rest)
            return order.take(second, told)
        }
        renew()
        let shown = order.take(second, told)
        if !waits || now() >= settles {
            (early, held) = (nil, true)
            order.touch(first)
        } else {
            look(after: settles.timeIntervalSince(now()))
        }
        return shown
    }

    /// Before it is taken: its drawers are looked at again where nobody holds
    /// them any more.
    private func renew() {
        if held, order.free(second) { (held, renewals) = (false, renewals + 1) }
    }

    private func look(after wait: TimeInterval) {
        again?.cancel()
        again = Task { [weak self] in
            try? await Task.sleep(for: .seconds(wait + 0.05))
            if !Task.isCancelled { self?.changes += 1 }
        }
    }

    /// A time a computer told by this device's clock, the same for good for
    /// what goes by `name`. Where one of the two clocks was put right it is
    /// another one.
    private func here(_ time: UInt64, _ name: String, ahead: TimeInterval) -> UInt64 {
        guard time > 0 else { return 0 }
        let here = UInt64(max(1, (Double(time) - ahead).rounded()))
        if let known = times[name], known.told == time, max(known.here, here) - min(known.here, here) <= 60 {
            return known.here
        }
        times[name] = Told(told: time, here: here)
        return here
    }

    /// A drawer was opened by hand, or something of it came in front.
    func open(_ drawer: String) {
        order.open(drawer, second)
        changes += 1
        save()
    }

    func shut(_ drawer: String) {
        order.shut(drawer)
        changes += 1
        save()
    }

    /// All the older rows of a drawer are shown.
    func more(_ drawer: String) {
        order.more(drawer)
        changes += 1
    }

    /// A computer without Moonship is in front now; when it was last.
    func look(at drawer: String) {
        looks[drawer] = second
        save()
    }
    func looked(at drawer: String) -> UInt64 { looks[drawer] ?? 0 }

    /// Nothing of a computer is kept on this device any more.
    func forget(_ host: UUID) {
        let of = { (name: String) in name.hasPrefix(host.uuidString) }
        order.forget(where: of)
        times = times.filter { !of($0.key) }
        looks = looks.filter { !of($0.key) }
        save()
    }

    /// What a hand did is there again with the app: with when they had last
    /// written there, for one that was shut.
    private func save() {
        let shut = order.hands.filter { if case .shut = $0.value { true } else { false } }
        let next = Kept(hands: order.hands, times: times.filter { shut[$0.key] != nil }, looks: looks)
        guard next != saved else { return }
        saved = next
        if let data = try? JSONEncoder().encode(next) { store.set(data, forKey: Self.key) }
    }
}
