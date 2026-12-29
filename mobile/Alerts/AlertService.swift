import UserNotifications
import os

/// Puts an alert's words in the place of the neutral ones it came with. The
/// system runs it, whether or not Moonship is open.
final class AlertService: UNNotificationServiceExtension {
    private typealias Hand = (UNNotificationContent) -> Void
    /// What came and who takes it, until it is handed over.
    private let waiting = OSAllocatedUnfairLock<(came: UNNotificationContent, hand: Hand)?>(uncheckedState: nil)

    override func didReceive(
        _ request: UNNotificationRequest,
        withContentHandler contentHandler: @escaping (UNNotificationContent) -> Void
    ) {
        waiting.withLockUnchecked { $0 = (request.content, contentHandler) }
        hand(AlertDelivery(counts: AlertDelivery.kept).content(for: request.content, keys: try? AlertKeychain().read()))
    }

    /// Its time ran out: what the service wrote is not left standing.
    override func serviceExtensionTimeWillExpire() { hand(nil) }

    private func hand(_ content: UNNotificationContent?) {
        guard
            let (came, hand) = waiting.withLockUnchecked({ waiting in
                defer { waiting = nil }
                return waiting
            })
        else { return }
        hand(content ?? AlertDelivery.content(AlertShown(words: AlertWords().news), as: came))
    }
}
