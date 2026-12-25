import MoonshipBridge
import SwiftUI
import UniformTypeIdentifiers

/// One row of Files: a folder or a file of the computer, by its whole path.
/// Names there can differ in how their accents are written alone, so a row
/// is told apart by the bytes of its path.
struct FolderRow: Identifiable, Hashable, Sendable {
    enum Kind: Hashable, Sendable { case folder, file, link }
    let id: Data
    let path: String
    let name: String
    let kind: Kind
    var size: UInt64?
    var date: Date?
    /// Where it is, for one found elsewhere than in the folder in view.
    var place: String?
    /// As its folder listed it, which a download is held to.
    private(set) var listed: RemoteFile?

    var isHidden: Bool { name.hasPrefix(".") }

    init(path: String, kind: Kind, size: UInt64? = nil, date: Date? = nil, place: String? = nil) {
        id = Data(path.utf8)
        self.path = path
        name = (path as NSString).lastPathComponent
        self.kind = kind
        self.size = size
        self.date = date
        self.place = place
    }

    init(_ file: RemoteFile) {
        self.init(
            path: file.path, kind: file.isDirectory ? .folder : file.isLink ? .link : .file, size: file.size,
            date: file.modified)
        listed = file
    }

    /// What the system calls files of this name. Some source code has the
    /// ending of a film or of a sound.
    private var type: UTType? {
        let ending = (name as NSString).pathExtension.lowercased()
        return ["ts", "mts", "exs"].contains(ending) ? .sourceCode : UTType(filenameExtension: ending)
    }

    /// Never text to change here, whatever its size: it is looked at.
    var isPicture: Bool {
        guard kind == .file, let type else { return false }
        return [.image, .audiovisualContent, .pdf, .archive].contains { type.conforms(to: $0) }
            && !type.conforms(to: .text)
    }

    var symbol: String {
        switch kind {
        case .folder: return "folder"
        case .link: return "link"
        case .file:
            guard let type else { return "doc.text" }
            if type.conforms(to: .text) { return "doc.text" }
            if type.conforms(to: .image) { return "photo" }
            if type.conforms(to: .audio) { return "waveform" }
            if type.conforms(to: .audiovisualContent) { return "film" }
            if type.conforms(to: .pdf) { return "doc.richtext" }
            if type.conforms(to: .archive) { return "doc.zipper" }
            return "doc.text"
        }
    }

    /// "1.2 KB · 3 days", "src/list".
    func detail(now: Date = .now) -> String {
        if let place { return place }
        guard kind != .folder else { return "" }
        return [size.map(FileWords.size), date.map { FileWords.age($0, now: now) }].compactMap { $0 }
            .joined(separator: " · ")
    }
}

/// A file's size and age as its row says them.
enum FileWords {
    /// "212 B", "1.2 KB", "48 KB", "1.2 MB".
    static func size(_ bytes: some BinaryInteger) -> String {
        var value = Double(bytes)
        guard value >= 1000 else { return "\(bytes) B" }
        var units = ["KB", "MB", "GB", "TB"][...]
        value /= 1000
        while value >= 999.5, units.count > 1 {
            value /= 1000
            units.removeFirst()
        }
        return value.formatted(.number.precision(.fractionLength(0...(value < 9.95 ? 1 : 0)))) + " " + units[units.startIndex]
    }

    /// A name short enough to be told in a sentence: its ending tells most.
    static func short(_ name: String) -> String {
        name.count > 26 ? name.prefix(12) + "…" + name.suffix(13) : name
    }

    /// "now", "2m", "5h", then in whole words: "3 days", "2 weeks", "2 months".
    static func age(_ date: Date, now: Date = .now) -> String {
        // A clock a little ahead of this one's is not in the future.
        let seconds = max(0, now.timeIntervalSince(date))
        guard seconds.isFinite, seconds >= 86_400 else { return ConversationAge.words(seconds: Int(seconds)) }
        let words = DateComponentsFormatter()
        words.unitsStyle = .full
        words.maximumUnitCount = 1
        words.allowedUnits = seconds < 7 * 86_400 ? .day : seconds < 30 * 86_400 ? .weekOfMonth : [.month, .year]
        let age = words.string(from: seconds < 7 * 86_400 ? (seconds / 86_400).rounded(.down) * 86_400 : seconds) ?? ""
        // The system sets some units closer to their number than others.
        return age.split(whereSeparator: \.isWhitespace).joined(separator: " ")
    }
}

/// Folders as the computer names them, by whole paths.
enum FolderPath {
    static var homeName: String {
        String(localized: "files.home", defaultValue: "Home", comment: "The account's own folder on the computer")
    }

    static func name(_ path: String) -> String { path == "/" ? "/" : (path as NSString).lastPathComponent }

    /// Whether `path` is that folder, or lies in it.
    static func holds(_ folder: String, _ path: String) -> Bool {
        SourceFile.same(folder, path) || path.utf8.starts(with: (folder == "/" ? "/" : folder + "/").utf8)
    }

