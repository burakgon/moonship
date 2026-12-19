import CryptoKit
import MoonshipBridge
import SwiftUI
import UserNotifications

/// Outside events can request navigation only. A terminal number can be
/// reused after a Keeper restart, so don't route using the number alone.
enum Destination: Hashable {
    case notification(String)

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
        fleet.panel = nil
        fleet.compactColumn = .sidebar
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
        return true
    }

    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse
    ) async {
        guard response.actionIdentifier == UNNotificationDefaultActionIdentifier else { return }
        let token = response.notification.request.content.userInfo["target"] as? String
        await MainActor.run { Incoming.shared.destination = token.map(Destination.notification) }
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
            if case .notification(let token) = pending {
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

/// Titles the system back button of a workspace on a phone with the number
/// of other workspaces that wait, as a messaging app does. The system's
/// button keeps the system's edge swipe; a hidden bar turns it off, so where
/// the work hides its bar (a short screen with a side bar) the swipe is
/// asked for here, and given back to the system once the bar shows again.
struct BackTitle: UIViewControllerRepresentable {
    let waiting: Int
    var barHidden = false

    /// Lets the edge swipe begin over a hidden bar, while there is a screen
    /// to go back to and none is on its way.
    final class Swipe: NSObject, UIGestureRecognizerDelegate {
        weak var navigation: UINavigationController?
        weak var system: UIGestureRecognizerDelegate?

        func gestureRecognizerShouldBegin(_ gesture: UIGestureRecognizer) -> Bool {
            guard let navigation, navigation.viewControllers.count > 1 else { return false }
            return navigation.transitionCoordinator == nil
        }
    }

    final class Probe: UIViewController {
        var waiting = 0
        var barHidden = false
        private var swipe: Swipe?

        override func didMove(toParent parent: UIViewController?) {
            super.didMove(toParent: parent)
            attach()
        }

        /// The list is the first screen of the stack the workspace was pushed on.
        func attach() {
            var next = parent
            while let controller = next {
                if let navigation = controller as? UINavigationController, navigation.viewControllers.count > 1,
                    let list = navigation.viewControllers.first
                {
                    let back = UIBarButtonItem(
                        title: waiting > 0 ? waiting.formatted() : "", style: .plain, target: nil, action: nil)
                    back.accessibilityLabel =
                        waiting > 0
                        ? String(localized: "Workspaces, \(waiting) waiting") : String(localized: "Workspaces")
                    list.navigationItem.backBarButtonItem = back
                    list.navigationItem.backButtonDisplayMode = waiting > 0 ? .default : .minimal
                    keepSwipe(navigation)
                }
                next = controller.parent
            }
        }

        private func keepSwipe(_ navigation: UINavigationController) {
            guard let gesture = navigation.interactivePopGestureRecognizer else { return }
            if barHidden {
                guard swipe == nil else { return }
                let swipe = Swipe()
                swipe.navigation = navigation
                swipe.system = gesture.delegate
                gesture.delegate = swipe
                self.swipe = swipe
            } else {
                giveSwipeBack()
            }
        }

        /// The system's own again, once the bar shows or the workspace goes.
        func giveSwipeBack() {
            guard let swipe else { return }
            if let gesture = swipe.navigation?.interactivePopGestureRecognizer, gesture.delegate === swipe {
                gesture.delegate = swipe.system
            }
            self.swipe = nil
        }

        override func willMove(toParent parent: UIViewController?) {
            if parent == nil { giveSwipeBack() }
            super.willMove(toParent: parent)
        }
    }

    func makeUIViewController(context: Context) -> Probe { Probe() }
    func updateUIViewController(_ probe: Probe, context: Context) {
        probe.waiting = waiting
        probe.barHidden = barHidden
        probe.attach()
    }

    static func dismantleUIViewController(_ probe: Probe, coordinator: ()) {
        probe.giveSwipeBack()
    }
}
