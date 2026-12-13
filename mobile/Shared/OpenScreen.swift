import AppIntents
import SwiftUI

/// A launcher can only select a built-in screen. It carries no endpoint,
/// terminal identifier, free-form command or account-specific data.
enum LaunchScreen: String, AppEnum, CaseIterable, Sendable {
    case terminals, activity, commands

    static let typeDisplayRepresentation = TypeDisplayRepresentation(name: "Moonship screen")
    static let caseDisplayRepresentations: [LaunchScreen: DisplayRepresentation] = [
        .terminals: DisplayRepresentation(title: "Terminals"),
        .activity: DisplayRepresentation(title: "Activity"),
        .commands: DisplayRepresentation(title: "Commands"),
    ]

    var link: URL? { URL(string: "moonship://" + rawValue) }

    var label: LocalizedStringKey {
        switch self {
        case .terminals: "Terminals"
        case .activity: "Activity"
        case .commands: "Commands"
        }
    }

    var symbol: String {
        switch self {
        case .terminals: "terminal"
        case .activity: "waveform.path"
        case .commands: "command"
        }
    }
}

struct OpenScreen: OpenIntent, TargetContentProvidingIntent {
    static let title: LocalizedStringResource = "Open Moonship"
    static let authenticationPolicy: IntentAuthenticationPolicy = .requiresAuthentication
    @Parameter(title: "Screen") var target: LaunchScreen
    init() {}
    init(_ screen: LaunchScreen) { target = screen }
}
