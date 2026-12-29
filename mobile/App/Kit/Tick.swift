import UIKit

/// What a finger feels of its press in a chat, unless the person has turned Haptic Keys off.
@MainActor enum Tick {
    /// It was heard: Send, Stop, an answer, a choice.
    static func light() { if Preferences.shared.haptics { UIImpactFeedbackGenerator(style: .light).impactOccurred() } }
    /// An answer began, or grew: as soft as can be felt. The same one all along, or each would come late.
    static func written() { if Preferences.shared.haptics { soft.impactOccurred(intensity: 0.6) } }
    private static let soft = UIImpactFeedbackGenerator(style: .soft)
    /// What was to go did not.
    static func failed() {
        if Preferences.shared.haptics { UINotificationFeedbackGenerator().notificationOccurred(.error) }
    }
}
