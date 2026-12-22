import Foundation
import MoonshipBridge
import SwiftUI

/// A computer that was sent to this phone over the paired device service, as
/// `Scripts/install.sh` does: its address and its public keys, never a
/// password, in a file that only this app reads. It is added as one of a code
/// is, by the person alone. Until then it waits here, for every window.
@MainActor @Observable
final class Delivery {
    private(set) var card: Pairing?
    @ObservationIgnored let file: URL
    /// The one that was shown last. Closed, it waits, and does not come again
    /// by itself.
    @ObservationIgnored fileprivate var shown: Pairing?

    init(file: URL = .documentsDirectory.appending(path: "MoonshipConnection.json")) { self.file = file }

    private func sent() throws -> Pairing? {
        guard FileManager.default.fileExists(atPath: file.path) else { return nil }
        return try Pairing.decode(Data(contentsOf: file))
    }

    /// Looks whether there is one.
    fileprivate func read() throws {
        let now = try sent()
        if card != now { card = now }
    }

    /// It was added, or is not wanted: it is not asked about again. One that
    /// was sent after it is left where it is.
    fileprivate func settle() {
        if let card, (try? sent()) == card { try? FileManager.default.removeItem(at: file) }
        card = nil
    }
}

extension Fleet {
    /// The computer that was sent to this phone and waits for the person.
    var delivered: Pairing? { windows.delivery.card }

    /// Looks for one as the app starts and as it comes to the front. It is
    /// shown at once where nothing can have been written yet; else it waits as
    /// a line in the lists, and no sheet opens over the words of the person.
    func lookForDelivered(starting: Bool = false) {
        guard started, !locked, !finished else { return }
        let delivery = windows.delivery
        do { try delivery.read() } catch { if starting { notice = error.localizedDescription } }
        guard let card = delivery.card else { return }
        if case .saved(let host) = pairingMatch(card), !host.profile.unmet {
            // It is known already: there is nothing to ask. A window that was
            // opened on a Terminal keeps that in front.
            delivery.settle()
            if starting, target == nil { show(host) }
            return
        }
        guard card != delivery.shown, panel == nil, notice == nil,
            welcomes || starting && !showsDetail && !newWorkInSight
        else { return }
        reviewDelivered()
    }

    /// Shows it as what a code says of a computer is shown. It is added there
    /// or refused; closed, it goes on waiting.
    func reviewDelivered() {
        guard let card = delivered else { return }
        windows.delivery.shown = card
        addComputer(by: .code)
        adding.look(at: card)
    }

    /// The person does not want it.
    func refuseDelivered() {
        windows.delivery.settle()
        adding.close(in: self)
    }

    /// A computer was added: where it is the one that was sent, there is
    /// nothing left to ask.
    func settleDelivered(with host: Computer) {
        guard let card = delivered, case .saved(let same) = pairingMatch(card), same === host else { return }
        windows.delivery.settle()
    }
}

/// Says that a computer was sent to this phone, with the way to look at it.
struct DeliveredLine: View {
    @Environment(Fleet.self) private var fleet

    var body: some View {
        if let card = fleet.delivered {
            NetLine(
                .needsYou, text: Text("“\(card.name)” was sent to this phone"), textID: "delivered-computer",
                actionTitle: Text("Review"), actionID: "delivered-review", action: fleet.reviewDelivered)
        }
    }
}
