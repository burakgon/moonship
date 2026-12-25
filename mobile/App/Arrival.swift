import Foundation
import MoonshipBridge

/// Computers that a person puts on this phone with a press, from then on until
/// they are connected. The list of agents has all of them at once, as its line
/// about them goes: what stands under that moves a single time.
struct Arrival: Equatable {
    /// So long they are waited for at most.
    static let patience = Duration.seconds(20)

    let id = UUID()
    let until: ContinuousClock.Instant
    /// What each goes by, by its Moonship.
    private(set) var coming = [Data: String]()
    /// One of them did not come, and why was said.
    private(set) var failed: Bool

    /// `before`: what was pressed earlier and is still on its way comes along.
    init(_ rows: [NetworkAnswer.Neighbour], with before: Arrival? = nil, at now: ContinuousClock.Instant = .now) {
        until = now + Self.patience
        failed = before?.failed ?? false
        coming = before?.coming ?? [:]
        take(rows)
    }

    mutating func take(_ rows: [NetworkAnswer.Neighbour]) {
        for row in rows { if let installation = row.installation { coming[installation] = row.title } }
    }

    /// Those that `here` does not have do not come any more.
    mutating func settle(_ rows: [NetworkAnswer.Neighbour], failed: Bool, here: (Data) -> Bool) {
        for case let installation? in rows.map(\.installation) where !here(installation) { coming[installation] = nil }
        self.failed = self.failed || failed
    }

    @MainActor func has(_ host: Computer) -> Bool { host.profile.installation.map { coming[$0] != nil } ?? false }

    var words: String {
        coming.count == 1
            ? String(localized: "Connecting to \(coming.values.first ?? "")")
            : String(localized: "Connecting to \(coming.count) computers")
    }
}

/// What the list of agents says of the computers, at its top and one thing at
/// a time.
enum NetworkLine: Equatable {
    /// Those that were added are on their way.
    case coming(Arrival)
    /// An agent asks for a change.
    case asks(AskedChange)
    /// One of them no longer knows this phone.
    case forgot(Computer)
    /// There are more that could be on it.
    case more(Offer)

    /// What there is to say now, if anything.
    @MainActor init?(_ fleet: Fleet) {
        if let arrival = fleet.arrival {
            self = .coming(arrival)
        } else if let asked = fleet.asked.first {
            self = .asks(asked)
        } else if let host = fleet.forgotten {
            self = .forgot(host)
        } else if let offer = fleet.offering {
            self = .more(offer)
        } else {
            return nil
        }
    }

    static func == (a: Self, b: Self) -> Bool {
        switch (a, b) {
        case (.coming(let a), .coming(let b)): a == b
        case (.asks(let a), .asks(let b)): a == b
        case (.forgot(let a), .forgot(let b)): a === b
        case (.more(let a), .more(let b)): a == b
        default: false
        }
    }

    /// The computers that are not in the list as long as this stands there.
    var arrival: Arrival? { if case .coming(let arrival) = self { arrival } else { nil } }
}

extension Fleet {
    /// Waits for those that a press brings until each is connected, or one does
    /// not go on. Then they are in the list, and how many there are is said.
    func arrive(_ id: UUID) async {
        while let arrival, arrival.id == id, ContinuousClock.now < arrival.until {
            let hosts = arrival.coming.keys.map { on($0) }
            let stands = hosts.contains { $0.map { !$0.online && !$0.coming } ?? false }
            if stands || hosts.allSatisfy({ $0?.online == true }) { break }
            try? await Task.sleep(for: .milliseconds(100))
        }
        guard let arrival, arrival.id == id else { return }
        self.arrival = nil
        if !arrival.failed, !arrival.coming.isEmpty { tellCount() }
    }
}
