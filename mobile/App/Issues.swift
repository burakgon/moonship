import MoonshipBridge
import SwiftUI

// A project's GitHub issues, asked of the computer the project is on, which
// alone talks with GitHub.

/// A project by its folder, on its computer.
struct IssueProject: Codable, Hashable {
    let computer: UUID
    let root: String
}

/// One issue of it.
struct IssueAt: Hashable {
    let project: IssueProject
    let number: Int
}

/// What of a project's issues is shown.
struct IssueFilter: Equatable {
    /// open, closed or all.
    var state = "open"
    /// all, mine or assigned.
    var who = "all"
    var label: String?
    var search = ""

    /// It leaves out some of those of its state.
    var narrow: Bool { who != "all" || label != nil || !search.isEmpty }
    /// Something else than every open issue was chosen in its menu.
    var chosen: Bool { state != "open" || who != "all" || label != nil }

    func asks(_ root: String, after cursor: String? = nil) -> [String] {
        var words = ["issues", "list", root, "--state", state]
        if who == "mine" { words.append("--mine") }
        if who == "assigned" { words.append("--assigned") }
        if let label { words += ["--label", label] }
        if !search.isEmpty { words += ["--search", String(search.prefix(256))] }
        if let cursor { words += ["--after", cursor] }
        return words
    }

    /// Whether an issue still belongs among them: what GitHub finds lags a
    /// moment behind what it has.
    func fits(_ issue: Issue, viewer: String) -> Bool {
        (state == "all" || issue.open == (state == "open"))
            && (label == nil || issue.labels.contains { $0.name == label })
            && (who != "mine" || issue.author == viewer) && (who != "assigned" || issue.assignees.contains(viewer))
    }
}

/// What a person does to an issue with one press.
enum IssueAct: Equatable {
    case close(planned: Bool)
    case reopen
    case assign(Bool)
    case label(String, Bool)

    func asks(_ root: String, _ number: Int) -> [String] {
        func words(_ verb: String, _ rest: String...) -> [String] { ["issues", verb, root, String(number)] + rest }
        return switch self {
        case .close(let planned): planned ? words("close") : words("close", "not-planned")
        case .reopen: words("reopen")
        case .assign(let on): words(on ? "assign" : "unassign")
        case .label(let name, let on): words("label", name, on ? "on" : "off")
        }
    }

    /// Whether the issue stands as it was asked to.
    func done(_ view: IssueView) -> Bool {
        switch self {
        case .close: !view.issue.open
        case .reopen: view.issue.open
        case .assign(let on): view.issue.assignees.contains(view.viewer) == on
        case .label(let name, let on): view.issue.labels.contains { $0.name == name } == on
        }
    }

    var doing: String {
        switch self {
        case .close: String(localized: "Closing…")
        case .reopen: String(localized: "Reopening…")
        case .assign(true): String(localized: "Assigning it to you…")
        case .assign(false): String(localized: "Taking you off it…")
        case .label: String(localized: "Changing its labels…")
        }
    }

    var did: String {
        switch self {
        case .close: String(localized: "Closed.")
        case .reopen: String(localized: "Reopened.")
        case .assign(true): String(localized: "Assigned to you.")
        case .assign(false): String(localized: "No longer assigned to you.")
        case .label: String(localized: "Labels changed.")
        }
    }
}

/// An issue read whole, its words and its comments as they are drawn.
struct IssueRead {
    let view: IssueView
    let words: [MarkdownBlock]
    let said: [[MarkdownBlock]]

    init(_ view: IssueView) {
        self.view = view
        words = ChatMarkdown.blocks(view.issue.body, open: false)
        said = view.issue.comments.map { ChatMarkdown.blocks($0.body, open: false) }
    }
}

/// The issues of one project, as its computer told them last.
@MainActor @Observable
final class IssueBook {
    typealias Ask = TaskBook.Ask

    let root: String
    private(set) var listing: IssueListing?
    /// What the rows are of. Where another filter is chosen by now, they
    /// are those of before.
    private(set) var filter = IssueFilter()
    /// Why the last asking brought nothing.
    private(set) var refusal: Refusal?
    /// What programs in Terminals drafted, for the person to send or let go.
    private(set) var drafts = [IssueDraft]()
    /// A further page is on its way.
    private(set) var turning = false
    private(set) var reads = [Int: IssueRead]()
    private(set) var refusals = [Int: Refusal]()
    /// What was pressed and is not done yet, by the issue's number.
    private(set) var wishes = [Int: [IssueAct]]()

