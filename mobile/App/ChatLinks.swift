import MoonshipBridge
import MoonshipLink
import SwiftUI

/// The file a link in an answer leads to, and the line it names: by its path
/// or its address, `file:///w/render.rs#L42`. None for what is no file, as a
/// page. The rule is the window's, `linked` in app/talk/view.rs.
struct ChatLink: Equatable {
    let path: String
    let line: Int?

    /// A path as a step of the work names it, whatever it reads like.
    init(path: String, line: Int? = nil) { (self.path, self.line) = (path, line) }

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

    /// Its whole path, or that from the home folder. `folder`: where the conversation is.
    func whole(from folder: String) -> String {
        path.hasPrefix("/") || path.hasPrefix(Self.home) ? path : FolderPath.straight(FolderPath.join(folder, path))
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
        guard let file = ChatLink(code), file.line != nil || ChatLink.ends(file.path), holds(file) else { return nil }
        return file
    }

    /// Whether a press can open it: it is in one of the folders.
    func holds(_ file: ChatLink) -> Bool { folders.contains { file.inside($0, from: from) != nil } }
}

extension CodeFiles {
    /// Those that a conversation's answers can name.
    @MainActor init(of feed: ChatFeed, in terminal: Terminal, on host: Computer) {
        let row = host.projects.row(for: terminal.id)?.workspace
        let folders = host.repositories(of: terminal).filter { !$0.isMissing }.map(\.folder)
        self.init(from: terminal.folder(of: feed), folders: folders + [row?.folder ?? terminal.facts.folder])
    }
}

extension EnvironmentValues {
    /// What stands as code and names a file here can be pressed. Nothing can
    /// where this is none: there is no project to look in, or a press there is
    /// for something else.
    @Entry var codeFiles: CodeFiles?
}

extension Computer {
    /// Of several repositories of the project the inner one that holds a file
    /// a conversation names, with the file's path there. `folder`: where the
    /// conversation is.
    private func repository(
        holding file: ChatLink, from folder: String, of terminal: Terminal
    ) -> (one: ProjectRepository, path: String)? {
        repositories(of: terminal).filter { !$0.isMissing }
            .compactMap { one in file.inside(one.folder, from: folder).map { (one, $0) } }
            .max { $0.0.folder.utf8.count < $1.0.folder.utf8.count }
    }

    /// The page with all that a step of a conversation changed: that of its
    /// file, and Changes where it went over several. `folder`: where the
    /// conversation is.
    func changes(by step: ChatItem, from folder: String, in terminal: Terminal) -> WorkRoute {
        let files = ChatChange.lines(step["diff"]?.string ?? "").count { $0.kind == .file || $0.kind == .gone }
        guard files < 2, let path = step["what"]?.string?.split(whereSeparator: \.isNewline).first.map(String.init)
        else { return WorkRoute(.changes, terminal, on: self) }
        return changes(of: ChatLink(path: path), from: folder, in: terminal)
    }

    /// Those of one file that a conversation names.
    func changes(of file: ChatLink, from folder: String, in terminal: Terminal) -> WorkRoute {
        if let (one, path) = repository(holding: file, from: folder, of: terminal) {
            return WorkRoute(.diff(path, of: nil), terminal, on: self, in: one.id.key)
        }
        let own = file.inside(terminal.workspaceFolder, from: folder)
        return WorkRoute(.diff(own ?? file.path, of: nil), terminal, on: self)
    }

    /// The files among which a conversation names one: those of the inner
    /// repository that holds it, else of the workspace's own folder, wherever
    /// the terminal is by now. In that very folder they are the terminal's.
    private func files(
        with file: ChatLink, from folder: String, for terminal: Terminal, over bridge: Bridge
    ) async throws -> ProjectFiles {
        let row = projects.catalog?.holdsRepositories == true ? projects.row(for: terminal.id)?.workspace : nil
        let place =
            repository(holding: file, from: folder, of: terminal).map { (id: $0.one.id, folder: $0.one.folder) }
            ?? row.flatMap { file.inside($0.folder, from: folder) == nil ? nil : (id: $0.id, folder: $0.folder) }
        guard let place, !SourceFile.same(place.folder, terminal.facts.folder) else {
            return try await bridge.projectFiles(terminal: terminal.id, in: terminal.facts.folder)
        }
        return try await bridge.projectFiles(of: place.id)
    }

