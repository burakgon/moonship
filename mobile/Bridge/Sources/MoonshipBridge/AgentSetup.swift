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
        public var hasHook: Bool { self == .claude || self == .codex }
    }
    public enum Component: String, Sendable { case skill, hook }
    public enum State: String, Sendable { case current, outdated, missing, foreign, unreadable, unsupported }
    public enum Action: String, Sendable { case setup, remove }

    public struct Status: Identifiable, Equatable, Sendable {
        public let program: Program
        public let found: Bool
        public let skill: State
        public let hook: State
        public var id: Program { program }
    }
    public enum Change: String, Sendable {
        case create = "to create"
        case add = "to add"
        case update = "to update"
        case remove = "to remove"
        case unchanged
        case missing = "not there"
        case untouched = "left alone"
        public var modifiesFile: Bool {
            switch self {
            case .create, .update, .add, .remove: true
            default: false
            }
        }
    }
    public struct Step: Identifiable, Equatable, Sendable {
        public let component: Component
        public let change: Change
        public let path: String
        public var id: Component { component }
    }

    private static func lines(_ output: Data) throws -> [String] {
        guard let text = String(data: output, encoding: .utf8),
            text.unicodeScalars.allSatisfy({
                $0 == "\t" || $0 == "\n" || (!$0.properties.isBidiControl && $0.properties.generalCategory != .control)
            })
        else { throw BridgeFailure.malformed }
        return text.components(separatedBy: "\n").filter { !$0.isEmpty }
    }

    static func decodeStatus(_ output: Data) throws -> [Status] {
        var records = [Program: [Component: State]]()
        var found = [Program: Bool]()
        for line in try lines(output) {
            let f = line.components(separatedBy: "\t")
            guard f.count == 5, let agent = Program(rawValue: f[0]),
                ["found", "not found"].contains(f[1]), let item = Component(rawValue: f[2]),
                let state = State(rawValue: f[3]), records[agent]?[item] == nil,
                found[agent].map({ $0 == (f[1] == "found") }) ?? true
            else { throw BridgeFailure.malformed }
            records[agent, default: [:]][item] = state
            found[agent] = f[1] == "found"
        }
        return try Program.allCases.map { program in
            guard let present = found[program], let skill = records[program]?[.skill], skill != .unsupported,
                let hook = records[program]?[.hook], (hook != .unsupported) == program.hasHook
            else { throw BridgeFailure.incompatible }
            return Status(program: program, found: present, skill: skill, hook: hook)
        }
    }

    static func decodePreview(_ output: Data, program: Program, action: Action) throws -> [Step] {
        var lines = try lines(output)
        guard lines.popLast() == "Nothing was changed: --dry-run tells what would be." else {
            throw BridgeFailure.incompatible
        }
        let components: [Component] = program.hasHook ? [.skill, .hook] : [.skill]
        guard lines.count == components.count else { throw BridgeFailure.malformed }
        return try zip(lines, components).map { line, component in
            let f = line.components(separatedBy: "\t")
            guard f.count == 4, f[0] == program.rawValue, f[1] == component.rawValue,
                let change = Change(rawValue: f[2]), !f[3].isEmpty,
                !change.modifiesFile || (action == .remove) == (change == .remove)
            else { throw BridgeFailure.malformed }
            return Step(component: component, change: change, path: f[3])
        }
    }

    public static func status(on ssh: SSHSession) async throws -> [Status] {
        try decodeStatus(await ssh.run(DesktopTool.status.command, limit: 65536))
    }

    public struct Preview: Sendable {
        public let program: Program
        public let action: Action
        public let steps: [Step]
        fileprivate let session: SSHSession

        /// Repeat only the dry run after confirmation. A replaced transport
        /// or a changed list of files needs a new review. A failed final
        /// command can have partial effects and must never be replayed.
        @MainActor
        public func apply(on ssh: SSHSession, stillActive: () -> Bool) async throws -> String {
            guard session === ssh, stillActive(), steps.contains(where: { $0.change.modifiesFile }) else {
                throw BridgeFailure.disconnected
            }
            let updated = try await AgentSetup.preview(program, action, on: ssh)
            try Task.checkCancellation()
            guard stillActive() else { throw BridgeFailure.disconnected }
            guard updated.steps == steps else {
                throw BridgeFailure.remote(String(localized: "The plan changed. Review the files again."))
            }
            let command = DesktopTool.configure(program, action, dryRun: false)
            let output = try await ssh.run(command.command, limit: 65536)
            return try AgentSetup.lines(output).filter { !$0.contains("\t") }.joined(separator: "\n")
        }
    }

    public static func preview(_ program: Program, _ action: Action, on ssh: SSHSession) async throws -> Preview {
        let command = DesktopTool.configure(program, action, dryRun: true)
        let output = try await ssh.run(command.command, limit: 65536)
        return Preview(
            program: program, action: action, steps: try decodePreview(output, program: program, action: action),
            session: ssh)
    }
}
