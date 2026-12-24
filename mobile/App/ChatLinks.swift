import MoonshipBridge
import MoonshipLink
import SwiftUI

/// The file a link in an answer leads to, and the line it names: by its path
/// or its address, `file:///w/render.rs#L42`. None for what is no file, as a
/// page. The rule is the window's, `linked` in app/talk/view.rs.
struct ChatLink: Equatable {
    let path: String
    let line: Int?

    init?(_ target: String) {
        var place = target[...]
        var line: Int?
        if let mark = target.range(of: "#L", options: .backwards) {
            place = target[..<mark.lowerBound]
            line = Int(target[mark.upperBound...].prefix { $0.isASCII && $0.isNumber })
        }
        let address = place.hasPrefix("file:///")
        let whole = address || place.hasPrefix("/") && !place.hasPrefix("//")
        let plain = address ? place.dropFirst("file://".count).removingPercentEncoding ?? String(place) : String(place)
        let (path, said) = Self.numbered(plain[...])
        guard whole ? !path.split(separator: "/").contains("..") : Self.reads(path) else { return nil }
        self.path = !whole && path.hasPrefix("./") ? String(path.dropFirst(2)) : path
        self.line = (line ?? said).map { max(1, $0) }
    }

    /// `render.rs:42` and `render.rs:42:7` name a line.
    private static func numbered(_ text: Substring) -> (path: String, line: Int?) {
        func one(_ text: Substring) -> (Substring, Int)? {
            guard let colon = text.lastIndex(of: ":") else { return nil }
            let number = text[text.index(after: colon)...]
            guard !number.isEmpty, number.allSatisfy({ $0.isASCII && $0.isNumber }), let line = Int(number) else { return nil }
            return (text[..<colon], line)
        }
        guard let (rest, column) = one(text) else { return (String(text), nil) }
        guard let (path, line) = one(rest) else { return (String(rest), column) }
        return (String(path), line)
    }

    /// A path in the chat's folder: a name with an ending, and nothing a
    /// page or a part of one would have.
    private static func reads(_ path: String) -> Bool {
        guard !path.hasPrefix("/"), !path.contains(".."), let name = path.split(separator: "/").last,
            let dot = name.lastIndex(of: "."), dot != name.startIndex
        else { return false }
        let ending = name[name.index(after: dot)...]
        return (1...8).contains(ending.count) && ending.allSatisfy { $0.isASCII && ($0.isLetter || $0.isNumber) }
            && path.allSatisfy { $0.isLetter || $0.isNumber || "/._-+@".contains($0) }
    }

    private static let scheme = "moonship-file"

    /// As the link of words that the app opens itself.
    var url: URL? {
        var parts = URLComponents()
        parts.scheme = Self.scheme
        parts.queryItems = [URLQueryItem(name: "path", value: path)]
        if let line { parts.queryItems?.append(URLQueryItem(name: "line", value: String(line))) }
        return parts.url
    }

    /// Where words lead to that are no file: a page, or a letter. Nothing
    /// else, as in the window: a link may lead to a program, which a press on
    /// what an agent or a stranger wrote should not run.
    static func outside(_ target: String) -> URL? {
        if let page = WebAddress(target) { return page.url }
        return URL(string: target).flatMap { $0.scheme?.lowercased() == "mailto" ? $0 : nil }
    }

    init?(url: URL) {
        guard url.scheme == Self.scheme,
            let items = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems,
            let path = items.first(where: { $0.name == "path" })?.value
        else { return nil }
        self.path = path
        line = items.first { $0.name == "line" }?.value.flatMap(Int.init)
    }

    /// Its place in a project, when it is in it.
    func inside(_ root: String, from folder: String) -> String? {
        let whole = path.hasPrefix("/") ? path : folder + "/" + path
        let root = root.hasSuffix("/") ? root : root + "/"
        guard whole.utf8.starts(with: root.utf8), whole.utf8.count > root.utf8.count else { return nil }
        return String(whole.utf8.dropFirst(root.utf8.count))
    }
}

extension Computer {
    /// Opens the file a link in an answer leads to as a tab of its own, at its
    /// line. `folder`: where the conversation is.
    func open(_ link: ChatLink, from folder: String, in terminal: Terminal) async throws {
        guard has(terminal), let bridge else { throw ProjectFileIssue.offline }
        // Of several repositories of the project it is in the inner one.
        let around = repositories(of: terminal).filter { !$0.isMissing && link.inside($0.folder, from: folder) != nil }
            .max { $0.folder.utf8.count < $1.folder.utf8.count }
        var files = try await bridge.projectFiles(terminal: terminal.id, in: terminal.facts.folder)
        if let around, !SourceFile.same(around.folder, files.root) {
            files = try await bridge.projectFiles(of: around.id)
        }
        try check(files, of: terminal)
        guard let path = link.inside(files.root, from: folder) else { throw ChatLinkElsewhere() }
        let file = try await read(path, in: files, of: terminal)
        try check(files, of: terminal)
        if let line = link.line { file.go(to: line) }
        showDocument(file, in: terminal)
    }
}

/// A file that is not in the project: the app shows no other.
struct ChatLinkElsewhere: LocalizedError {
    var errorDescription: String? { String(localized: "This file is not in the project.") }
}

/// What the links in a chat do: a file opens beside it; a page is asked
/// about where it opens, as a terminal's links are.
struct ChatLinks: ViewModifier {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    @State private var opening: Task<Void, Never>?
    @State private var refused: String?
    @Environment(Fleet.self) private var fleet

    func body(content: Content) -> some View {
        content
            .environment(
                \.openURL,
                OpenURLAction { url in
                    guard let link = ChatLink(url: url) else {
                        if let page = WebInvitation(url, host: host, terminal: terminal) {
                            fleet.link = page
                            return .handled
                        }
                        return ChatLink.outside(url.absoluteString) == nil ? .discarded : .systemAction
                    }
                    opening?.cancel()
                    opening = Task {
                        do {
                            try await host.open(link, from: feed.session.hello?.folder ?? terminal.facts.folder, in: terminal)
                        } catch {
                            if !Task.isCancelled { refused = ProjectCopy.message(error) }
                        }
                    }
                    return .handled
                }
            )
            .alert(
                "The file was not opened",
                isPresented: Binding(get: { refused != nil }, set: { if !$0 { refused = nil } })
            ) {
                Button("OK", role: .cancel) {}
            } message: {
                Text(verbatim: refused ?? "")
            }
            .onDisappear { opening?.cancel() }
    }
}