    /// A path in a folder, from that folder on.
    static func from(_ folder: String, _ path: String) -> String? {
        let start = folder.hasSuffix("/") ? folder : folder + "/"
        guard path.utf8.count > start.utf8.count, path.utf8.starts(with: start.utf8) else { return nil }
        return String(path.utf8.dropFirst(start.utf8.count))
    }

    static func join(_ folder: String, _ name: String) -> String {
        folder.hasSuffix("/") ? folder + name : folder + "/" + name
    }

    /// As its owner reads it, the home folder as `~`: "~/Developer/orbit".
    /// The device is not told that folder, so the usual places stand for it.
    static func short(_ path: String) -> String {
        let parts = path.split(separator: "/")
        let home = parts.first == "root" ? 1 : parts.count > 1 && ["Users", "home"].contains(parts[0]) ? 2 : 0
        guard path.hasPrefix("/"), home > 0 else { return path }
        return (["~"] + parts.dropFirst(home)).joined(separator: "/")
    }

    /// A whole path without the ".." in it, by its letters: a file of another
    /// repository is named from the folder the agent works in.
    static func straight(_ path: String) -> String {
        var way = [Substring]()
        for part in path.split(separator: "/") where part != "." {
            if part == ".." { _ = way.popLast() } else { way.append(part) }
        }
        return "/" + way.joined(separator: "/")
    }

    /// The folder and those over it, the nearest first: up to the home folder
    /// where it lies in it, else to the top.
    static func chain(_ path: String, home: String?) -> [String] {
        guard path.hasPrefix("/") else { return [path] }
        var path = path
        var chain = [path]
        let end = home.flatMap { holds($0, path) && !SourceFile.same($0, path) ? $0 : nil } ?? "/"
        while !SourceFile.same(path, end), path != "/" {
            path = (path as NSString).deletingLastPathComponent
            chain.append(path)
        }
        return chain
    }
}

/// A folder's files as they were last read.
@MainActor @Observable
final class FolderListing {
    enum Trouble: Equatable {
        /// The computer was not there to be asked.
        case offline
        /// More files than are read.
        case tooMany
        /// The folder is not there any more.
        case gone
        /// It is there, and this account may not look in it, as the computer
        /// says it.
        case closed(String)
    }

    let asked: String
    /// Its whole path, as soon as the computer told it.
    private(set) var path: String
    /// Nothing before it was first read.
    private(set) var rows: [FolderRow]?
    /// How many of them are hidden by their names.
    private(set) var hidden = 0
    private(set) var trouble: Trouble?
    /// Another one with each reading: what was found in the one before is old.
    private(set) var reading = UUID()
    var query = ""
    var searching = false
    /// The rows in sight, and the one at the top once they were scrolled:
    /// there the page opens again, and there it is after a fold.
    @ObservationIgnored var inSight = Set<Data>()
    @ObservationIgnored private(set) var top: Data?
    @ObservationIgnored private var token = UUID()
    /// The rows with the hidden ones left out.
    @ObservationIgnored private var plain = [FolderRow]()

    init(_ asked: String) {
        self.asked = asked
        path = asked
    }

    func read(on host: Computer) async {
        guard host.canInteract, let session = host.fileSession else {
            token = UUID()
            if rows == nil { trouble = .offline }
            return
        }
        await read {
            let (path, files) = try await session.files(in: self.asked)
            return (path, files.map(FolderRow.init))
        } missing: {
            await session.missing($0)
        }
    }

    /// Asks for its files. What was read before stays in sight until the
    /// answer came, and stays when none does.
    func read(
        _ files: () async throws -> (String, [FolderRow]), missing: (String) async -> Bool
    ) async {
        let token = UUID()
        self.token = token
        do {
            let (path, rows) = try await files()
            guard self.token == token, !Task.isCancelled else { return }
            take(path, rows)
        } catch {
            guard self.token == token, !Task.isCancelled else { return }
            switch error {
            case BridgeFailure.overflow: fail(.tooMany)
            case BridgeFailure.remote(let reason):
                let gone = await missing(path)
                guard self.token == token, !Task.isCancelled else { return }
                fail(gone ? .gone : .closed(reason))
            default: if rows == nil { trouble = .offline }
            }
        }
    }

    func take(_ path: String, _ rows: [FolderRow]) {
        self.path = path
        plain = rows.filter { !$0.isHidden }
        hidden = rows.count - plain.count
        self.rows = rows
        trouble = nil
        reading = UUID()
    }

    private func fail(_ trouble: Trouble) {
        rows = nil
        plain = []
        hidden = 0
        self.trouble = trouble
        reading = UUID()
    }

    func shown(hidden: Bool) -> [FolderRow] { hidden ? rows ?? [] : rows == nil ? [] : plain }

    /// The same without the repositories that stand above them; nil where it
    /// holds nothing else.
    func shown(hidden: Bool, under repositories: [ProjectRepository]) -> [FolderRow]? {
        let all = shown(hidden: hidden)
        let rest = all.filter { row in
            row.kind != .folder || !repositories.contains { SourceFile.same($0.folder, row.path) }
        }
        return rest.isEmpty && !all.isEmpty ? nil : rest
    }

