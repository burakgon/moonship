import Foundation

/// What the app last knew of the conversations and of the plans, for whatever shows them outside of it. It says when
/// that was, and nothing in it is truer than that moment. While Moonship is locked it has no name, no words and
/// nothing that leads to a conversation.
struct SystemRoster: Codable, Equatable, Sendable {
    enum State: String, Codable, Sendable {
        case waiting, failed, working, done, resting
        /// Its computer is not reached: how it goes there nobody knows.
        case unknown

        init(from decoder: any Decoder) throws {
            self = State(rawValue: try decoder.singleValueContainer().decode(String.self)) ?? .unknown
        }

        /// It is the person's turn.
        var wants: Bool { self == .waiting || self == .failed }
    }

    struct Row: Codable, Equatable, Identifiable, Sendable {
        /// The token its notification leads by; while Moonship is locked its place in the list.
        let id: String
        /// The conversation that words for it are kept under; none where none can be written.
        var chat: String?
        var title = ""
        /// Its project, and its computer where the phone has several.
        var place = ""
        /// What it says to the person, or does now.
        var line = ""
        var state = State.unknown
        /// Since when it goes so.
        var since: Date?
    }

    struct Plan: Codable, Equatable, Identifiable, Sendable {
        struct Window: Codable, Equatable, Sendable {
            let name: String
            /// In percent.
            let used: Double
            var resets: Date?
            var left: Int { max(0, 100 - Int(used.rounded())) }
        }
        let id: String
        var title = ""
        var place = ""
        var windows = [Window]()
        /// When its computer read it.
        var read: Date?
    }

    var at: Date
    var isLocked = false
    /// The one written in last first.
    var rows = [Row]()
    var plans = [Plan]()

    func rows(_ states: State...) -> [Row] { rows.filter { states.contains($0.state) } }
    /// Those that wait for the person first, then those at work, then the finished.
    var inOrder: [Row] { rows(.waiting, .failed) + rows(.working) + rows(.done) }

    /// The app looks at least this often while it is awake: older than that, it may not be so any more.
    static let fresh: TimeInterval = 5 * 60
    func isOld(_ now: Date) -> Bool { now.timeIntervalSince(at) > Self.fresh }

    static let folder = "Roster"
    private static let file = "roster.json"

    static func read(in folder: URL?) -> SystemRoster? {
        guard let data = folder.flatMap({ try? Data(contentsOf: $0.appending(path: file)) }) else { return nil }
        return try? JSONDecoder().decode(SystemRoster.self, from: data)
    }

    func write(in folder: URL?) -> Bool {
        guard let folder, let data = try? JSONEncoder().encode(self) else { return false }
        let ways: Data.WritingOptions = [.atomic, .completeFileProtectionUntilFirstUserAuthentication]
        return (try? data.write(to: folder.appending(path: Self.file), options: ways)) != nil
    }
}

/// The words of what stands outside the app, in a table of its own, which the extensions have too.
enum SystemWords {
    static func asOf(_ date: Date, now: Date = .now, bundle: Bundle = .main) -> String {
        let format = DateFormatter()
        format.locale = Locale(identifier: "en_GB")
        format.dateFormat = Calendar.current.isDate(date, inSameDayAs: now) ? "HH:mm" : "dd.MM. HH:mm"
        let time = format.string(from: date)
        return String(localized: "As of \(time)", table: "System", bundle: bundle)
    }

    static func working(_ count: Int, bundle: Bundle = .main) -> String {
        count == 1
            ? String(localized: "1 agent at work", table: "System", bundle: bundle)
            : String(localized: "\(count) agents at work", table: "System", bundle: bundle)
    }

    static func waiting(_ count: Int, bundle: Bundle = .main) -> String {
        count == 1
            ? String(localized: "1 agent waits for you", table: "System", bundle: bundle)
            : String(localized: "\(count) agents wait for you", table: "System", bundle: bundle)
    }

    static func done(_ count: Int, bundle: Bundle = .main) -> String {
        count == 1
            ? String(localized: "1 agent is done", table: "System", bundle: bundle)
            : String(localized: "\(count) agents are done", table: "System", bundle: bundle)
    }

    static func more(_ count: Int, bundle: Bundle = .main) -> String {
        String(localized: "\(count) more", table: "System", bundle: bundle)
    }

    static func state(_ state: SystemRoster.State, bundle: Bundle = .main) -> String {
        switch state {
        case .waiting: String(localized: "Asks you", table: "System", bundle: bundle)
        case .failed: String(localized: "Failed", table: "System", bundle: bundle)
        case .working: String(localized: "Working", table: "System", bundle: bundle)
        case .done: String(localized: "Finished", table: "System", bundle: bundle)
        case .resting: String(localized: "At rest", table: "System", bundle: bundle)
        case .unknown: String(localized: "Its computer is not reached", table: "System", bundle: bundle)
        }
    }
}
