import LocalAuthentication
import SwiftUI

/// Moonship's mark alone on the ground: as it starts, while another app is in
/// front of it, and over its lock, where its name and the one way in stand
/// with it. The mark keeps its place from one to the next.
struct MarkPage: View {
    /// Opens the lock; nil where there is none to open.
    var unlock: (() -> Void)?

    var body: some View {
        VStack(spacing: 14) {
            MoonMark().frame(width: 132)
            Text(verbatim: "Moonship").font(.title2.weight(.bold)).accessibilityAddTraits(.isHeader)
                .opacity(unlock == nil ? 0 : 1)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .pageFoot {
            MainAction("Unlock", symbol: Self.sign) { unlock?() }
                .accessibilityIdentifier("unlock").opacity(unlock == nil ? 0 : 1)
        }
        .background { Color(uiColor: .systemBackground).ignoresSafeArea() }
        .accessibilityHidden(unlock == nil)
    }

    /// The sign of what this device knows its person by.
    private static let sign: String = {
        let device = LAContext()
        _ = device.canEvaluatePolicy(.deviceOwnerAuthentication, error: nil)
        return switch device.biometryType {
        case .faceID: "faceid"
        case .touchID: "touchid"
        case .opticID: "opticid"
        default: "lock.open"
        }
    }()
}