    /// Drafts of files in this folder that no row tells of, once it was read.
    func unlisted(_ drafts: [ProjectDraft], hidden: Bool) -> [ProjectDraft] {
        guard rows != nil || trouble != nil else { return [] }
        let near = drafts.filter { SourceFile.same(($0.whole as NSString).deletingLastPathComponent, path) }
        guard !near.isEmpty else { return [] }
        let told = Set(shown(hidden: hidden).map(\.id))
        return near.filter { !told.contains(Data($0.whole.utf8)) }
    }

    /// The rows came to rest where they were scrolled to.
    func rested(hidden: Bool) {
        let rows = shown(hidden: hidden)
        // With none in sight its page is on its way out, and the place stays.
        guard let first = rows.first(where: { inSight.contains($0.id) }) else { return }
        top = first.id == rows[0].id ? nil : first.id
    }
}

extension FileSession {
    /// Whether nothing is there under this path, in words no server has to
    /// say: the nearest folder over it that opens does not list what leads
    /// to it.
    func missing(_ path: String) async -> Bool {
        var path = path as NSString
        while path.length > 1 {
            let folder = path.deletingLastPathComponent
            if let (_, names) = try? await files(in: folder) {
                return !names.contains { SourceFile.same($0.name, path.lastPathComponent) }
            }
            guard active, !Task.isCancelled else { return false }
            path = folder as NSString
        }
        return false
    }
}

/// What a search in Files found: in the folder in view, then in the project.
struct FoundFiles: Sendable {
    var query = ""
    /// Which reading of the folder, and of the project's names, it is of.
    var reading = UUID()
    var names: UUID?
    var rows = [FolderRow]()
    /// The project's files that match, and how many of them are among the rows.
    var paths = [Int]()
    var taken = 0
    /// The line the words end with, as "row.rs:12".
    var line: Int?

    static let page = 80

    /// Names of a folder that hold the words: those that begin with them first.
    @concurrent static func match(_ rows: [FolderRow], _ term: String) async -> [FolderRow] {
        guard !term.isEmpty else { return rows }
        var first = [FolderRow]()
        var rest = [FolderRow]()
        for (i, row) in rows.enumerated() {
            if i.isMultiple(of: 256), Task.isCancelled { return [] }
            let name = CommandSearch.normalize(row.name)
            if name.hasPrefix(term) { first.append(row) } else if name.contains(term) { rest.append(row) }
        }
        return first + rest
    }
}

/// The names of a project's files, to look for one by its name or its path.
/// Where the project has several repositories they are those of each, in the
/// order the computer lists them.
struct ProjectNames: Sendable {
    /// Files the computer lists together: those of the Terminal's folder, or
    /// of a repository.
    struct Part: Sendable {
        let files: ProjectFiles
        /// Which of several repositories; none for the only one, and for a
        /// folder they lie in.
        let repository: ProjectRepository?
        /// Where its files begin among all of them.
        fileprivate(set) var first = 0

        /// A path in it as it is shown and looked for, after the name of its
        /// repository.
        func shown(_ path: String) -> String { repository.map { $0.name + "/" + path } ?? path }

        /// The same as an agent finds it, from the folder it started in.
        func near(_ path: String) -> String { repository?.path(path) ?? path }

        /// A row for a file in it, and where in the project that is.
        func row(_ path: String) -> FolderRow {
            let folder = (path as NSString).deletingLastPathComponent
            let place = [repository?.name ?? "", folder].filter { !$0.isEmpty }.joined(separator: "/")
            return FolderRow(
                path: FolderPath.join(files.root, path), kind: .file,
                place: place.isEmpty ? FolderPath.name(files.root) : place)
        }
    }

    let id = UUID()
    /// What was listed for the Terminal's folder.
    let own: ProjectFiles
    let parts: [Part]
    let index: ProjectSearch
    /// The repositories they were asked for.
    fileprivate let among: [ProjectID]
    /// The names of those whose files could not be listed: nothing is found in
    /// them.
    let missed: [String]

    /// `rest`: what was listed of the other `repositories`.
    @concurrent static func build(
        _ own: ProjectFiles, _ rest: [Part] = [], among repositories: [ProjectRepository], missed: [String] = [],
        recent: RecentProjectFiles
    ) async throws -> Self {
        let here = repositories.first { SourceFile.same($0.folder, own.root) }
        var parts = [Part(files: own, repository: here)]
        for part in rest where !parts.contains(where: { SourceFile.same($0.files.root, part.files.root) }) {
            parts.append(part)
        }
        // A folder without Git comes after the repositories in it.
        let place = { (part: Part) in repositories.firstIndex { $0.id == part.repository?.id } ?? repositories.count }
        parts = parts.enumerated().sorted { (place($0.element), $0.offset) < (place($1.element), $1.offset) }
            .map(\.element)
        var first = 0
        for i in parts.indices {
            parts[i].first = first
            first += parts[i].files.paths.count
        }
        let index = try await ProjectSearch.build(
            parts.map { .init(name: $0.repository?.name, paths: $0.files.paths) },
            recent: recent.latest(in: parts.map(\.files.key)))
        return Self(own: own, parts: parts, index: index, among: repositories.map(\.id), missed: missed)
    }

