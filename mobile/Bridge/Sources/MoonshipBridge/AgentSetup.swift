import Foundation

public enum AgentSetup {
    public enum Program: String, CaseIterable, Sendable, Identifiable {
        case claude, codex, opencode, pi
        public var id: String { rawValue }
        public var name: String {
            switch self {
            case .claude: "Claude Code"
            case .codex: "Codex"
            case .opencode: "OpenCode"
            case .pi: "Pi"
            }
        }
    }
}
