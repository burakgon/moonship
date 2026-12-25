import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// A Terminal's conversation shown as a chat while its program goes on
/// (0.19): the view is the phone's own, and it never turns by itself.
@MainActor @Suite struct FollowedConversations {
    /// A computer that follows the conversations in Terminals 4 and 5.
    private func computer() -> Computer {
        let host = Computer(Profile(name: "Office", endpoint: .init(host: "host.invalid", user: "test")))
        var layout = Sidebar()
        layout.rows = [.terminal(4), .terminal(5), .terminal(6)]
        layout.talks = [4: "a", 5: "b"]
        host.layout = layout
        for id: TerminalID in [4, 5, 6] { host.terminals[id] = Terminal(id: id, host: host) }
        return host
    }

    @Test func aFollowedConversationOpensAsAChatAndTheLastChoiceOpensTheNext() {
        let host = computer()
        host.select(4)
        #expect(host.terminals[4]?.talkShown == true && host.terminals[4]?.talkSwitch == .terminal)
        host.showTalk(4, as: .terminal)
        #expect(host.terminals[4]?.talkShown == false && host.profile.talkForm == "terminal")
        host.select(5)
        #expect(host.terminals[5]?.talkShown == false && host.terminals[5]?.talkSwitch == .chat)
        host.showTalk(5, as: .chat)
        // Each keeps its own: 4 as its Terminal, 5 as a chat.
        host.select(4)
        #expect(host.terminals[4]?.talkShown == false && host.profile.talkForm == nil)
        host.select(5)
        #expect(host.terminals[5]?.talkShown == true)
        // "Show Terminal" on a card turns the view, not what opens next.
        host.showTalk(5, as: .terminal, choosing: false)
        #expect(host.terminals[5]?.talkShown == false && host.profile.talkForm == nil)
        // A Terminal nobody follows is shown as itself, with no switch.
        host.select(6)
        #expect(host.terminals[6]?.talkShown == false && host.terminals[6]?.talkSwitch == nil)
    }

    @Test func theTabTheAppOpensOnTakesItsFormWithTheComputersFirstList() {
        // The app began anew: the tab it was left on is in front before the computer has said anything of it.
        func opened(as form: String?) -> Computer {
            var left = Profile(name: "Office", endpoint: .init(host: "host.invalid", user: "test"))
            left.selected = 4
            left.talkForm = form
            let host = Computer(left)
            var list = Sidebar()
            list.rows = [.terminal(4), .terminal(5), .terminal(6)]
            list.talks = [4: "a", 5: "b"]
            host.accept(list)
            return host
        }
        let host = opened(as: nil)
        #expect(host.selected == 4 && host.terminals[4]?.talkShown == true)
        // Another list, or a tap on it in the list, turns nothing that one looks at.
        host.showTalk(4, as: .terminal, choosing: false)
        host.accept(host.layout)
        host.select(4)
        #expect(host.terminals[4]?.talkShown == false)
        // Where Terminals were chosen last, it opens as one.
        #expect(opened(as: "terminal").terminals[4]?.talkShown == false)
    }

    @Test func theViewHoldsWhileTheTabIsInViewWhateverTheComputerNames() {
        let host = computer()
        host.select(4)
        // A reconnection or /clear: it isn't named for a moment. The chat stays, and the switch back with it.
        host.layout.talks = [:]
        host.select(4)
        #expect(host.terminals[4]?.talkShown == true && host.terminals[4]?.talkSwitch == .terminal)
        // Named late, in view: only the switch comes.
        host.select(6)
        host.layout.talks = [6: "c"]
        host.select(6)
        #expect(host.terminals[6]?.talkShown == false && host.terminals[6]?.talkSwitch == .chat)
        // Left and come back to: as it is followed now.
        host.select(4)
        #expect(host.terminals[4]?.talkShown == false && host.terminals[4]?.talkSwitch == nil)
        host.select(6)
        #expect(host.terminals[6]?.talkShown == true)
        // Ended: the Terminal shows again.
        host.endTalk(6)
        #expect(host.terminals[6]?.talkShown == false)
        // A chat of its own is no followed conversation: "Continue as Chat" stays its own.
        host.layout.talks = [4: "a"]
        host.layout.chats = [4: "0123456789abcdef0123456789abcdef"]
        #expect(host.terminals[4]?.followed == false && host.terminals[4]?.talkSwitch == nil)
    }