    /// A file by its place among all of them: the part it is in, and its
    /// path there.
    func file(_ i: Int) -> (part: Part, path: String)? {
        guard let part = parts.last(where: { $0.first <= i }), i - part.first < part.files.paths.count else {
            return nil
        }
        return (part, part.files.paths[i - part.first])
    }

    /// A row for a file by its place among all of them.
    func row(_ i: Int) -> FolderRow? { file(i).map { $0.part.row($0.path) } }

    /// The same by its whole path: of two around it, in the inner one.
    func file(at whole: String) -> (part: Part, path: String)? {
        parts.compactMap { part in FolderPath.from(part.files.root, whole).map { (part, $0) } }
            .max { $0.0.files.root.utf8.count < $1.0.files.root.utf8.count }
    }
}

/// Files of one Terminal: the folders gone into, each with what it held and
/// what was looked for in it; the project's names for the search; Git's
/// letters; the files open over them; and the one on its way. It stays with
/// the Terminal, so that Files opens where it was left.
@MainActor @Observable
final class FilesModel {
    @ObservationIgnored private weak var terminal: Terminal?
    /// The folders gone into when it was last left, the deepest last.
    @ObservationIgnored var trail = [String]()
    @ObservationIgnored private var listings = [String: FolderListing]()
    var hidden = false
    /// The account's home folder, once the computer told it.
    private(set) var home: String?
    private(set) var names: ProjectNames?
    /// Why the project's names are not there.
    private(set) var namesTrouble: ProjectFileIssue?
    @ObservationIgnored private var naming: (branches: [String]?, task: Task<ProjectNames, any Error>)?
    /// The files of the other repositories, which come after those of the
    /// Terminal's folder.
    @ObservationIgnored private var others: Task<Void, Never>?
    /// What Git says of each changed file, by its whole path.
    private(set) var letters = [Data: Character]()
    /// When the project was last read whole: its names and Git's letters.
    @ObservationIgnored private var lookedAt: ContinuousClock.Instant?
    var isOld: Bool { lookedAt.map { .now - $0 > .seconds(30) } ?? true }
    /// The files open as pages.
    private(set) var opened = [UUID: ProjectDraft]()
    /// The row that is being opened.
    private(set) var opening: Data?
    @ObservationIgnored private var action: Task<Void, Never>?
    /// The folder it was asked for in.
    @ObservationIgnored private weak var acting: FolderListing?
    /// A download to be saved elsewhere: it goes on while other files are opened.
    @ObservationIgnored private var saving: Task<Void, Never>?
    /// The file on its way: one at a time.
    private(set) var transfer: FileTransfer?
    /// A file to be uploaded, until it is said where to.
    var pending: PendingUpload?
    /// One in the private folder, where only its path leads to it.
    var uploaded: String?
    /// One too large to be looked at here, to be saved elsewhere.
    var large: FolderRow?
    var looking: URL?
    var exporting: FileExport?
    /// Why the last thing asked for did not happen.
    var issue: String?
    /// It is of a file on its way, and no answer to what is looked for.
    @ObservationIgnored private var carried = false
    var notice: Notice?

    /// A new file or folder that is being named, in the folder in front.
    enum Making { case file, folder }
    var making: Making?
    var name = ""
    /// Those that were not made: a name stands there when it is asked for again.
    @ObservationIgnored private var unmade = [Making: String]()

    enum Notice: Hashable {
        case uploaded(String)
        case copied
        /// A draft of a file that is nowhere else was discarded.
        case discarded(UUID, String)
    }
    @ObservationIgnored private var dropped: ProjectDraft?

    init(_ terminal: Terminal) { self.terminal = terminal }

    private var host: Computer? { terminal?.host }

    /// The folder the Terminal is in; its home where it did not tell one.
    var here: String { terminal.map { $0.facts.folder.isEmpty ? "." : $0.facts.folder } ?? "." }

    func listing(_ asked: String) -> FolderListing {
        if let listing = listings[asked] { return listing }
        let listing = FolderListing(asked)
        listings[asked] = listing
        return listing
    }

    // MARK: Reading

    /// Reads a folder again; quietly, where it is in sight already.
    func read(_ listing: FolderListing) async {
        guard let host else { return }
        await listing.read(on: host)
        if listing.asked == ".", listing.trouble == nil { home = listing.path }
    }

    /// Reads the project whole again: its names, and what Git says of them.
    func look() async {
        lookedAt = .now
        async let letters: Void = readLetters()
        _ = try? await project(fresh: true)
        await letters
    }

