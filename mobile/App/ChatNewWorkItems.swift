import MoonshipBridge
import SwiftUI

/// What else the words of a message are good for: other work that begins with them, and, of one's own, a link that fills
/// the page of new work with them.
struct ChatNewWorkItems: View {
    let item: ChatItem
    let feed: ChatFeed
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet

    private var words: String { item.kind == "user" ? item.text : item.copied }

    var body: some View {
        if !words.isEmpty {
            Button("New Work with This…", systemImage: "square.and.pencil") { fleet.startWork(quoting: words, from: terminal) }
                .accessibilityIdentifier("chat-new-work-with")
        }
        if let link { StartLinkCopy(link: link) }
    }

    /// With its agent, its model and the name of its project, and never where that is.
    private var link: StartLink? {
        guard item.kind == "user", ChatAsk.words(words) != nil, words.count <= StartLink.longest, let host = terminal.host else { return nil }
        let row = host.projects.row(for: terminal.id).flatMap { $0.workspace == nil ? nil : $0 }
        return StartLink(
            words: words, agent: feed.hello.map { ChatStart.agent($0.agent) }?.nilIfEmpty,
            model: ChatStart.option(feed.state, "model")?["value"]?.string?.nilIfEmpty, project: row.map(host.projects.projectName))
    }
}

/// Copies a link that begins the same work anew, for oneself or for somebody else.
struct StartLinkCopy: View {
    let link: StartLink

    var body: some View {
        Button("Copy as a Link", systemImage: "link") { UIPasteboard.general.string = link.url }
            .accessibilityIdentifier("start-link-copy")
    }
}

extension StartNow {
    /// What stands on the page of new work, as a link that fills it with the same; nil where there are no words, or more
    /// than a link takes.
    var link: StartLink? {
        guard turning == nil, ChatAsk.words(draft.words) != nil, draft.words.count <= StartLink.longest else { return nil }
        let name = goals.kind == .project ? source.flatMap { computer?.projects.projectName(for: $0) } : nil
        return StartLink(words: draft.words, agent: (profile?.agent ?? agent).nilIfEmpty, model: draft.model?.id, project: name)
    }
}
