import MoonshipBridge
import SwiftUI

/// Why a turn failed, as its note tells it (0.51): of which kind that is and, of a plan that is
/// used up, which of its limits and until when. The program words it once for everybody.
struct ChatFailed: Equatable {
    let kind: String
    /// That is waited for, and nothing to mend.
    let limit: PlanStop?

    init?(_ item: ChatItem) {
        guard item.kind == "note", let told = item["failure"], let kind = told["kind"]?.string else { return nil }
        self.kind = kind
        limit = kind == "limit" ? PlanStop(failure: told) : nil
    }

    /// Its one sentence. The program tells a limit's time by its computer's clock, which can be in
    /// another country: here it is said by this phone's.
    @MainActor func words(_ item: ChatItem, now: UInt64) -> String {
        guard let limit else { return ChatNote.words(item) }
        let name = ChatWords.local(limit.limit)
        let words =
            limit.until.map { String(localized: "Your \(name) is used up until \(PlanStopWords.when($0, now: now)).") }
            ?? String(localized: "Your \(name) is used up.")
        // In some languages the name of the limit is its first word.
        return String(words.prefix(1)).localizedUppercase + words.dropFirst()
    }
}

/// What helps where an agent failed or cannot go on. The program names it, the most useful first;
/// some of it is this app's to do, which knows the accounts, the models and the Terminal.
extension ChatFeed {
    /// Its plan stopped the last turn, and nothing happened since: the card over the field says so.
    var planStands: Bool { Self.planStands(state) }
    static func planStands(_ state: ChatState?) -> Bool {
        guard let state, !["working", "asking", "compacting", "stopping", "starting"].contains(state.phase) else {
            return false
        }
        return state["usedUp"]?.object != nil || state.goOn != nil
    }

    /// The program of its agent, as its marks go by: claude, codex, agy.
    func program(on host: Computer, in terminal: Terminal) -> String {
        host.facts[terminal.id].flatMap(AgentName.maker)?.program ?? ChatStart.agent(hello?.agent ?? "")
    }

    /// The account it runs in.
    func account(on host: Computer, in terminal: Terminal) -> String {
        ChatStart.account(host.layout.profiles[terminal.id], agent: program(on: host, in: terminal))
    }

    /// Who else can go on with this conversation: the other accounts of its own agent, then other
    /// agents. Nobody before its first answer, nor in a side chat.
    func others(on host: Computer, in terminal: Terminal) -> [AgentProfile] {
        guard lastWholeTurn != nil, !isSide else { return [] }
        let (own, agent) = (account(on: host, in: terminal), program(on: host, in: terminal))
        let all = (host.agentProfiles ?? []).filter { !$0.hidden && $0.id != own && host.canChat($0.agent) }
        return all.filter { $0.agent == agent } + all.filter { $0.agent != agent }
    }

    /// What a note offers that can be done here and now: nothing stands on a button that does nothing.
    func offers(of note: ChatItem, on host: Computer, in terminal: Terminal) -> [(id: String, name: String)] {
        let now = host.clock() ?? UInt64(Date.now.timeIntervalSince1970)
        var all = ChatNote.actions(note).compactMap { action -> (id: String, name: String)? in
            let named = (id: action.id, name: ChatWords.local(action.name))
            switch action.id {
            case "go-on", "continue-at-reset":
                // Only a note of before says no time beside it.
                guard let until = ChatFailed(note)?.limit?.until else { return named }
                return until > now ? (action.id, PlanStopWords.goOn(at: until, now: now)) : nil
            case "other-account": return others(on: host, in: terminal).isEmpty ? nil : named
            case "other-model":
                let model = ChatStart.option(state, "model")
                let some = ChatStart.choices(model).count { $0.why == nil } > 1
                return some && !ChatStart.locked(model) ? named : nil
            case "compact": return state?.can.contains("compact") == true ? named : nil
            case "terminal": return (action.id, String(localized: "Show Terminal"))
            // It stands at the end, by this app's own page.
            case "folder": return nil
            default: return named
            }
        }
        // The folder of the conversation is gone: it goes on in another one.
        if note["of"]?.string == "no-folder", note.state != "gone", state?["follows"]?.bool != true, within == nil {
            all.append((id: "folder", name: String(localized: "Choose Another Folder…")))
        }
        return all
    }

    /// Whether that can be done now. The Terminal is there to be seen at any time; all else is the computer's to do,
    /// once it has told what is new.
    func takes(_ action: String) -> Bool { ready || action == "terminal" }

    /// Does what a note offers.
    func act(_ action: String, under note: ChatItem) {
        guard takes(action) else { return }
        switch action {
        case "terminal": showTerminal()
        // Undo of a going back also takes its words from the field.
        case "undo": undoRewind(note: note.id)
        case "sign-in", "signin": signIn()
        case "other-account": sheet = .elsewhere
        case "other-model": sheet = .model
        default: choose(action, under: note.id)
        }
    }