    /// What Git says of the project's files. Nothing where there is no Git.
    func readLetters() async {
        guard let terminal, let host, host.canInteract else { return }
        let folder = here
        var repositories = [Repository]()
        if host.directDestination != nil || host.profile.mode == .moonship, let bridge = host.bridge {
            if let own = try? await bridge.repository(terminal: terminal.id, in: folder) { repositories.append(own) }
            // Of several others only those with changes: one look at all
            // tells them.
            let several = host.projects.repositories(of: terminal, on: host)
            await several?.looked()
            for one in host.repositories(of: terminal) where !one.isMissing {
                guard several.map({ $0.looks[one.id.key]?.changed == true }) != false,
                    !repositories.contains(where: { SourceFile.same($0.root, one.folder) })
                else { continue }
                if let read = try? await bridge.repository(of: one.id) { repositories.append(read) }
            }
        } else if let own = try? await host.ssh?.repository(in: folder) {
            repositories.append(own)
        }
        guard !Task.isCancelled, !repositories.isEmpty || host.canInteract else { return }
        letters = Dictionary(
            repositories.flatMap { repository in
                repository.changes.map {
                    (Data(FolderPath.join(repository.root, $0.path).utf8), ChangedFile([$0], lines: nil).code)
                }
            }, uniquingKeysWith: { first, _ in first })
    }

    /// The project's names, read once and again when they are old, asked for
    /// at once by the page and by a file's opening.
    @discardableResult
    func project(fresh: Bool = false) async throws -> ProjectNames {
        guard let terminal, let host, host.has(terminal), host.profile.mode == .moonship, let bridge = host.bridge
        else { throw ProjectFileIssue.offline }
        let branches = terminal.workspaceBranches
        if let naming, naming.branches == branches { return try await naming.task.value }
        let folder = terminal.facts.folder
        let repositories = host.repositories(of: terminal)
        let known = names.flatMap { names in
            names.own.matches(bridge.greeting, terminal: terminal.id, folder: folder)
                && names.among == repositories.map(\.id) ? names : nil
        }
        if !fresh, let known { return known }
        // What was listed of the others stays until they are listed anew.
        let rest = known?.parts.filter { !SourceFile.same($0.files.root, known?.own.root ?? "") } ?? []
        let missed = known?.missed ?? []
        let task = Task { [recent = terminal.recentFiles] in
            let own = try await bridge.projectFiles(terminal: terminal.id, in: folder)
            return try await ProjectNames.build(own, rest, among: repositories, missed: missed, recent: recent)
        }
        naming = (branches, task)
        defer { if naming?.task == task { naming = nil } }
        do {
            let names = try await task.value
            self.names = names
            namesTrouble = nil
            readOthers(repositories, beside: names, over: bridge)
            return names
        } catch {
            // Another project's names say nothing here; with no answer at all
            // the last ones still do.
            if host.canInteract, names?.own.matches(bridge.greeting, terminal: terminal.id, folder: folder) != true {
                names = nil
            }
            namesTrouble = error as? ProjectFileIssue
            throw error
        }
    }

    /// Lists the files of the other repositories, a few at once, and then
    /// shows them all together. One that cannot be listed is left out by name.
    private func readOthers(_ repositories: [ProjectRepository], beside names: ProjectNames, over bridge: Bridge) {
        others?.cancel()
        let rest = repositories.filter { !$0.isMissing && !SourceFile.same($0.folder, names.own.root) }
        guard !rest.isEmpty, let terminal else { return }
        others = Task { [recent = terminal.recentFiles] in
            var parts = [ProjectNames.Part]()
            await withTaskGroup(of: ProjectNames.Part?.self) { group in
                for (i, one) in rest.enumerated() {
                    if i >= 4, let part = await group.next() ?? nil { parts.append(part) }
                    group.addTask {
                        guard let files = try? await bridge.projectFiles(of: one.id) else { return nil }
                        return ProjectNames.Part(files: files, repository: one)
                    }
                }
                for await part in group { if let part { parts.append(part) } }
            }
            let missed = rest.filter { one in !parts.contains { $0.repository?.id == one.id } }.map(\.name)
            guard !Task.isCancelled,
                let all = try? await ProjectNames.build(
                    names.own, parts, among: repositories, missed: missed, recent: recent),
                !Task.isCancelled, self.names?.id == names.id
            else { return }
            self.names = all
        }
    }

    /// Whether the project's names can be asked for at all.
    var hasProject: Bool { host?.profile.mode == .moonship }

    // MARK: Looking for a file

    /// Finds what the words say: in the folder in view, then in its project.
    func find(in listing: FolderListing, more: Bool = false, now: FoundFiles?) async -> FoundFiles? {
        let query = listing.query
        let asked = ProjectQuery(query)
        if more, var now, now.query == query, let names, now.names == names.id {
            let seen = Set(now.rows.map(\.id))
            let next = now.paths[now.taken...].prefix(FoundFiles.page)
            now.taken += next.count
            now.rows += next.compactMap(names.row).filter { !seen.contains($0.id) }
            return now
        }
        var found = FoundFiles(query: query, reading: listing.reading, names: names?.id, line: asked.line)
        let near = await FoundFiles.match(listing.shown(hidden: hidden || query.hasPrefix(".")), asked.term)
        found.rows = near
        if let names {
            guard let paths = try? await names.index.matches(asked) else { return nil }
            let seen = Set(near.map(\.id))
            found.paths = paths
            let first = paths.prefix(FoundFiles.page)
            found.taken = first.count
            found.rows += first.compactMap(names.row).filter { !seen.contains($0.id) }
        }
        return Task.isCancelled ? nil : found
    }

