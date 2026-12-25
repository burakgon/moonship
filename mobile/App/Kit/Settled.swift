import SwiftUI

/// Whether an answer has stood in its place for a moment. What comes up by
/// itself may come under a finger that was on its way to what was there
/// before, and that press does not count.
@MainActor
final class Settled {
    static let moment = Duration.milliseconds(350)

    private var place: CGRect?
    private var rested = false
    private var since = ContinuousClock.now

    /// Where it stands, told as often as that is measured: the same place says
    /// nothing new.
    func stands(at place: CGRect, _ now: ContinuousClock.Instant = .now) {
        guard place != self.place else { return }
        (self.place, since) = (place, now)
    }

    /// The page it is on has come to rest, or begins to go.
    func rests(_ rests: Bool, _ now: ContinuousClock.Instant = .now) {
        guard rests != rested else { return }
        (rested, since) = (rests, now)
    }

    func counts(_ now: ContinuousClock.Instant = .now) -> Bool {
        rested && place != nil && now - since >= Self.moment
    }
}

extension View {
    /// Tells `settled` where this stands, and when its page rests.
    func settles(_ settled: Settled) -> some View {
        onGeometryChange(for: CGRect.self) {
            $0.frame(in: .global)
        } action: {
            settled.stands(at: $0)
        }
        .background { Rest { settled.rests($0) }.frame(width: 0, height: 0) }
    }
}

/// Tells when the page it stands on has come to rest, and when it begins to
/// go: while it slides in or out it does not rest.
struct Rest: UIViewControllerRepresentable {
    let changed: (Bool) -> Void

    func makeUIViewController(context: Context) -> Watch { Watch() }
    func updateUIViewController(_ watch: Watch, context: Context) { watch.changed = changed }

    final class Watch: UIViewController {
        var changed: (Bool) -> Void = { _ in }

        override func viewDidAppear(_ animated: Bool) {
            super.viewDidAppear(animated)
            changed(true)
        }

        override func viewWillDisappear(_ animated: Bool) {
            super.viewWillDisappear(animated)
            changed(false)
        }
    }
}
