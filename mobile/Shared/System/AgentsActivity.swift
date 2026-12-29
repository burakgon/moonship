import ActivityKit
import Foundation

/// What the Lock Screen and the Dynamic Island show of the agents at work: one for all of them.
struct AgentsActivity: ActivityAttributes {
    struct ContentState: Codable, Hashable, Sendable {
        struct Row: Codable, Hashable, Identifiable, Sendable {
            let id: String
            var title = ""
            /// What it does now, or asks.
            var line = ""
            var asks = false
            var since: Date?
        }
        /// Three at most, those that ask first; none while Moonship is locked.
        var rows = [Row]()
        var working = 0
        var asking = 0
        /// When the app last saw it so.
        var at: Date
        /// Nobody works any more, and nobody asks.
        var isOver = false

        /// The one that a small place has room for.
        var first: Row? { rows.first }
        var more: Int { max(0, working + asking - rows.count) }
    }
}