    /// The files opened last: of this project, then those that are in none.
    var recent: [FolderRow] {
        guard let terminal, let host else { return [] }
        let parts = names?.parts ?? []
        let near = terminal.recentFiles.latest(in: parts.map(\.files.key)).compactMap { at, path -> FolderRow? in
            let path = String(decoding: path, as: UTF8.self)
            return parts[at].files.contains(path) ? parts[at].row(path) : nil
        }
        let far = terminal.recentFiles.paths(in: Data()).map { String(decoding: $0, as: UTF8.self) }
            .filter { $0.hasPrefix("/") }
            .map { path in
                FolderRow(path: path, kind: .file, place: host.abbreviate((path as NSString).deletingLastPathComponent))
            }
        return Array((near + far).prefix(6))
    }

    // MARK: Opening

    /// Something new is asked for: what was said of the last thing goes.
    func begin() {
        issue = nil
        large = nil
        carried = false
    }

    /// Other words are looked for: what was said of the last ones goes. Why a
    /// file did not come or go is still told.
    func typed() { if !carried { begin() } }

    /// The file of a page; one whose page is open stays until it is left.
    func file(_ id: UUID) -> ProjectDraft? { opened[id] }

    func show(_ draft: ProjectDraft, line: Int?, _ show: (WorkPage) -> Void) {
        begin()
        if let line { draft.go(to: line) }
        opened[draft.id] = draft
        terminal?.recentFiles.remember(draft.file.path, in: draft.file.key)
        show(.file(draft.id))
    }

    /// The page of a file was left. A new file nothing was written in, and
    /// that was not saved, was not wanted.
    func left(_ id: UUID) {
        guard let draft = opened.removeValue(forKey: id) else { return }
        if draft.file.isNew, draft.text.isEmpty, !draft.saving { draft.discard() }
    }

    /// Opens what a row leads to: a folder and a text file as pages, all
    /// else as the system shows it. `front` says whether the page it was
    /// chosen on is still the one in front.
    func open(
        _ row: FolderRow, line: Int? = nil, from listing: FolderListing, front: @escaping () -> Bool,
        _ show: @escaping (WorkPage) -> Void
    ) {
        begin()
        if row.kind == .folder { return show(.folder(row.path)) }
        act(on: row.id, in: listing)
        action = Task {
            defer { if opening == row.id, !Task.isCancelled { opening = nil } }
            do {
                let found = try await lead(row)
                guard !Task.isCancelled, front() else { return }
                switch found {
                case .file(let draft): self.show(draft, line: line, show)
                case .folder(let path): show(.folder(path))
                case .other:
                    let row = await self.listed(row)
                    guard !Task.isCancelled, front() else { return }
                    // Too large to be looked at here: it can go elsewhere.
                    if (row.size ?? 0) > Self.lookLimit { large = row } else { looking = try await fetch(row) }
                }
            } catch {
                guard !Task.isCancelled, !(error is CancellationError) else { return }
                issue = String(
                    localized: "\(FileWords.short(row.name)) can’t be opened. \(ProjectCopy.message(error))")
            }
        }
    }

    /// One thing is opened at a time: the last that was asked for.
    private func act(on row: Data, in listing: FolderListing) {
        action?.cancel()
        acting = listing
        opening = row
    }

    private enum Lead {
        case file(ProjectDraft), folder(String)
        /// No text to change here.
        case other
    }
    /// The most that is brought here only to be looked at.
    static let lookLimit: UInt64 = 32 << 20

    private func lead(_ row: FolderRow) async throws -> Lead {
        guard let terminal, let host else { throw ProjectFileIssue.offline }
        let shelf = FileShelf.of(host)
        await shelf.open(for: host.profile)
        // What is being written opens with no computer in reach.
        if let draft = shelf.draft(at: row.path) { return .file(draft) }
        guard host.canInteract, let session = host.fileSession else { throw ProjectFileIssue.offline }
        if row.kind == .link, let path = await folder(at: row.path, session) { return .folder(path) }
        guard !row.isPicture, (row.size ?? 0) <= UInt64(RemoteRevision.limit) else { return .other }
        if hasProject, let draft = try await inProject(row, terminal, host) { return .file(draft) }
        do {
            let file = try SourceFile(try await session.revision(of: row.path), named: row.path)
            return .file(shelf.one(ProjectDraft(file, root: "")))
        } catch BridgeFailure.remote(let reason) {
            if await session.missing(row.path) { throw SourceGone() }
            throw BridgeFailure.remote(reason)
        } catch is NotText {
            return .other
        } catch let issue as FileEditIssue where issue == .notRegular || issue == .tooLarge {
            return .other
        }
    }

    /// The folder a path leads to, as the computer names it; nothing where it
    /// leads to none. One with more files than are read is a folder too.
    private func folder(at path: String, _ session: any FileSession) async -> String? {
        do {
            return try await session.files(in: path).0
        } catch {
            return error as? BridgeFailure == .overflow ? path : nil
        }
    }

