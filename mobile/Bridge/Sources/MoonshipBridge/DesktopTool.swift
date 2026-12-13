/// The same executable as "bridge serve". Only fixed command names and
/// enumerated switches cross the shell boundary. No path from status or
/// the change preview is passed back to the command.
enum DesktopTool {
    case bridge, browserStatus
    case status
    case configure(AgentSetup.Program, AgentSetup.Action, dryRun: Bool)

    var command: String {
        let arguments: String
        switch self {
        case .bridge: arguments = "bridge serve"
        case .browserStatus: arguments = "browser status"
        case .status: arguments = "skill status"
        case .configure(let agent, let action, let dryRun):
            arguments = "skill \(action.rawValue) --agent \(agent.rawValue)" + (dryRun ? " --dry-run" : "")
        }
        return
            #"exec /bin/sh -c 'for p in /Applications/Moonship.app/Contents/MacOS/moonship "$HOME/.local/bin/moonship" /usr/local/bin/moonship /usr/bin/moonship; do if test -x "$p"; then exec "$p" "$@"; fi; done; exec moonship "$@"' moonship "#
            + arguments
    }
}