    /// Which asking is the last of each kind: one that answers late is not
    /// taken over it.
    @ObservationIgnored private var listed = 0
    @ObservationIgnored private var drafted = 0
    @ObservationIgnored private var looked = [Int: Int]()
    /// One made here, until GitHub finds it.
    @ObservationIgnored private var made: Issue?
    @ObservationIgnored private var acting = [Int: Task<Void, Never>]()

    init(root: String) { self.root = root }

    /// Reads the first page anew. Pages read after it stay, unless `whole`.
    func read(_ filter: IssueFilter, whole: Bool = false, _ ask: Ask) async {
        listed += 1
        let stamp = listed
        let answer = await ask(filter.asks(root))
        guard stamp == listed, !Task.isCancelled else { return }
        switch answer.flatMap({ IssueListing($0).map(Result.success) ?? .failure(.unread) }) {
        case .success(var fresh):
            if !whole, let listing, filter == self.filter { fresh.keep(after: listing) }
            for issue in fresh.issues where !filter.fits(issue, viewer: fresh.viewer) { fresh.drop(issue.number) }
            if let made {
                if fresh.issues.contains(where: { $0.number == made.number }) {
                    self.made = nil
                } else if !filter.narrow, filter.fits(made, viewer: fresh.viewer) {
                    fresh.put(made)
                }
            }
            listing = fresh
            refusal = nil
        case .failure(let why):
            if filter != self.filter { listing = nil }
            refusal = why
        }
        self.filter = filter
    }

    /// The page after those that show; why it did not come.
    func more(_ ask: Ask) async -> Refusal? {
        guard !turning, let cursor = listing?.cursor else { return nil }
        let stamp = listed
        turning = true
        defer { turning = false }
        let answer = await ask(filter.asks(root, after: cursor))
        guard stamp == listed else { return nil }
        switch answer.flatMap({ IssueListing($0).map(Result.success) ?? .failure(.unread) }) {
        case .success(let page): listing?.add(page)
        case .failure(let why): return why
        }
        return nil
    }

    func readDrafts(_ ask: Ask) async {
        drafted += 1
        let stamp = drafted
        guard case .success(let answer) = await ask(["issues", "drafts"]), stamp == drafted else { return }
        drafts = IssueDraft.list(answer).filter { $0.root == root }
    }

    /// Reads one issue whole; its row says what it says.
    @discardableResult
    func look(_ number: Int, made new: Bool = false, _ ask: Ask) async -> IssueView? {
        let stamp = (looked[number] ?? 0) + 1
        looked[number] = stamp
        let answer = await ask(["issues", "view", root, String(number)])
        switch answer.flatMap({ IssueView($0).map(Result.success) ?? .failure(.unread) }) {
        case .success(let view):
            guard stamp == looked[number] else { return view }
            reads[number] = IssueRead(view)
            refusals[number] = nil
            if new { made = view.issue }
            guard var listing else { return view }
            if !filter.fits(view.issue, viewer: view.viewer) {
                listing.drop(number)
            } else if listing.issues.contains(where: { $0.number == number }) || new && !filter.narrow {
                listing.put(view.issue)
            }
            self.listing = listing
            return view
        case .failure(let why):
            if stamp == looked[number], !Task.isCancelled { refusals[number] = why }
            return nil
        }
    }

    /// Does it, once what was pressed before it is done: no press is lost.
    /// Why it was not done; nil once it is.
    func act(_ act: IssueAct, on number: Int, _ ask: @escaping Ask) async -> Refusal? {
        wishes[number, default: []].append(act)
        let before = acting[number]
        let words = act.asks(root, number)
        let doing = Task {
            await before?.value
            return await ask(words)
        }
        acting[number] = Task { _ = await doing.value }
        let answer = await doing.value
        let view = await look(number, ask)
        if let at = wishes[number]?.firstIndex(of: act) { wishes[number]?.remove(at: at) }
        guard case .failure(let why) = answer else { return nil }
        // No answer came, and it was done all the same.
        if why.unanswered, let view, act.done(view) { return nil }
        return why
    }