    /// The file through its project; nothing where it is in none, or cannot
    /// be read that way.
    private func inProject(_ row: FolderRow, _ terminal: Terminal, _ host: Computer) async throws -> ProjectDraft? {
        for fresh in [false, true] {
            guard let (files, path) = try await files(around: row.path, fresh: fresh, terminal, host) else {
                return nil
            }
            // One made since the names were read is listed the next time.
            guard files.contains(path) else { continue }
            do {
                return try await host.read(path, in: files, of: terminal)
            } catch ProjectFileIssue.changed {
                continue
            } catch is ProjectFileIssue {
                return nil
            }
        }
        return nil
    }

    /// The project's files that one is among, and its path there: of the
    /// Terminal's folder, or of the inner one of the repositories around it.
    private func files(
        around whole: String, fresh: Bool, _ terminal: Terminal, _ host: Computer
    ) async throws -> (files: ProjectFiles, path: String)? {
        guard let names = try? await project(fresh: fresh) else { return nil }
        try Task.checkCancellation()
        let known = names.file(at: whole)
        let around = host.repositories(of: terminal).filter { !$0.isMissing && FolderPath.holds($0.folder, whole) }
            .max { $0.folder.utf8.count < $1.folder.utf8.count }
        guard let around, !SourceFile.same(around.folder, names.own.root),
            fresh || known?.part.repository?.id != around.id
        else { return known.map { ($0.part.files, $0.path) } }
        guard let files = try? await host.bridge?.projectFiles(of: around.id) else { return nil }
        try Task.checkCancellation()
        return FolderPath.from(files.root, whole).map { (files, $0) }
    }

    /// Goes to a path that was typed whole: a folder, or a file. There, the
    /// words have done their work: going back is to the folder.
    func go(
        to path: String, line: Int?, from listing: FolderListing, front: @escaping () -> Bool,
        _ show: @escaping (WorkPage) -> Void
    ) {
        begin()
        act(on: Data(path.utf8), in: listing)
        let show = { (page: WorkPage) in
            listing.query = ""
            listing.searching = false
            show(page)
        }
        action = Task {
            defer { if !Task.isCancelled { opening = nil } }
            do {
                guard let host, host.canInteract, let session = host.fileSession else { throw ProjectFileIssue.offline }
                var whole = path
                if path == "~" || path.hasPrefix("~/") {
                    let start = try await session.files(in: ".").0
                    home = start
                    whole = path == "~" ? start : FolderPath.join(start, String(path.dropFirst(2)))
                }
                if let folder = await folder(at: whole, session) {
                    if !Task.isCancelled, front() { show(.folder(folder)) }
                    return
                }
                guard !Task.isCancelled, front() else { return }
                open(FolderRow(path: whole, kind: .file), line: line, from: listing, front: front, show)
            } catch {
                if !Task.isCancelled { issue = ProjectCopy.message(error) }
            }
        }
    }

    /// Its page was left for another: what it was opening is not wanted any
    /// more. A file being saved elsewhere, and an upload, go on.
    func leave(_ listing: FolderListing) {
        // Another page of it may have begun already.
        guard acting == nil || acting === listing else { return }
        action?.cancel()
        action = nil
        opening = nil
        begin()
    }

    /// The last of its pages was left. It opens in the same folder again,
    /// with nothing looked for.
    func close() {
        action?.cancel()
        action = nil
        opening = nil
        begin()
        saving?.cancel()
        saving = nil
        if let exporting { PassingFile.remove(exporting.source) }
        exporting = nil
        making = nil
        for listing in listings.values {
            listing.query = ""
            listing.searching = false
        }
    }

    /// Something is written in the session, which can take a path.
    var canInsert: Bool { terminal.map { $0.showsChatView || $0.composing || $0.canType } ?? false }

    // MARK: To and from this device

    private func carry(
        _ name: String, _ way: FileTransfer.Way, total: Int,
        _ work: @escaping (FileTransfer) async throws -> Void
    ) async throws {
        guard transfer == nil else {
            throw BridgeFailure.remote(String(localized: "Another file is on its way. Wait for it, or cancel it."))
        }
        let transfer = FileTransfer(name, way, total: total)
        let task = Task { try await work(transfer) }
        transfer.stop = { task.cancel() }
        self.transfer = transfer
        defer { if self.transfer === transfer { self.transfer = nil } }
        do {
            try await withTaskCancellationHandler { try await task.value } onCancel: { task.cancel() }
        } catch {
            throw task.isCancelled ? CancellationError() : error
        }
    }

    /// A row as its folder lists it now, for one that was found by its name.
    private func listed(_ row: FolderRow) async -> FolderRow {
        guard row.listed == nil, let session = host?.fileSession,
            let (_, files) = try? await session.files(in: (row.path as NSString).deletingLastPathComponent),
            let file = files.first(where: { SourceFile.same($0.name, row.name) })
        else { return row }
        return FolderRow(file)
    }

    /// Brings a file to this device, where it only passes through.
    private func fetch(_ row: FolderRow) async throws -> URL {
        guard let host, host.canInteract, let session = host.fileSession else { throw ProjectFileIssue.offline }
        let place = try PassingFile.place(named: row.name)
        do {
            try await carry(row.name, .down, total: Int(clamping: row.size ?? 0)) { transfer in
                if let file = row.listed, file.isRegular, file.size != nil {
                    try await session.download(file, to: place) { transfer.reached($0) }
                } else {
                    let bytes = try await session.download(row.path) { transfer.reached($0) }
                    try bytes.write(to: place, options: [.withoutOverwriting, .completeFileProtection])
                }
            }
            try Task.checkCancellation()
            return place
        } catch {
            PassingFile.remove(place)
            throw error
        }
    }

