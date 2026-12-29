import Foundation
import UserNotifications

/// What stands for an alert that came: its words, or where they may not be
/// read, words that name no agent, no computer and no project.
struct AlertShown: Equatable, Sendable {
    var title = "Moonship"
    var under = ""
    var words: String
    /// The name of the category whose words the phone shows where it hides
    /// these: one for each kind.
    var category = Self.news
    /// Where a press leads; nil: the app opens, and no more.
    var target: AlertTarget?

    /// The categories that are of no kind.
    static let news = "news"
    static let locked = "locked"
}

/// Opens what came. Used by the extension alone; the app holds it so that
/// its tests can.
struct AlertDelivery: Sendable {
    var words = AlertWords()
    let counts: AlertCounts

    /// Where the extension keeps what it has seen: its own folder.
    static let kept = AlertCounts(
        folder: URL.applicationSupportDirectory.appending(path: "Alerts", directoryHint: .isDirectory))

    func shown(_ box: String?, keys: AlertKeys?, now: Date = .now) -> AlertShown {
        guard let box, let keys, let (computer, opened) = keys.open(box),
            counts.take(
                opened.count, of: computer.phone, at: now.addingTimeInterval(computer.ahead),
                keeping: Set(keys.computers.map(\.phone))),
            let news = try? JSONDecoder().decode(AlertNews.self, from: opened.text)
        else { return AlertShown(words: words.news) }
        let target = AlertTarget(news, on: computer.id)
        guard !keys.locked else {
            return AlertShown(words: words.locked, category: AlertShown.locked, target: target)
        }
        return AlertShown(
            title: words.title(news, from: computer.name),
            under: words.under(news, on: keys.several ? computer.name : nil),
            words: words.words(news, from: computer.name), category: news.kind?.rawValue ?? AlertShown.news,
            target: target)
    }

    /// The alert to show in the place of the one that came. Nothing of that
    /// one stays but whether it sounds: its words are the service's.
    func content(for came: UNNotificationContent, keys: AlertKeys?) -> UNNotificationContent {
        Self.content(shown(came.userInfo["box"] as? String, keys: keys), as: came)
    }

    static func content(_ shown: AlertShown, as came: UNNotificationContent) -> UNNotificationContent {
        let content = UNMutableNotificationContent()
        (content.title, content.subtitle, content.body) = (shown.title, shown.under, shown.words)
        content.categoryIdentifier = shown.category
        content.userInfo = shown.target?.carried ?? [:]
        content.sound = came.sound == nil ? nil : .default
        content.interruptionLevel = came.interruptionLevel == .passive ? .passive : .active
        return content
    }
}
