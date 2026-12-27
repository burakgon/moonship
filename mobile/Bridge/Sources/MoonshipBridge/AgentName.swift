/// The names a computer's interactive agents go by.
public enum AgentName {
    /// Whether the program is an agent's own.
    static func known(_ program: String) -> Bool { called(program) != nil || chats[program] != nil }
    /// What people call the agent of that name; nil for a program that is none.
    private static func called(_ program: String) -> String? {
        switch program {
        case "claude", "claude-code": "Claude Code"
        case "codex": "Codex"
        case "opencode": "OpenCode"
        case "pi": "Pi"
        case "agy", "antigravity": "Antigravity"
        default: nil
        }
    }
    /// Those that are a chat alone, by the names of their programs.
    private static let chats = [
        "gemini": "Gemini CLI", "qwen": "Qwen Code", "auggie": "Auggie", "kimi": "Kimi", "cline": "Cline",
        "droid": "Droid",
    ]
    public static func title(_ program: String) -> String { called(program) ?? chats[program] ?? program }
    /// The agent in a tab, by the name of its program: what it tells of
    /// itself, as Claude Code does with a longer one, or else what the tab was
    /// opened to run. An agent typed in a shell is known by its word alone.
    public static func program(_ facts: Facts) -> String {
        facts.app == "claude-code" ? "claude" : facts.app.isEmpty ? facts.program : facts.app
    }
    public static func title(_ facts: Facts) -> String { title(program(facts)) }
    /// The agent's maker's name, where it is one Moonship knows: the program
    /// its mark is found by, and what people call it.
    public static func maker(_ facts: Facts) -> (program: String, title: String)? {
        let program = program(facts)
        return called(program).map { (mark(program), $0) }
    }
    /// What an agent's mark is found by, however its program is called.
    public static func mark(_ program: String) -> String {
        switch program {
        case "claude-code": "claude"
        case "antigravity": "agy"
        default: program
        }
    }
    /// The agent in a tab by the name a chat knows it by: also one that opens
    /// as a chat alone, where a person started it by its command.
    public static func running(_ facts: Facts) -> String? {
        maker(facts).map { chatName($0.program) } ?? [facts.app, facts.program].first { chats[$0] != nil }
    }
    public static let interactive = ["claude", "codex", "opencode", "pi", "agy"]
    /// The name a chat knows an agent by: Antigravity's program is agy.
    public static func chatName(_ program: String) -> String { program == "agy" ? "antigravity" : program }
}

extension Facts {
    /// What the Terminal is called, as the window calls it: the name a person
    /// gave it, else what it is about, which an agent's conversation says,
    /// else its agent, else its program.
    public var displayName: String {
        if !name.isEmpty { return name }
        if !title.isEmpty { return conversation ? Self.talk(title) : title }
        // A chat that has told nothing of itself yet runs Moonship's program.
        if app.isEmpty && program == "moonship" { return String(localized: "Chat") }
        let called = AgentName.title(self)
        return called.isEmpty ? "Terminal \(id)" : called
    }

    /// What its agent calls the conversation: nil where the title says no more
    /// than whose it is, and where a person typed the agent to a shell and it
    /// is the folder which that shell wrote there.
    public var conversationTitle: String? {
        let title = (conversation ? Self.talk(title) : title).trimmingCharacters(in: .whitespaces)
        let own = [AgentName.title(self), AgentName.program(self), app, program]
        guard !title.isEmpty, !own.contains(where: { title.caseInsensitiveCompare($0) == .orderedSame }) else {
            return nil
        }
        let typed = !app.isEmpty && program != "moonship" && !AgentName.known(program)
        return typed && Self.isPlace(title) ? nil : title
    }

    /// "~", "~/orbit", "/srv/logs" and "me@studio: ~/orbit", as shells say
    /// where they are.
    private static func isPlace(_ title: String) -> Bool {
        let path = title.firstMatch(of: /^[^\s@]+@[^\s:]+:\s?/).map { title[$0.range.upperBound...] } ?? title[...]
        return path == "~" || path.hasPrefix("~/") || path.hasPrefix("/") && !path.contains(where: \.isWhitespace)
    }

    /// Where one agent asks another the title ends with what its composer
    /// does next (`consult::Mode`), which is no part of the name.
    private static func talk(_ title: String) -> String {
        let end = [" · Ask", " · Task", " · Reply", " · Reply to Task"].first { title.hasSuffix($0) }
        return String(title.dropLast(end?.count ?? 0))
    }
}