    /// Brings a file with no text to change here, for a page that shows it as
    /// the system does.
    func look(at path: String) async throws -> URL {
        let row = await listed(FolderRow(path: path, kind: .file))
        guard (row.size ?? 0) <= Self.lookLimit else { throw ProjectFileIssue.large }
        return try await fetch(row)
    }

    /// Brings a file here to be saved where the person says, or to be looked
    /// at as the system shows it, whatever it is.
    func bring(_ row: FolderRow, toSave: Bool, from listing: FolderListing) {
        begin()
        act(on: row.id, in: listing)
        let task = Task {
            defer { if opening == row.id, !Task.isCancelled { opening = nil } }
            do {
                let file = try await fetch(await listed(row))
                if toSave { exporting = FileExport(source: file) } else { looking = file }
            } catch {
                if !Task.isCancelled, !(error is CancellationError) {
                    issue = String(
                        localized: "\(FileWords.short(row.name)) wasn’t downloaded. \(ProjectCopy.message(error))")
                    carried = true
                }
            }
        }
        if toSave { saving = task } else { action = task }
    }

    /// Prepares a file chosen on this device, and asks where it goes.
    func stage(_ prepare: @escaping () async throws -> PendingUpload) {
        begin()
        Task {
            do { pending = try await prepare() } catch { issue = ProjectCopy.message(error) }
        }
    }

    /// Uploads into a folder, or into the private one, whose path is told
    /// once it is there. It goes on when Files is left.
    func send(_ file: PendingUpload, to listing: FolderListing?) {
        begin()
        notice = nil
        Task {
            do {
                guard let host, host.canInteract, let session = host.fileSession else {
                    throw ProjectFileIssue.offline
                }
                var path = ""
                try await carry(file.name, .up, total: file.size) { transfer in
                    path = try await file.send(over: session, to: listing?.path) { transfer.reached($0) }
                }
                if listing != nil {
                    notice = .uploaded(path)
                    wrote(path)
                } else {
                    uploaded = path
                }
            } catch is CancellationError {
            } catch {
                let words = String(
                    localized: "\(FileWords.short(file.name)) wasn’t uploaded. \(ProjectCopy.message(error))")
                if inSight > 0 {
                    issue = words
                    carried = true
                } else {
                    host?.notice = words
                }
            }
        }
    }

    /// How many of its folders are in sight: one page comes before the other goes.
    @ObservationIgnored var inSight = 0

    /// Asks for the name of a new one.
    func make(_ kind: Making) {
        name = unmade.removeValue(forKey: kind) ?? ""
        making = kind
    }

    func makeFolder(_ name: String, in listing: FolderListing) {
        begin()
        Task {
            do {
                guard FileName.valid(name) else {
                    throw BridgeFailure.remote(String(localized: "Choose a valid folder name."))
                }
                guard let host, host.canInteract, let session = host.fileSession else {
                    throw ProjectFileIssue.offline
                }
                _ = try await session.makeFolder(name, in: listing.path)
                await read(listing)
            } catch {
                unmade[.folder] = name
                issue = ProjectCopy.message(error)
            }
        }
    }

    /// A new text file: a draft until it is saved.
    func makeFile(_ name: String, in listing: FolderListing, _ show: (WorkPage) -> Void) {
        begin()
        guard FileName.valid(name) else {
            unmade[.file] = name
            issue = String(localized: "Choose a valid filename.")
            return
        }
        guard let host, listing.rows?.contains(where: { SourceFile.same($0.name, name) }) != true else {
            unmade[.file] = name
            issue = String(localized: "\(FileWords.short(name)) is already in this folder.")
            return
        }
        let path = FolderPath.join(listing.path, name)
        let shelf = FileShelf.of(host)
        if let draft = shelf.draft(at: path) { return self.show(draft, line: nil, show) }
        // Of the project, or of the inner one of the repositories around it.
        let around = names?.file(at: path)
        let draft = shelf.one(ProjectDraft(.new(around?.path ?? path), root: around?.part.files.root ?? ""))
        shelf.note(draft)
        self.show(draft, line: nil, show)
    }

    /// A file was written there: the folders that hold it are read again.
    func wrote(_ path: String) {
        let folder = (path as NSString).deletingLastPathComponent
        for listing in listings.values where SourceFile.same(listing.path, folder) {
            Task { await read(listing) }
        }
        if let around = names?.file(at: path), !around.part.files.contains(around.path) {
            Task { try? await project(fresh: true) }
        }
        Task { await readLetters() }
    }

    /// A draft of a file that is nowhere else was discarded, its page left.
    func discarded(_ draft: ProjectDraft) {
        dropped = draft
        notice = .discarded(draft.id, draft.name)
    }

    /// Takes that draft back.
    func restore() {
        notice = nil
        dropped?.restore()
        dropped = nil
    }
}