    /// Whether an issue has a label, or will once what was pressed is done.
    func has(_ label: String, _ issue: Issue) -> Bool {
        for case .label(label, let on) in (wishes[issue.number] ?? []).reversed() { return on }
        return issue.labels.contains { $0.name == label }
    }

    func assigned(_ issue: Issue, to viewer: String) -> Bool {
        for case .assign(let on) in (wishes[issue.number] ?? []).reversed() { return on }
        return issue.assignees.contains(viewer)
    }
}

extension Refusal {
    /// It answered, in words this app does not know: what was asked may be done.
    static var unread: Refusal { Refusal(String(localized: "Its answer could not be read."), unanswered: true) }
}

/// A workspace that works on an issue, and what the agent there is at,
/// where it works or wants the person.
struct IssueWork {
    let row: Projects.Row
    var agent = ""
    var state: StatusGlyph.State?

    /// "Claude Code is working"; nil while no agent is at it.
    var says: String? {
        switch state {
        case .working: String(localized: "\(agent) is working")
        case .question, .limit: String(localized: "\(agent) waits for you")
        case .failed: String(localized: "\(agent) stopped with an error")
        default: nil
        }
    }
}

extension Computer {
    /// The workspaces that work on issues of the project at `root`, by the
    /// issue's number: of several, the one whose agent asks most.
    func issueWork(in root: String) -> [Int: IssueWork] {
        func weight(_ state: StatusGlyph.State?) -> Int {
            switch state {
            case .question, .limit: 3
            case .failed: 2
            case .working: 1
            default: 0
            }
        }
        var found = [Int: IssueWork]()
        for entry in entries where entry.root == root {
            guard let item = entry.row.workspace, entry.start == nil,
                let number = IssueOfWorkspace.number(name: item.name, branch: item.branch)
            else { continue }
            var work = IssueWork(row: entry.row)
            for agent in entry.agents {
                let state: StatusGlyph.State? =
                    InboxComputer.waits(agent.state, plan: layout.list?.plans[agent.id], now: clockNow)
                        || agent.state == .working ? .init(agent.state) : nil
                guard weight(state) > weight(work.state) else { continue }
                work.state = state
                work.agent = agent.maker ?? agent.name
            }
            if let now = found[number], weight(now.state) >= weight(work.state) { continue }
            found[number] = work
        }
        return found
    }
}

enum IssueWords {
    /// What the computer says where a project is on no GitHub.
    static let noRepository = "This project has no GitHub repository among its remotes."

    static func refusal(_ words: String) -> String {
        if words == "Unknown Projects command." || words == "Update Moonship on that computer to see its issues here." {
            return String(localized: "Update Moonship on that computer to see its issues here.")
        }
        // The command it names keeps its options whole at a line's end.
        return ChatWords.sentences(words).replacingOccurrences(of: " --", with: " -\u{2060}-\u{2060}")
    }

    /// "3 days"; empty where it is not told. The system sets the Turkish
    /// "3 gün" closer than "3 hafta": here they stand alike.
    static func age(_ at: Double, now: Double = Date.now.timeIntervalSince1970) -> String {
        at > 0 ? ConversationAge.spoken(seconds: seconds(at, now)).replacing("\u{202F}", with: "\u{A0}") : ""
    }

    /// "3 days ago".
    static func ago(_ at: Double, now: Double = Date.now.timeIntervalSince1970) -> String {
        guard at > 0 else { return "" }
        return seconds(at, now) < 60 ? String(localized: "just now") : String(localized: "\(age(at, now: now)) ago")
    }

    private static func seconds(_ at: Double, _ now: Double) -> Int { Int(max(0, min(now - at, 1e12))) }

    static func state(_ issue: Issue) -> String {
        issue.open
            ? String(localized: "issue.open", defaultValue: "Open")
            : issue.reason == "not_planned" ? String(localized: "Closed as not planned") : String(localized: "Closed")
    }

    static func symbol(_ issue: Issue) -> String {
        issue.open ? "smallcircle.filled.circle" : issue.reason == "not_planned" ? "slash.circle" : "checkmark.circle"
    }

    /// GitHub's own colours of an issue open, done and given up.
    static func ink(_ issue: Issue) -> Color {
        issue.open ? Ink.done : issue.reason == "not_planned" ? Ink.secondary : Color(rgb: 0xa371f7)
    }

    static func comments(_ count: Int) -> String {
        count == 1 ? String(localized: "1 comment") : String(localized: "\(count) comments")
    }

