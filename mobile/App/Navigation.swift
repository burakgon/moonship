import CryptoKit
import MoonshipBridge
import SwiftUI
import UserNotifications

/// Outside events can request navigation only. A terminal number can be
/// reused after a Keeper restart, so don't route using the number alone.
enum Destination: Hashable {
    case newWork
    case notification(String)
    /// What the plans have left.
    case plans
    /// A link fills the page of new work, or could not.
    case link(StartLink, byLink: Bool = true)
    case refused(String)
    /// Words for the conversation of a token, agreed to outside of the app: they go once.
    case say(String, token: String, chat: String?, id: UUID)
    /// What a pushed alert is of.
    case alert(AlertTarget)

    /// The one that leads to its conversation.
    var token: String? {
        switch self {
        case .notification(let token), .say(_, let token, _, _): token
        default: nil
        }
    }

    static func token(profile: Profile, id: TerminalID) -> String? {
        guard let keeper = profile.keeper else { return nil }
        var bytes = Data(profile.id.uuidString.utf8)
        bytes.append(keeper)
        bytes.append(contentsOf: String(id).utf8)
        return Data(SHA256.hash(data: bytes)).base64EncodedString()
    }
}

@MainActor @Observable
final class Incoming {
    static let shared = Incoming()
    var destination: Destination?

    /// A notification is process-wide. Resolve it against every active
    /// window before the first observer can consume it as a generic alert.
    /// A targeted workspace may have intentionally left other hosts idle.
    @discardableResult
    func route(_ token: String, in fleet: Fleet, expired: Bool) -> Bool {
        guard let pending = destination, pending.token == token, fleet.acceptsNavigation else { return false }
        let windows = [fleet] + fleet.windows.navigable.filter { $0 !== fleet }
        for window in windows {
            for host in window.computers where host.online {
                if let id = host.layout.ordered.first(where: {
                    host.terminals[$0] != nil && Destination.token(profile: host.profile, id: $0) == token
                }) {
                    destination = nil
                    window.panel = nil
                    window.select(host, id)
                    if case .say(let words, _, _, _) = pending, let terminal = host.terminals[id] {
                        window.send(words, to: terminal)
                    }
                    return true
                }
            }
        }
        if !expired && windows.contains(where: { $0.computers.contains { $0.state == .dialing } }) {
            return false
        }
        destination = nil
        fleet.panel = nil
        if case .say(let words, _, let chat, _) = pending {
            fleet.keep(words, for: chat)
        } else {
            fleet.compactColumn = .sidebar
        }
        return true
    }
}

final class NotificationDelegate: NSObject, UIApplicationDelegate, UNUserNotificationCenterDelegate {
    func application(
        _ application: UIApplication,
        didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]? = nil
    ) -> Bool {
        StagedDocument.cleanPreviousLaunch()
        UNUserNotificationCenter.current().delegate = self
        AgentAlert.register()
        IconMenu.tell()
        SystemTeller.shared.begin()
        return true
    }

    func application(
        _ application: UIApplication, configurationForConnecting session: UISceneSession,
        options: UIScene.ConnectionOptions
    ) -> UISceneConfiguration {
        let one = UISceneConfiguration(name: nil, sessionRole: session.role)
        if session.role == .windowApplication { one.delegateClass = IconMenuScene.self }
        return one
    }

    func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken token: Data) {
        PushToken.shared.came(token)
    }

    func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: any Error) {
        PushToken.shared.failed()
    }

    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse
    ) async {
        let content = response.notification.request.content
        let words = (response as? UNTextInputNotificationResponse)?.userText
        let alert = AgentAlert(carried: content.userInfo), pushed = AlertTarget(content.userInfo)
        let token = content.userInfo["target"] as? String
        switch response.actionIdentifier {
        case UNNotificationDefaultActionIdentifier, AgentAlert.Act.open.rawValue:
            await MainActor.run {
                Incoming.shared.destination = pushed.map(Destination.alert) ?? token.map(Destination.notification)
            }
        case let act:
            guard let act = AgentAlert.Act(rawValue: act) else { return }
            if let alert {
                await AlertActs.shared.act(act, words: words, on: alert)
            } else if let pushed, act == .reply, let words {
                await AlertActs.shared.reply(words, to: pushed)
            }
        }
    }

    /// Moonship is in front: what stands in sight there is told by itself.
    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter, willPresent notification: UNNotification
    ) async -> UNNotificationPresentationOptions {
        let content = notification.request.content
        guard let pushed = AlertTarget(content.userInfo) else {
            // Its own the window tells by itself, in its list and its bell.
            return []
        }
        return await AgentAlerts.shared.presents(pushed, mark: notification.request.identifier)
    }
}

struct NavigationEvents: View {
    let fleet: Fleet
    @Environment(\.scenePhase) private var phase
    private let incoming = Incoming.shared

    var body: some View {
        let pending = fleet.acceptsNavigation && phase == .active ? incoming.destination : nil
        Color.clear.frame(width: 0, height: 0).task(id: pending) {
            guard let pending, !Task.isCancelled, incoming.destination == pending, !fleet.finished, !fleet.locked else {
                return
            }
            if case .alert(let target) = pending { return await AgentAlerts.shared.follow(target, in: fleet, as: pending) }
            if let token = pending.token {
                // On cold launch the verified sidebar may still be arriving; what is to be said waits longer for it.
                let says = if case .say = pending { true } else { false }
                let end = ContinuousClock.now + .seconds(says ? 20 : 4)
                await Task.yield()
                while !Task.isCancelled, incoming.destination == pending, fleet.acceptsNavigation {
                    if incoming.route(token, in: fleet, expired: .now >= end) { return }
                    try? await Task.sleep(for: .milliseconds(100))
                }
                return
            }
            incoming.destination = nil
            switch pending {
            case .newWork:
                fleet.panel = nil
                fleet.startWorkspace()
            case .plans: fleet.openMore(.usage)
            case .link(let link, let byLink):
                fleet.panel = nil
                fleet.fill(from: link, byLink: byLink)
            case .refused(let why): fleet.notice = why
            case .notification, .say, .alert: break
            }
        }
    }
}
