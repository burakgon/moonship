import Foundation

/// How high a page that an agent drew stands in its answer, by what is read of it as it is drawn.
public struct PageHeight: Equatable, Sendable {
    /// Until it is known, and the least and the most it takes: a higher page moves within itself.
    public static let unknown = 160.0, least = 80.0, most = 1600.0
    /// One that grew so often in a row, each time so soon after the last, grows with its own height, as
    /// with a part that is a little higher than all of it: it stays as it is.
    private static let steps = 10, soon = Duration.milliseconds(500)

    public private(set) var stands: Double?
    private var grew = 0
    private var last: ContinuousClock.Instant?

    public init(_ stands: Double? = nil) { self.stands = stands.map { min(max($0, Self.least), Self.most) } }

    /// All it holds is so high now. True where it takes another height by that.
    public mutating func take(_ told: Double, at now: ContinuousClock.Instant = .now) -> Bool {
        guard told.isFinite, told > 0 else { return false }
        let high = min(max(told.rounded(.up), Self.least), Self.most)
        guard let stands else {
            (self.stands, last) = (high, now)
            return true
        }
        guard high != stands else { return false }
        if high > stands {
            grew = last.map { $0.duration(to: now) < Self.soon } == true ? grew + 1 : 1
            last = now
            guard grew <= Self.steps else { return false }
        }
        self.stands = high
        return true
    }
}