    /// Opens the file a link in an answer leads to as a tab of its own, at its
    /// line. `folder`: where the conversation is.
    func open(_ link: ChatLink, from folder: String, in terminal: Terminal) async throws {
        guard has(terminal), let bridge else { throw ProjectFileIssue.offline }
        let files = try await files(with: link, from: folder, for: terminal, over: bridge)
        try check(files, of: terminal)
        guard let path = link.inside(files.root, from: folder) else { throw ChatLinkElsewhere() }
        let file: ProjectDraft
        do {
            file = try await read(path, in: files, of: terminal)
        } catch ProjectFileIssue.changed where !files.contains(path) {
            throw ChatLinkElsewhere()
        } catch let issue as ProjectFileIssue where issue == .unsupported || issue == .large {
            throw ChatLinkToSee(path: FolderPath.join(files.root, path))
        }
        try check(files, of: terminal)
        if let line = link.line { file.go(to: line) }
        showDocument(file, in: terminal)
    }
}

/// A file that is not in the project: it is looked at, and not changed.
struct ChatLinkElsewhere: Error {}

/// A file that is no text to change here, as a PDF: it is looked at.
struct ChatLinkToSee: Error { let path: String }

extension Terminal {
    /// Where the agent of a conversation works, and names files from: this
    /// folder, where it does not tell.
    func folder(of feed: ChatFeed) -> String {
        feed.hello.map(\.folder).flatMap { $0.isEmpty ? nil : $0 } ?? facts.folder
    }

    /// A file or a folder of the computer as the agent here finds it:
    /// "../server/src/lib.rs" from the repository that it works in, which can
    /// be another one than the first. One that works in none of the project's
    /// folders is told the whole path.
    func near(_ whole: String) -> String {
        let at = showsChatView ? folder(of: chatFeed()) : facts.folder
        guard !at.isEmpty else { return whole }
        let folders = ((host?.repositories(of: self).map(\.folder) ?? []) + [workspaceFolder]).filter { !$0.isEmpty }
        func around(_ path: String) -> String? {
            folders.filter { FolderPath.holds($0, path) }.max { $0.utf8.count < $1.utf8.count }
        }
        guard let root = around(whole) else { return FolderPath.from(at, whole) ?? whole }
        guard let home = around(at) else { return whole }
        let way = [Joins.way(to: root, from: home), FolderPath.from(root, whole) ?? ""].filter { !$0.isEmpty }
        return way.isEmpty ? whole : way.joined(separator: "/")
    }
}

/// Tells an answer which files can be named in it. By itself: what is told of
/// projects draws nothing of the chat anew but where these change.
private struct ChatCodeFiles: ViewModifier {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed

    func body(content: Content) -> some View {
        content.environment(\.codeFiles, CodeFiles(of: feed, in: terminal, on: host))
    }
}

/// What the links in a chat do: a file opens beside it, or is brought here to
/// be looked at where it is no text or outside the project, and any other does
/// what a Terminal's does.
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
            .modifier(ChatFetchedShown(files: feed.fetched, host: host))
            .environment(
                \.openURL,
                OpenURLAction { url in open(url) }
            )
            .onChange(of: feed.linkChosen) { if let chosen = $1 { _ = open(chosen.url) } }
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

    private func open(_ url: URL) -> OpenURLAction.Result {
        guard let link = ChatLink(url: url) else {
            return fleet.press(url, on: host, in: terminal) ? .handled : .discarded
        }
        opening?.cancel()
        opening = Task {
            do {
                let folder = terminal.folder(of: feed)
                do {
                    try await host.open(link, from: folder, in: terminal)
                } catch let to as ChatLinkToSee {
                    try await feed.fetched.open(to.path)
                } catch is ChatLinkElsewhere {
                    try await feed.fetched.open(link.whole(from: folder))
                }
            } catch ChatFailure.refused(let why) {
                if !Task.isCancelled { refused = why }
            } catch {
                if !Task.isCancelled { refused = ProjectCopy.message(error) }
            }
        }
        return .handled
    }
}
