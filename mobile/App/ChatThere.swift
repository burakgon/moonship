import MoonshipBridge
import SwiftUI

/// A conversation that goes on in its Terminal, while its chat has the
/// agent's own program there show another one: back to before a message,
/// that undone, or a new one. The conversation has another name after it, by
/// which this phone keeps what stands in the field: that goes along.
extension ChatFeed {
    /// The agent's own program can be had to go back, also where a press
    /// only says why not. A chat with a program of its own says `rewind`.
    var goesBackThere: Bool { state?.can.contains("back") == true }

    /// What that program is had to do now, by this phone or by anything else
    /// that shows the chat.
    var going: String? { state?["going"]?.string }

    /// Said over the field while it goes on.
    var goingWords: LocalizedStringKey? {
        switch going {
        case "back": "Going back…"
        case "undo": "Undoing…"
        case "new": "Beginning a new conversation…"
        default: nil
        }
    }

    /// The same, or it was a moment ago: only then does the computer name
    /// the conversation the Terminal shows.
    var changesThere: Bool { going != nil || changed.map { ContinuousClock.now - $0 < .seconds(3) } == true }

    /// The Terminal shows the conversation that `answer` names: what stands
    /// in the field stands in that one's now.
    func goOn(by answer: [String: ChatValue]) {
        guard goesBackThere, let now = answer["session"]?.string, !now.isEmpty else { return }
        changed = .now
        goOn(with: now)
    }

    /// A press on Edit from Here: the question first, or why no message of
    /// the conversation can be gone back to.
    func askToGoBack(to item: ChatItem) {
        if goesBackThere, let why = state?["back"]?["why"]?.string { problemWithSend = why } else { rewinding = item }
    }

    /// What helps where something was not done, as the chat's program names
    /// it beside the words that stand over the field: with other words there
    /// is none.
    var offer: ChatOffer? {
        guard let why = problemWithSend else { return nil }
        if why == Self.older { return .update }
        let back = state?["back"]
        let named = back?["why"]?.string == why ? back?["offer"]?.string : nil
        switch named ?? (session.refusal?.why == why ? session.refusal?.offer : nil) {
        case "terminal": return .terminal
        case "set-up": return back?["file"]?.string.map(ChatOffer.setUp)
        default: return nil
        }
    }

    /// Why nothing goes on from a chat whose computer does not know how.
    static var older: String {
        String(localized: "This chat’s computer runs an older Moonship: update it first.")
    }

    /// A press on it.
    func take(_ offer: ChatOffer) {
        problemWithSend = nil
        switch offer {
        case .terminal: showTerminal()
        case .setUp(let file): settingUp = file
        // The page it opens is the app's, not the chat's.
        case .update: break
        }
    }
}

/// The button beside why something was not done.
enum ChatOffer: Equatable {
    /// Shows the agent's own Terminal.
    case terminal
    /// Has what the agent needs of Moonship's put into this file.
    case setUp(file: String)
    /// Shows what of its computer is to be updated.
    case update

    var title: Text {
        switch self {
        case .terminal: Text("Show Terminal")
        case .setUp: Text("Set Up…")
        case .update: Text("Update…")
        }
    }
}

/// The question before the agent in the Terminal is given the extension of
/// Moonship's that it needs to go back there: which file it goes into, on
/// the computer the agent runs on.
struct ChatSetUpQuestion: ViewModifier {
    let feed: ChatFeed

    func body(content: Content) -> some View {
        content.alert(
            Text("Set up \(feed.agentName)?"),
            isPresented: Binding(get: { feed.settingUp != nil }, set: { if !$0 { feed.settingUp = nil } }),
            presenting: feed.settingUp
        ) { _ in
            Button("Set Up") { feed.ask(["do": "set-up"]) }
            Button("Cancel", role: .cancel) {}
        } message: { file in
            Text(
                verbatim: String(localized: "Moonship adds its extension to \(feed.agentName):") + "\n" + file + "\n\n"
                    + String(localized: "\(feed.agentName) loads it with /reload, which Moonship types there now."))
        }
    }
}
