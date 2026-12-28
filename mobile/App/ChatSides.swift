import MoonshipBridge
import SwiftUI

// The conversations that began in a chat: the side questions that are open as a line of capsules over its field, and
// all of them on About.

/// What its computer told of them, once for each time something of them changed.
@MainActor @Observable final class ChatFamily {
    private(set) var from: ChatKin?
    private(set) var came = [ChatKin]()
    /// Something is told of them.
    private(set) var told = false
    @ObservationIgnored private var revision: Int?
    @ObservationIgnored private var asks = false

    func read(_ feed: ChatFeed, again: Bool = false) async {
        let now = feed.state?.cameRevision
        guard feed.ready, feed.state?.can.contains("kin") == true, !asks, again || !told || now != revision else { return }
        asks = true
        defer { asks = false }
        guard let answer = try? await feed.session.request(["do": "kin"]) else { return }
        (from, came) = (ChatKin(answer["from"]), (answer["came"]?.array ?? []).compactMap(ChatKin.init))
        (revision, told) = (now, true)
    }

    /// The side questions that are open here now.
    func sides(on host: Computer) -> [ChatKin] {
        came.filter { $0.way == "side" && !$0.ended && $0.terminal.map { host.terminals[$0] != nil } == true }
    }

    /// The first words of a side question, whose name says beside them that it is one.
    static func words(_ kin: ChatKin) -> String {
        let name = ReviewSource.visible(kin.name)
        let words = name.hasPrefix("Side: ") ? String(name.dropFirst("Side: ".count)) : name
        return words.isEmpty || words == "Side question" ? String(localized: "Side question") : words
    }
}

struct ChatSideStrip: View {
    let host: Computer
    let feed: ChatFeed
    @Environment(Fleet.self) private var fleet

    private struct Asked: Equatable { let ready: Bool, revision: Int? }

    var body: some View {
        let sides = (feed.state?.came("side") ?? 0) > 0 ? feed.family.sides(on: host) : []
        Group {
            if !sides.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) { ForEach(sides) { capsule($0) } }
                }
                .scrollClipDisabled()
                .accessibilityElement(children: .contain).accessibilityLabel(Text("Side Questions"))
                .accessibilityIdentifier("chat-sides")
            } else {
                Color.clear.frame(height: 0)
            }
        }
        .task(id: Asked(ready: feed.ready, revision: feed.state?.cameRevision)) {
            if feed.state?.cameRevision != nil { await feed.family.read(feed) }
        }
    }

    private func capsule(_ kin: ChatKin) -> some View {
        let id = kin.terminal ?? 0
        let state = ListComputer.state(host.facts[id], unseen: host.layout.unseen)
        return HStack(spacing: 2) {
            Button { fleet.select(host, id) } label: {
                HStack(spacing: 6) {
                    if state == .waiting || state == .done || state == .working {
                        Circle().fill(state == .waiting ? Ink.waiting : state == .done ? Ink.added : Ink.working)
                            .frame(width: 6, height: 6)
                    }
                    Text(verbatim: ChatFamily.words(kin)).font(.footnote.weight(.medium)).lineLimit(1)
                        .frame(maxWidth: 180, alignment: .leading).fixedSize(horizontal: true, vertical: false)
                }
                .padding(.leading, 12).frame(minHeight: 36).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityValue(Text(verbatim: state.spoken ?? ""))
            .accessibilityIdentifier("chat-side-\(id)")
            Button { fleet.closeTab(host, id: id, file: false) } label: {
                Image(systemName: "xmark").font(.caption2.weight(.bold)).foregroundStyle(Ink.secondary)
                    .frame(width: 32, height: 36).contentShape(.rect)
            }
            .buttonStyle(.plain).accessibilityLabel(Text("Close")).accessibilityIdentifier("chat-side-close-\(id)")
        }
        .background(Plane.raised, in: .capsule)
    }
}

