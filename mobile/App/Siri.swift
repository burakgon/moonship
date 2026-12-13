import AppIntents

/// Foreground-only navigation. No command or host argument is exposed
/// to external Shortcuts, and WindowRoot still enforces the app lock.
struct ShowActivityIntent: AppIntent {
    static let title: LocalizedStringResource = "Show activity"
    static let supportedModes: IntentModes = .foreground(.immediate)
    static let authenticationPolicy: IntentAuthenticationPolicy = .requiresAuthentication

    @MainActor func perform() async throws -> some IntentResult {
        Incoming.shared.destination = .activity
        return .result()
    }
}

struct ShowTerminalsIntent: AppIntent {
    static let title: LocalizedStringResource = "Show terminals"
    static let supportedModes: IntentModes = .foreground(.immediate)
    static let authenticationPolicy: IntentAuthenticationPolicy = .requiresAuthentication

    @MainActor func perform() async throws -> some IntentResult {
        Incoming.shared.destination = .overview
        return .result()
    }
}

struct FindCommandIntent: AppIntent {
    static let title: LocalizedStringResource = "Find a command"
    static let supportedModes: IntentModes = .foreground(.immediate)
    static let authenticationPolicy: IntentAuthenticationPolicy = .requiresAuthentication

    @MainActor func perform() async throws -> some IntentResult {
        Incoming.shared.destination = .commands
        return .result()
    }
}

struct MoonshipShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(
            intent: ShowActivityIntent(), phrases: ["Show \(.applicationName) activity"],
            shortTitle: "Show activity", systemImageName: "waveform.path")
        AppShortcut(
            intent: ShowTerminalsIntent(), phrases: ["Show my terminals in \(.applicationName)"],
            shortTitle: "Show terminals", systemImageName: "terminal")
        AppShortcut(
            intent: FindCommandIntent(), phrases: ["Find a command in \(.applicationName)"],
            shortTitle: "Find a command", systemImageName: "command")
    }
    static let shortcutTileColor: ShortcutTileColor = .navy
}
