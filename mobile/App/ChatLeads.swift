import MoonshipBridge
import SwiftUI

// What in a chat leads elsewhere: a message of a scheduled task to that task, the note over a fork to the conversation
// it came from, and a step in the browser to its page.

/// What a scheduled task sent: one line with its name, which opens to what it says.
struct ChatTaskLine: View {
    let item: ChatItem
    let host: Computer
    let open: Bool
    let turn: () -> Void
    @Environment(Fleet.self) private var fleet
    @ChatMetric private var mark = ChatType.mark

    static func shows(_ item: ChatItem) -> Bool {
        item.kind == "user" && item["task"]?["name"]?.string != nil && !["failed", "unsure", "waiting", "sending"].contains(item.state ?? "")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Button(action: turn) {
                HStack(spacing: ChatType.gap) {
                    Image(systemName: "clock").chatFont(size: 14).foregroundStyle(Ink.secondary).frame(width: mark)
                        .accessibilityHidden(true)
                    Text(verbatim: ChatWords.shared.sender(item.sender ?? "")).chatFont(size: ChatType.line, weight: .medium)
                        .foregroundStyle(Ink.secondary).lineLimit(1)
                    Image(systemName: "chevron.forward").chatFont(size: 11, weight: .semibold).foregroundStyle(Ink.tertiary)
                        .rotationEffect(.degrees(open ? 90 : 0)).accessibilityHidden(true)
                }
                .frame(minHeight: ChatType.row).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityValue(open ? Text(String(localized: "fold.open", defaultValue: "Open")) : Text("Folded"))
            .accessibilityIdentifier("chat-task-" + item.id)
            if open {
                Text(verbatim: ChatVisible.text(item.text)).chatFont(size: ChatType.line).foregroundStyle(Ink.secondary)
                    .modifier(ChatMarkable(path: [0], words: ChatVisible.text(item.text)))
                    .fixedSize(horizontal: false, vertical: true).padding(.leading, mark + ChatType.gap)
                    .accessibilityIdentifier("chat-task-words")
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .contextMenu {
            if let id = item["task"]?["id"]?.string, !id.isEmpty {
                Button("Open Task", systemImage: "clock") { fleet.openTask(id, on: host) }
                    .accessibilityIdentifier("chat-task-open")
            }
            Button("Copy", systemImage: "doc.on.doc") { UIPasteboard.general.string = item.text }
        }
    }
}

/// Under the note that says where a conversation came from: that one by its name, a press away.
struct ChatCameFrom: View {
    let item: ChatItem
    let feed: ChatFeed
    let host: Computer
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet

    static func name(_ item: ChatItem) -> String? {
        guard item.kind == "note", item["of"]?.string == "from", item["chat"]?.string != nil else { return nil }
        return item["name"]?.string.map(ReviewSource.visible)?.nilIfEmpty ?? String(localized: "Go to That Conversation")
    }

    var body: some View {
        if let name = Self.name(item), feed.state?.can.contains("kin") == true {
            Button {
                Task {
                    await feed.family.read(feed, again: true)
                    if let from = feed.family.from { return feed.go(to: from, from: terminal, on: host, in: fleet) }
                    feed.problemWithSend = String(localized: "That conversation is no longer there.")
                }
            } label: {
                HStack(spacing: 5) {
                    Text(verbatim: name).lineLimit(1)
                    Image(systemName: "chevron.forward").chatFont(size: 11, weight: .semibold).accessibilityHidden(true)
                }
                .chatFont(size: ChatType.line, weight: .medium).foregroundStyle(Brand.blue)
                .frame(minHeight: 32).contentShape(.rect)
            }
            .buttonStyle(.plain).disabled(!feed.ready).accessibilityIdentifier("chat-came-from")
        }
    }
}

/// Brings the page that a step worked on to the front of its computer's browser, on this phone.
struct ChatStepPage: View {
    let step: ChatItem
    let feed: ChatFeed
    let host: Computer
    @Environment(Fleet.self) private var fleet

    /// The address of the page a step worked on, as the `open` of that page has it.
    static func address(_ step: ChatItem, in items: [ChatItem]) -> URL? {
        guard step.kind == "step", step["verb"]?.string == "run", let command = BrowserCommand(step) else { return nil }
        if let address = command.address { return address }
        guard let page = command.page else { return nil }
        let before = items.firstIndex { $0.id == step.id } ?? items.count
        return items[..<before].reversed().lazy.compactMap(BrowserCommand.init).first { $0.page == page && $0.address != nil }?.address
    }

    var body: some View {
        if let address = Self.address(step, in: feed.items) {
            Button {
                host.browser.open(address)
                fleet.panel = .browser(host.id)
            } label: {
                Label {
                    Text("Show \(address.host() ?? address.absoluteString)").lineLimit(1)
                } icon: {
                    Image(systemName: "globe")
                }
                .chatFont(size: ChatType.line, weight: .medium).foregroundStyle(Brand.blue).frame(minHeight: 36).contentShape(.rect)
            }
            .buttonStyle(.plain).accessibilityIdentifier("chat-step-page-" + step.id)
        }
    }
}
