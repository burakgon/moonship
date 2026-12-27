import Testing

@testable import MoonshipBridge

/// The name a conversation has of itself, before that of its agent.
@Suite struct TheTitleOfAConversation {
    private func called(_ program: String, _ app: String, _ title: String, chat: Bool = false) -> String? {
        var facts = Facts(id: 1)
        (facts.program, facts.app, facts.title, facts.conversation) = (program, app, title, chat)
        return facts.conversationTitle
    }

    @Test func itIsWhatTheAgentSaysAndNotWhoseItIs() {
        #expect(called("claude", "claude-code", "Fix the list") == "Fix the list")
        for own in ["Claude Code", "claude", "claude-code", "CLAUDE", " Claude Code ", ""] {
            #expect(called("claude", "claude-code", own) == nil, "\(own)")
        }
        #expect(called("agy", "antigravity", "Antigravity") == nil && called("codex", "", "codex") == nil)
        #expect(called("moonship", "claude-code", "Claude Code", chat: true) == nil)
        #expect(called("moonship", "claude-code", "Explain the layout · Ask", chat: true) == "Explain the layout")
        #expect(called("claude", "claude-code", "Explain the layout · Ask") == "Explain the layout · Ask")
    }

    @Test func aShellsFolderIsNoNameOfTheAgentTypedToIt() {
        for place in ["~", "~/orbit", "~/My Files", "/srv/logs", "me@studio: ~/orbit", "me@studio:/srv/logs"] {
            #expect(called("zsh", "claude-code", place) == nil, "\(place)")
            #expect(called("zsh", "", place) == place, "a shell's own")
        }
        for name in ["/review the last commit", "Fix ~/orbit", "ask@home", "Review of render.rs"] {
            #expect(called("zsh", "codex", name) == name, "\(name)")
        }
        // Opened by itself it set the title itself.
        #expect(called("claude", "claude-code", "~/orbit") == "~/orbit")
    }
}
