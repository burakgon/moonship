import MoonshipBridge
import UIKit

/// A long press on the app's icon: New Work, and the last three conversations that were looked at here.
@MainActor enum IconMenu {
    struct Row: Codable, Equatable {
        let computer: UUID
        let token, title, place: String
    }

    private static let key = "icon-menu", most = 3
    static let newWork = "new-work", conversation = "conversation"

    static func rows(_ store: UserDefaults = .standard) -> [Row] {
        store.data(forKey: key).flatMap { try? JSONDecoder().decode([Row].self, from: $0) } ?? []
    }

    /// One was opened: it stands first.
    static func opened(_ row: Row, in store: UserDefaults = .standard) {
        let now = Array(([row] + rows(store).filter { $0.token != row.token }).prefix(most))
        guard now != rows(store) else { return }
        keep(now, in: store)
    }

    static func opened(_ id: TerminalID, on host: Computer) {
        guard let token = Destination.token(profile: host.profile, id: id) else { return }
        let title = host.called(id)
        guard !title.isEmpty else { return }
        opened(Row(computer: host.id, token: token, title: String(title.prefix(60)), place: host.profile.name))
    }

    /// A computer was removed: its conversations are not offered any more.
    static func forget(_ computer: UUID, in store: UserDefaults = .standard) {
        let now = rows(store).filter { $0.computer != computer }
        if now != rows(store) { keep(now, in: store) }
    }

    private static func keep(_ rows: [Row], in store: UserDefaults) {
        store.set(try? JSONEncoder().encode(rows), forKey: key)
        if store == .standard { tell() }
    }

    /// Tells the system. While the app is locked nobody reads there what is talked about.
    static func tell() {
        UIApplication.shared.shortcutItems = items(rows(), locked: Preferences.shared.lock)
    }

    static func items(_ rows: [Row], locked: Bool) -> [UIApplicationShortcutItem] {
        let new = UIApplicationShortcutItem(
            type: newWork, localizedTitle: String(localized: "New Work"), localizedSubtitle: nil,
            icon: .init(systemImageName: "square.and.pencil"))
        guard !locked else { return [new] }
        return [new]
            + rows.map {
                UIApplicationShortcutItem(
                    type: conversation, localizedTitle: $0.title, localizedSubtitle: $0.place,
                    icon: .init(systemImageName: "bubble.left"), userInfo: ["target": $0.token as NSString])
            }
    }

    static func destination(_ item: UIApplicationShortcutItem) -> Destination? {
        if item.type == newWork { return .newWork }
        return (item.userInfo?["target"] as? String).map(Destination.notification)
    }
}

/// The system gives what was pressed there to a window of the app.
final class IconMenuScene: NSObject, UIWindowSceneDelegate {
    func scene(_ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions) {
        if let item = options.shortcutItem { Incoming.shared.destination = IconMenu.destination(item) }
    }

    func windowScene(
        _ scene: UIWindowScene, performActionFor item: UIApplicationShortcutItem, completionHandler: @escaping (Bool) -> Void
    ) {
        Incoming.shared.destination = IconMenu.destination(item)
        completionHandler(true)
    }
}