    /// The second line of its row: "#41 · dana · 3 days · 2 comments", or
    /// who is at work on it.
    static func second(_ issue: Issue, work: IssueWork?, now: Double = Date.now.timeIntervalSince1970) -> String {
        let facts =
            work?.says.map { [$0] } ?? [
                issue.author, age(issue.created, now: now), issue.said > 0 ? comments(issue.said) : "",
                work == nil ? "" : String(localized: "has a workspace"),
            ]
        return (["#\(issue.number)"] + facts).filter { !$0.isEmpty }.joined(separator: " · ")
    }

    /// Under a draft's title: who wrote it, and that it goes nowhere by itself.
    static func drafted(by: String) -> String {
        by.lowercased().hasPrefix("a program") || by.isEmpty
            ? String(localized: "A program wrote it; it waits for you to send it")
            : String(localized: "An agent wrote it; it waits for you to send it")
    }
}

/// An issue's pictures, fetched by the phone as the window fetches them
/// (`issues_page.rs`): from GitHub's hosts alone, by https also where an
/// address leads, four at once, each in 30 seconds and up to 20 MB, at most
/// 24 and 64 MB in all. What is no picture is left out.
enum IssuePictures {
    static let most = 24
    static let eachBytes = 20_000_000
    static let allBytes = 64 << 20
    static let atOnce = 4

    static func fetch(_ addresses: [String]) async -> [Attachment] {
        let addresses = Array(addresses.filter(Issue.pictureHost).prefix(most))
        guard !addresses.isEmpty else { return [] }
        let configuration = URLSessionConfiguration.ephemeral
        configuration.timeoutIntervalForResource = 30
        configuration.httpCookieAcceptPolicy = .never
        configuration.httpShouldSetCookies = false
        let session = URLSession(configuration: configuration)
        defer { session.finishTasksAndInvalidate() }
        var found = [Int: Attachment]()
        await withTaskGroup(of: (Int, Attachment?).self) { group in
            var next = 0
            while next < min(atOnce, addresses.count) {
                let (at, address) = (next, addresses[next])
                group.addTask { (at, await one(address, session: session)) }
                next += 1
            }
            while let (at, file) = await group.next() {
                found[at] = file
                if next < addresses.count {
                    let (at, address) = (next, addresses[next])
                    group.addTask { (at, await one(address, session: session)) }
                    next += 1
                }
            }
        }
        var bytes = 0
        return addresses.indices.compactMap { at in
            guard let file = found[at] ?? nil, bytes + file.bytes.count <= allBytes else { return nil }
            bytes += file.bytes.count
            return file
        }
    }

    /// One picture, named as its address names it.
    private static func one(_ address: String, session: URLSession) async -> Attachment? {
        guard let url = URL(string: address) else { return nil }
        do {
            let (file, response) = try await session.download(for: URLRequest(url: url), delegate: HttpsOnly())
            defer { try? FileManager.default.removeItem(at: file) }
            guard let response = response as? HTTPURLResponse, response.statusCode == 200,
                response.url?.scheme == "https",
                let size = try file.resourceValues(forKeys: [.fileSizeKey]).fileSize, size <= eachBytes
            else { return nil }
            return try Attachment.image(try Data(contentsOf: file), named: name(address))
        } catch {
            return nil
        }
    }

    /// The last part of its address, of letters, digits, dots, dashes and
    /// underscores, without its extension: the picture's own bytes say
    /// which it is.
    static func name(_ address: String) -> String {
        let path = address.split(whereSeparator: { $0 == "?" || $0 == "#" }).first ?? ""
        let last = path.split(separator: "/").last ?? ""
        let kept = String(last.filter { $0.isASCII && ($0.isLetter || $0.isNumber || ".-_".contains($0)) }.prefix(80))
        let stem = kept.split(separator: ".", omittingEmptySubsequences: false).dropLast().joined(separator: ".")
        let name = kept.contains(".") ? stem : kept
        return name.isEmpty || name.hasPrefix(".") ? "picture" : name
    }
}

/// Every step of a picture's address stays on https.
private final class HttpsOnly: NSObject, URLSessionTaskDelegate, Sendable {
    func urlSession(
        _ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest
    ) async -> URLRequest? {
        request.url?.scheme == "https" ? request : nil
    }
}
