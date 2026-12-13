import ActivityKit

/// This is the entire payload of a Lock Screen activity.
/// Never include terminal titles, paths, hosts, agent prompts or replies.
struct FleetActivity: ActivityAttributes, Sendable {
    struct ContentState: Codable, Hashable, Sendable {
        var working = 0
        var waiting = 0
        var finished = 0
        var online = 0
    }
}
