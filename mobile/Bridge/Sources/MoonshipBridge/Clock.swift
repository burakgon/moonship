import Foundation

/// A time of day as Moonship writes it, the window and the computer's own
/// sentences alike: 14:26, of 24 hours, whatever form the phone itself
/// would give it. Every time of day the phones format themselves is this.
public enum Clock {
    public static func time(_ date: Date, zone: TimeZone = .current) -> String {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = zone
        let parts = calendar.dateComponents([.hour, .minute], from: date)
        return String(format: "%02d:%02d", parts.hour ?? 0, parts.minute ?? 0)
    }
}
