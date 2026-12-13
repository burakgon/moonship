import CryptoKit
import MoonshipBridge
import SwiftUI
import UserNotifications

/// Outside events can request navigation only. A terminal number can be
/// reused after a Keeper restart, so don't route using the number alone.
enum Destination: Hashable {
    case activity, overview, commands
    case notification(String)

    init(_ screen: LaunchScreen) {
        switch screen {
        case .terminals: self = .overview
        case .commands: self = .commands
        case .activity: self = .activity
        }
    }

    init?(url: URL) {
        let text = url.absoluteString.lowercased()
        guard let screen = LaunchScreen.allCases.first(where: { $0.link?.absoluteString == text }) else { return nil }
        self.init(screen)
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
        guard destination == .notification(token), fleet.acceptsNavigation else { return false }
        let windows = [fleet] + fleet.windows.navigable.filter { $0 !== fleet }
        for window in windows {
            for host in window.computers where host.online {
                if let id = host.layout.ordered.first(where: {
                    host.terminals[$0] != nil && Destination.token(profile: host.profile, id: $0) == token
                }) {
                    destination = nil
                    window.panel = nil
                    window.select(host, id)
                    return true
                }
            }
        }
        if !expired && windows.contains(where: { $0.computers.contains { $0.state == .dialing } }) {
            return false
        }
        destination = nil
        fleet.panel = .activity
        return true
    }
}

final class NotificationDelegate: NSObject, UIApplicationDelegate, UNUserNotificationCenterDelegate {
    func application(
        _ application: UIApplication,
        didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]? = nil
    ) -> Bool {
        PageClip.cleanPreviousLaunch()
        StagedDocument.cleanPreviousLaunch()
        UNUserNotificationCenter.current().delegate = self
        return true
    }

    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse
    ) async {
        guard response.actionIdentifier == UNNotificationDefaultActionIdentifier else { return }
        let token = response.notification.request.content.userInfo["target"] as? String
        await MainActor.run { Incoming.shared.destination = token.map(Destination.notification) ?? .activity }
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
            switch pending {
            case .activity: fleet.panel = .activity
            case .overview: fleet.panel = .overview
            case .commands: fleet.panel = .commands
            case .notification(let token):
                // On cold launch the verified sidebar may still be arriving.
                let end = ContinuousClock.now + .seconds(4)
                await Task.yield()
                while !Task.isCancelled, incoming.destination == pending, fleet.acceptsNavigation {
                    if incoming.route(token, in: fleet, expired: .now >= end) { return }
                    try? await Task.sleep(for: .milliseconds(100))
                }
                return
            }
            incoming.destination = nil
        }
    }
}
