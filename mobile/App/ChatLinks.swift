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
        let whole = address || place.hasPrefix(Self.home) || place.hasPrefix("/") && !place.hasPrefix("//")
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

    /// A path from the chat's folder: a name with an ending, and nothing a
    /// page or a part of one would have. One of another repository of the
    /// project leads out of that folder first, `../server/render.rs`.
    private static func reads(_ path: String) -> Bool {
        var inside = path[...]
        while inside.hasPrefix("../") { inside = inside.dropFirst(3) }
        return !path.hasPrefix("/") && !inside.contains("..") && ends(path)
            && path.allSatisfy { $0.isLetter || $0.isNumber || "/._-+@".contains($0) }
    }

    /// Whether the last name of a path has an ending, as most files' have and
    /// few folders'.
    static func ends(_ path: String) -> Bool {
        guard let name = path.split(separator: "/").last, let dot = name.lastIndex(of: "."), dot != name.startIndex
        else { return false }
        let ending = name[name.index(after: dot)...]
        return (1...8).contains(ending.count) && ending.allSatisfy { $0.isASCII && ($0.isLetter || $0.isNumber) }
    }

    private static let scheme = "moonship-file"
    private static let home = "~/"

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

    /// Its place in a project, when it is in it. `folder`: where the
    /// conversation is.
    func inside(_ root: String, from folder: String) -> String? {
        guard !path.hasPrefix(Self.home) else { return FolderPath.from(FolderPath.short(root), path) }
        return FolderPath.from(
            root, FolderPath.straight(path.hasPrefix("/") ? path : FolderPath.join(folder, path)))
    }
}

/// What stands as code in an answer names a file where it reads as one, by its
/// ending or a line behind it, and is in one of the project's `folders`: an
/// address, a command and a folder stay words. `from`: where the conversation is.
struct CodeFiles: Equatable {
    let from: String
    let folders: [String]

    func file(_ code: String) -> ChatLink? {
        guard let file = ChatLink(code), file.line != nil || ChatLink.ends(file.path),
            folders.contains(where: { file.inside($0, from: from) != nil })
        else { return nil }
        return file
    }
}

extension EnvironmentValues {
    /// What stands as code and names a file here can be pressed. Nothing can
    /// where this is none: there is no project to look in, or a press there is
    /// for something else.
    @Entry var codeFiles: CodeFiles?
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
        let file: ProjectDraft
        do {
            file = try await read(path, in: files, of: terminal)
        } catch ProjectFileIssue.changed where !files.contains(path) {
            throw ChatLinkElsewhere()
        }
        try check(files, of: terminal)
        if let line = link.line { file.go(to: line) }
        showDocument(file, in: terminal)
    }
}

/// A file that is not in the project: the app shows no other.
struct ChatLinkElsewhere: LocalizedError {
    var errorDescription: String? { String(localized: "This file is not in the project.") }
}

extension Terminal {
    /// Where the agent of a conversation works, and names files from: this
    /// folder, where it does not tell.
    func folder(of feed: ChatFeed) -> String {
        feed.hello.map(\.folder).flatMap { $0.isEmpty ? nil : $0 } ?? facts.folder
    }
}

/// Tells an answer which files can be named in it. By itself: what is told of
/// projects draws nothing of the chat anew but where these change.
private struct ChatCodeFiles: ViewModifier {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed

    func body(content: Content) -> some View {
        let row = host.projects.row(for: terminal.id)?.workspace
        let folders = host.repositories(of: terminal).filter { !$0.isMissing }.map(\.folder)
        content.environment(
            \.codeFiles,
            CodeFiles(from: terminal.folder(of: feed), folders: folders + [row?.folder ?? terminal.facts.folder]))
    }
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
            .modifier(ChatCodeFiles(host: host, terminal: terminal, feed: feed))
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
                            try await host.open(link, from: terminal.folder(of: feed), in: terminal)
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