extension ChatFeed {
    /// A question beside the conversation, which knows it up to here and leaves nothing in it. `words`: its first
    /// message. Why none can begin, or nil.
    func openSide(_ words: String, on host: Computer, in terminal: Terminal) -> String? {
        if isSide { return String(localized: "A side question cannot begin another one.") }
        guard let at = lastWholeTurn, let start = goOnWords(host: host, terminal: terminal, at: at, way: "side")
        else { return String(localized: "Available after the first answer.") }
        host.openAgent(words: start) { opened in
            guard let first = ChatAsk.words(words) else { return }
            let side = opened.chatFeed()
            if let chat = opened.conversation {
                side.send(first, after: false, chat: chat)
            } else {
                // Its chat is not told yet: the words wait in its field.
                side.write(first)
            }
        }
        return nil
    }
}

/// Where a conversation came from and what began in it, as About lists them: open, it is gone to; ended, it opens again.
struct ChatFamilyRows: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    let kin: [ChatKin]
    /// They began here, so that what was said there can be brought back.
    let brings: Bool
    @Environment(Fleet.self) private var fleet
    @State private var fetches: String?

    static func way(_ way: String) -> String {
        switch way {
        case "side": String(localized: "Side question")
        case "continue": String(localized: "Continued with another agent")
        case "own": String(localized: "Fork in a workspace of its own")
        default: String(localized: "Fork")
        }
    }

    private func stand(_ one: ChatKin) -> String {
        if let id = one.terminal, !one.ended, host.terminals[id] != nil {
            return ListComputer.state(host.facts[id], unseen: host.layout.unseen).spoken ?? String(localized: "Open")
        }
        return one.gone ? String(localized: "No longer there") : String(localized: "Closed")
    }

    var body: some View {
        ForEach(kin) { one in
            HStack(spacing: 10) {
                Button { go(one) } label: {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(verbatim: one.way == "side" ? ChatFamily.words(one) : ReviewSource.visible(one.name.nilIfEmpty ?? one.agent))
                            .lineLimit(2)
                        Text(verbatim: Self.way(one.way) + " · " + stand(one)).font(.footnote).foregroundStyle(Ink.secondary)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
                }
                .buttonStyle(.plain)
                if brings, !one.gone, feed.state?.can.contains("brief") == true {
                    Button("Bring Back") { bring(one) }
                        .buttonStyle(.plain).foregroundStyle(Brand.blue).frame(minHeight: Measure.target)
                        .disabled(fetches != nil || !feed.ready)
                        .accessibilityIdentifier("chat-kin-bring-" + one.chat)
                }
            }
            .accessibilityElement(children: .contain).accessibilityIdentifier("chat-kin-" + one.chat)
        }
    }

    private func go(_ one: ChatKin) { feed.go(to: one, from: terminal, on: host, in: fleet) }

    private func bring(_ one: ChatKin) {
        fetches = one.chat
        Task {
            await feed.bringBack(of: one)
            fetches = nil
            fleet.closePages()
        }
    }
}

extension ChatFeed {
    /// To a conversation of its family: the Terminal that has it, else it opens again.
    func go(to one: ChatKin, from terminal: Terminal, on host: Computer, in fleet: Fleet) {
        if let id = one.terminal, !one.ended, host.terminals[id] != nil { return fleet.select(host, id) }
        guard !one.gone, let session = one.session else {
            problemWithSend = String(localized: "That conversation is no longer there.")
            return fleet.closePages()
        }
        fleet.open(session, agent: one.agent, of: self, in: terminal, on: host)
    }

    /// What was said in one that began here comes into this field, for the person to send or not.
    func bringBack(of one: ChatKin) async {
        problemWithSend = nil
        do {
            let answer = try await session.request(["do": "brief", "since": true, "of": one.chat], again: false)
            guard let words = ChatAsk.words(answer["text"]?.string) else { return }
            let name = answer["name"]?.string?.nilIfEmpty ?? ChatFamily.words(one)
            let quote = ChatValue.object(["from": .string(name), "text": .string(words)])
            if !extras.quotes.contains(quote) { extras.quotes.append(quote) }
            typed()
            goesOn = true
        } catch ChatFailure.refused(let why) {
            problemWithSend = why
        } catch {}
    }
}