    @Test func whatIsOpenedInATerminalComesInFrontAsOne() {
        let host = computer()
        // The computer named its conversation before the answer was here.
        host.selectOpened(4)
        #expect(host.selected == 4 && host.terminals[4]?.talkShown == false)
        #expect(host.terminals[4]?.talkSwitch == .chat && host.profile.talkForm == nil)
        // Come back to, it is shown as any other.
        host.select(6)
        host.select(4)
        #expect(host.terminals[4]?.talkShown == true)
        // One not listed yet comes in front too.
        host.selectOpened(7)
        #expect(host.selected == 7 && host.terminals[7]?.talkShown == false)
    }

    @Test func aConversationShownAfterOneThatEndedHasAFeedOfItsOwn() throws {
        let host = computer()
        host.select(4)
        let terminal = try #require(host.terminals[4])
        func end() -> ChatFeed {
            let feed = terminal.chatFeed()
            feed.followed = { false }
            feed.session.onFailure?(ChatFailure.none)
            return feed
        }
        // It ended while another tab was in view.
        let first = end()
        host.select(6)
        host.select(4)
        #expect(first.gone && terminal.talkShown && terminal.chatFeed() !== first)
        // It ended in view, and a press shows the next.
        let second = end()
        host.endTalk(4)
        host.showTalk(4, as: .chat)
        #expect(second.gone && terminal.talkShown && terminal.chatFeed() !== second)
    }

    @Test func aComputerThatFollowsConversationsNeverOffersToTakeOneOver() {
        // Before 0.19: Claude Code in a Terminal may go on as a chat.
        #expect(Computer.continuesAsChat("claude", chats: true, follows: false))
        // A computer that follows: not even while it stops naming the Terminal for a moment.
        #expect(!Computer.continuesAsChat("claude", chats: true, follows: true))
        #expect(!Computer.continuesAsChat("codex", chats: true, follows: false))
        #expect(!Computer.continuesAsChat("claude", chats: false, follows: false))
        // A Terminal that holds a chat of its own is that chat, whatever was shown before.
        let host = computer()
        host.select(4)
        host.layout.chats = [4: "0123456789abcdef0123456789abcdef"]
        #expect(host.terminals[4]?.talkSwitch == nil && host.terminals[4]?.talkInView == false)
    }

    @Test func thePanesThatComeIntoViewTogetherEachTakeTheirForm() {
        let host = computer()
        host.expanded = true
        host.layout.rows = [
            .split(horizontal: true, children: [.terminal(4), .terminal(5)], weights: [1, 1]), .terminal(6),
        ]
        host.select(6)
        // Reached through 4: 5 beside it comes into view as well, as a chat.
        host.select(4)
        #expect(host.terminals[4]?.talkShown == true && host.terminals[5]?.talkShown == true)
        // Tapping the pane beside keeps what it shows.
        host.showTalk(5, as: .terminal, choosing: false)
        host.select(5)
        #expect(host.terminals[5]?.talkShown == false && host.terminals[4]?.talkShown == true)
    }

    @Test func aComputerSavedBeforeHasNoFormForFollowedConversations() throws {
        var saved = Profile(name: "Office", endpoint: .init(host: "host.invalid", user: "test"))
        saved.talkForm = "terminal"
        var json = try #require(
            JSONSerialization.jsonObject(with: JSONEncoder().encode(saved)) as? [String: Any])
        #expect(json["talkForm"] as? String == "terminal")
        json["talkForm"] = nil
        let before = try JSONDecoder().decode(Profile.self, from: JSONSerialization.data(withJSONObject: json))
        #expect(before.talkForm == nil && Computer(before).talkDefault == .chat)
    }
}