    /// Nobody is signed in: the agent's own sign-in begins in the chat (0.57). With a program of
    /// before the chat goes on as a Terminal for it.
    func signIn() {
        if signsHere { return _ = ask(["do": "act", "action": "sign-in-here"]) }
        if state?["follows"]?.bool == true { return showTerminal() }
        ask(["do": "form", "form": "terminal"])
    }

    var signsHere: Bool { state?["signs"]?.object != nil }

    /// Where the sign-in for the failure `note` is, or that of none, as its program tells it.
    func signsSay(of note: String?) -> String? {
        guard let signs = state?["signs"], signs["id"]?.string == note else { return nil }
        return signs["says"]?.string.map { ChatWords.local($0) }
    }
}

/// Why a turn failed, in the conversation: one plain sentence, the agent's own words under it as
/// far as two lines hold them, and what helps.
struct ChatFailedNote: View {
    let item: ChatItem
    let failed: ChatFailed
    let feed: ChatFeed
    let host: Computer
    let terminal: Terminal
    /// All of the agent's own words are in sight. The feed keeps it.
    let whole: Bool
    let toggle: () -> Void
    @Environment(\.chatLights) private var lights

    var body: some View {
        let words = failed.words(item, now: host.clock() ?? UInt64(Date.now.timeIntervalSince1970))
        let offers = feed.offers(of: item, on: host, in: terminal)
        VStack(alignment: .leading, spacing: 8) {
            VStack(alignment: .leading, spacing: 4) {
                Text(AttributedString(words).lit(lights)).chatFont(size: ChatType.line)
                    .foregroundStyle(ChatNote.ink(item))
                    .modifier(ChatMarkable(path: [0], words: words))
                if let more = ChatNote.more(item) {
                    ChatFailedWords(words: more, open: whole, toggle: toggle)
                        .accessibilityIdentifier("note-own-" + item.id)
                }
            }
            if !offers.isEmpty {
                // In a row where they fit, else one under the other.
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: Measure.margin) { buttons(offers) }
                    VStack(alignment: .leading, spacing: 2) { buttons(offers) }
                }
                .disabled(feed.answering.contains(item.id))
            }
            if let says = feed.signsSay(of: item.id) {
                Text(verbatim: says).chatFont(size: ChatType.line).foregroundStyle(Ink.secondary)
                    .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("note-signs-" + item.id)
            }
        }
    }

    /// What helps most in a capsule, the others in words beside it.
    private func buttons(_ offers: [(id: String, name: String)]) -> some View {
        ForEach(Array(offers.enumerated()), id: \.element.id) { at, action in
            let press = { feed.act(action.id, under: item) }
            Group {
                if at == 0 {
                    Button(action.name, action: press).buttonStyle(PlainAnswer())
                } else {
                    Button(action: press) {
                        Text(verbatim: action.name).frame(minHeight: 32).contentShape(.rect.inset(by: -6))
                    }
                    .buttonStyle(.plain)
                }
            }
            .chatFont(size: ChatType.line, weight: .medium).fixedSize()
            .disabled(!feed.takes(action.id))
            .accessibilityIdentifier("note-action-" + action.id)
        }
    }
}

/// What the agent itself said of its failure: two lines, for most of it is a number and an
/// address, and all of it at a press.
private struct ChatFailedWords: View {
    let words: String
    let open: Bool
    let toggle: () -> Void
    /// How tall two lines of it are, and all.
    @State private var short: CGFloat = 0
    @State private var tall: CGFloat = 0

    var body: some View {
        if open || tall > short + 1 {
            Button(action: toggle) {
                HStack(alignment: .firstTextBaseline, spacing: ChatType.gap) {
                    shown
                    WaySign(name: "chevron.down").rotationEffect(.degrees(open ? 180 : 0))
                }
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityValue(open ? Text("Expanded") : Text("Collapsed"))
        } else {
            shown
        }
    }

    private var text: some View {
        Text(verbatim: words).chatFont(size: ChatType.line).foregroundStyle(Ink.secondary)
            .fixedSize(horizontal: false, vertical: true)
    }

    private var shown: some View {
        text.lineLimit(open ? nil : 2)
            .onGeometryChange(for: CGFloat.self) {
                $0.size.height
            } action: {
                if !open { short = $0 }
            }
            .background(alignment: .top) {
                text.hidden()
                    .onGeometryChange(for: CGFloat.self) {
                        $0.size.height
                    } action: {
                        tall = $0
                    }
            }
            .modifier(ChatMarkable(path: [1], words: words))
    }
}
