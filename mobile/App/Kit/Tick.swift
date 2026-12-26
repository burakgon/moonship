import UIKit

/// What a finger feels of its press in a chat, unless the person has turned Haptic Keys off.
@MainActor enum Tick {
    /// It was heard: Send, Stop, an answer, a choice.
    static func light() { if Preferences.shared.haptics { UIImpactFeedbackGenerator(style: .light).impactOccurred() } }
    /// What was to go did not.
    static func failed() {
        if Preferences.shared.haptics { UINotificationFeedbackGenerator().notificationOccurred(.error) }
    }
}
