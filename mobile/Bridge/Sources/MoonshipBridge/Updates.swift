import Foundation

// What can be brought up to date on a computer, its Moonship and its agents:
// what it tells of their versions, and the updates it keeps itself.

/// What a computer says it can do of this, beside its profiles. One of before
/// does not name what it cannot, and is never asked that.
public struct UpdateAbility: Sendable, Equatable {
    /// It tells the versions of its agents (0.26).
    public var versions: Bool
    /// It keeps the updates of its agents, and runs them one by one (0.42.2).
    public var agents: Bool
    /// It tells and updates its own Moonship, and that of the computers it
    /// leads to (0.47).
    public var moonship: Bool
    /// It has a list of MCP servers that a phone may see and change.
    public var servers: Bool

    public init(versions: Bool = false, agents: Bool = false, moonship: Bool = false, servers: Bool = false) {
        (self.versions, self.agents, self.moonship, self.servers) = (versions, agents, moonship, servers)
    }

    /// Out of the answer that lists its profiles; nil where that does not read.
    public init?(reading text: String) {
        guard let told = Loosely.object(text) else { return nil }
        func says(_ word: String) -> Bool { told[word] as? Bool == true }
        self.init(
            versions: says("agentVersions"), agents: says("agentUpdates"), moonship: says("moonshipUpdates"),
            servers: says("mcpServers"))
    }
}

/// What a computer does of itself about new versions (0.47): of its Moonship,
/// and of its agents.
public struct ByItself: Sendable, Equatable, Decodable {
    /// They are installed, only told of, or not looked for.
    public enum Mode: String, Sendable, Decodable { case install, check, off }
    public let moonship, agents: Mode

    public init(moonship: Mode, agents: Mode) { (self.moonship, self.agents) = (moonship, agents) }

    /// As one switch says it of both.
    public init(on: Bool) { self.init(moonship: on ? .install : .check, agents: on ? .install : .check) }

    /// As it answers whoever changed it.
    public init?(json text: String) {
        guard let told = try? JSONDecoder().decode(Self.self, from: Data(text.utf8)) else { return nil }
        self = told
    }

    /// Everything new installs there by itself.
    public var on: Bool { moonship == .install && agents == .install }

    public func brings(_ thing: UpdateThing) -> Bool { (thing.isMoonship ? moonship : agents) == .install }

    /// What the computer is told to do so.
    public var orders: [[String]] {
        [["by-itself", "moonship", moonship.rawValue], ["by-itself", "agents", agents.rawValue]]
    }
}

/// The version of a program on a computer, an agent's or Moonship's own, and
/// the newest there is, as that computer read them.
public struct VersionReading: Sendable, Equatable {
    public enum State: String, Sendable { case current, behind, unknown, missing }

    /// What Moonship itself is asked for by, as an agent is by its profile.
    public static let moonship = "moonship"

    /// The program, by which two profiles that run one are known.
    public var program = ""
    public var installed = "", newest = ""
    public var state = State.unknown
    /// What brings the newest, for the person where Moonship cannot run it.
    public var command = ""
    /// What brought the program there: "npm", "app", "nix".
    public var method = ""
    /// Moonship can bring the newest itself.
    public var runs = false
    /// The new version is laid beside the old one: nothing is waited for.
    public var beside = false
    /// Why something could not be told.
    public var said = ""

    public init(
        program: String = "", installed: String = "", newest: String = "", state: State = .unknown,
        command: String = "", method: String = "", runs: Bool = false, beside: Bool = false, said: String = ""
    ) {
        (self.program, self.installed, self.newest, self.state) = (program, installed, newest, state)
        (self.command, self.method, self.runs, self.beside, self.said) = (command, method, runs, beside, said)
    }

    /// A state it does not know is one that could not be told.
    public init?(json text: String) {
        guard let told = Loosely.object(text) else { return nil }
        func words(_ key: String) -> String { told[key] as? String ?? "" }
        self.init(
            program: words("program"), installed: words("installed"), newest: words("newest"),
            state: State(rawValue: words("state")) ?? .unknown, command: words("command"), method: words("method"),
            runs: told["runs"] as? Bool == true, beside: told["beside"] as? Bool == true, said: words("said"))
    }

    /// A newer one is out, and the computer can bring it by itself.
    public var updatable: Bool { state == .behind && runs }
}

/// An update that a computer keeps: from the moment it is asked for until
/// what came of it is put away.
public struct UpdateEntry: Sendable, Equatable, Identifiable {
    /// One that a later version names is an update for all this one knows.
    public enum Kind: String, Sendable { case update, install, moonship }

    public enum State: Sendable, Equatable {
        /// For so many agents at work that run the program.
        case waits(Int)
        /// For those before it.
        case queued
        case runs
        /// Its program asks something: the line, where it could be read.
        case asks(String)
        /// Nothing came from its program for so many minutes.
        case quiet(Int)
        case done
        /// With why.
        case failed(String)
        /// With what cut it off.
        case cut(String)

        /// Nothing of it is still to come.
        public var over: Bool {
            switch self {
            case .done, .failed, .cut: true
            default: false
            }
        }
        /// It did not begin yet.
        public var toBegin: Bool {
            switch self {
            case .waits, .queued: true
            default: false
            }
        }
        /// It is over, and what it was for is not done.
        public var undone: Bool { over && self != .done }
    }

    /// Its number on the computer that keeps it.
    public let id: UInt32
    public let kind: Kind
    /// Every profile that runs the program, the one it is updated as first.
    public let profiles: [String]
    public let title: String
    /// The version there was, and the one it brings: once done, the one that
    /// is there. Empty where not known.
    public let from, to: String
    /// The computer whose Moonship it is, by the name the one that keeps it
    /// has for that; empty for its own.
    public let on: String
    public let state: State
    /// Where it runs or ran, as long as that Terminal is there.
    public let terminal: TerminalID?
    /// How many agents still run the version before.
    public let kept: Int
    /// A window that is open there goes on in the version before, and takes the
    /// new one on by itself once nothing unsaved is open in it.
    public let windowWaits: Bool
    /// The computer began it of itself: nobody asked for it.
    public let byItself: Bool
    /// When it was over, by the computer's clock.
    public let at: Date?

    public init(
        id: UInt32, kind: Kind = .update, profiles: [String], title: String = "", from: String = "", to: String = "",
        on: String = "", state: State, terminal: TerminalID? = nil, kept: Int = 0, windowWaits: Bool = false,
        byItself: Bool = false, at: Date? = nil
    ) {
        (self.id, self.kind, self.profiles, self.on, self.state) = (id, kind, profiles, on, state)
        self.title = title.isEmpty ? profiles.first ?? "" : title
        (self.from, self.to, self.terminal, self.kept, self.windowWaits) = (from, to, terminal, kept, windowWaits)
        (self.byItself, self.at) = (byItself, at)
    }

    /// One a later version tells goes on, for all this one knows.
    init?(_ told: [String: Any]) {
        func words(_ key: String) -> String { told[key] as? String ?? "" }
        func count(_ key: String) -> Int { max(0, (told[key] as? NSNumber)?.intValue ?? 0) }
        guard let id = (told["id"] as? NSNumber)?.uint32Value, let state = told["state"] as? String else { return nil }
        let stands: State =
            switch state {
            case "waits": .waits(count("at_work"))
            case "queued": .queued
            case "asks": .asks(words("says"))
            case "quiet": .quiet(count("minutes"))
            case "done": .done
            case "failed": .failed(words("says"))
            case "cut": .cut(words("says"))
            default: .runs
            }
        let also = (told["profiles"] as? [Any] ?? []).compactMap { $0 as? String }
        let at = (told["at"] as? NSNumber)?.doubleValue ?? 0
        self.init(
            id: id, kind: Kind(rawValue: words("kind")) ?? .update,
            profiles: also.isEmpty ? [words("profile")].filter { !$0.isEmpty } : also, title: words("title"),
            from: words("from"), to: words("to"), on: words("on"), state: stands,
            terminal: (told["terminal"] as? NSNumber)?.uint32Value, kept: count("kept"),
            windowWaits: words("window") == "waits", byItself: told["by_itself"] as? Bool == true,
            at: at > 0 ? Date(timeIntervalSince1970: at) : nil)
    }

    /// It came by itself: its row says when, until the next one.
    public var stands: Bool { byItself && state == .done }

    /// All that a computer keeps, in the order they are run; what does not
    /// read is left out.
    public static func book(reading text: String) -> [UpdateEntry] {
        guard !text.isEmpty, let told = try? JSONSerialization.jsonObject(with: Data(text.utf8)) as? [Any] else {
            return []
        }
        return told.compactMap { ($0 as? [String: Any]).flatMap(UpdateEntry.init) }
    }

    /// Whether it is of one of these profiles' program.
    public func of(_ ids: [String]) -> Bool { kind == .update && profiles.contains(where: ids.contains) }
}

/// What a computer is asked to bring up to date: a word of `start`.
public struct UpdateOrder: Sendable, Equatable {
    public let kind: UpdateEntry.Kind
    /// Every profile that runs the program, the one it is updated as first.
    public let profiles: [String]
    public let title, from, to: String
    public let beside: Bool
    /// The computer whose Moonship it is, as the one that is asked calls it;
    /// empty: its own.
    public let on: String

    /// A program of an agent, with every profile that runs it.
    public init(profiles: [String], title: String, reading: VersionReading) {
        (kind, self.profiles, self.title, on) = (.update, profiles, title, "")
        (from, to, beside) = (reading.installed, reading.newest, reading.beside)
    }

    /// Moonship: of the computer that is asked, or of another one of its own.
    public init(moonship reading: VersionReading, title: String = "Moonship", on name: String = "") {
        (kind, profiles, self.title, on) = (.moonship, [VersionReading.moonship], title, name)
        (from, to, beside) = (reading.installed, reading.newest, false)
    }

    /// As the computer reads it.
    public var word: String {
        var told: [String: Any] = ["kind": kind.rawValue, "profile": profiles.first ?? "", "title": title]
        for (key, value) in [("from", from), ("to", to), ("on", on)] where !value.isEmpty { told[key] = value }
        if profiles.count > 1 { told["profiles"] = profiles }
        if beside { told["beside"] = true }
        let data = try? JSONSerialization.data(withJSONObject: told, options: [.sortedKeys, .withoutEscapingSlashes])
        return data.map { String(decoding: $0, as: UTF8.self) } ?? ""
    }
}

/// One thing that is kept up to date on a computer: its Moonship, or a program
/// of an agent with every profile that runs it.
public struct UpdateThing: Sendable, Equatable, Identifiable {
    /// The first of its profiles, or `VersionReading.moonship`; that of a
    /// computer it leads to has the name of that one behind it.
    public let id: String
    /// Those that run the program; none of Moonship's own.
    public let profiles: [AgentProfile]
    public let reading: VersionReading
    /// Its update, where one is under way or what came of it is told yet.
    public let entry: UpdateEntry?

    public init(moonship reading: VersionReading, entry: UpdateEntry? = nil) {
        (id, profiles, self.reading, self.entry) = (VersionReading.moonship, [], reading, Self.told(entry, reading))
    }

    public init(_ profiles: [AgentProfile], reading: VersionReading, entry: UpdateEntry? = nil) {
        (id, self.profiles, self.reading) = (profiles.first?.id ?? "", profiles, reading)
        self.entry = Self.told(entry, reading)
    }

    /// One that is done says no more once a newer version is out than the one
    /// it brought: what was read since is no longer the version of before.
    private static func told(_ entry: UpdateEntry?, _ reading: VersionReading) -> UpdateEntry? {
        let anew = entry.map { !$0.from.isEmpty && $0.from != reading.installed } ?? false
        return entry?.state == .done && reading.state == .behind && anew ? nil : entry
    }

    /// What is only known by its update: an agent on its way to the computer,
    /// or the Moonship of one that this phone is not connected with.
    public init(known entry: UpdateEntry) {
        (reading, self.entry) = (VersionReading(), entry)
        if entry.kind == .moonship {
            (id, profiles) = (VersionReading.moonship + "@" + entry.on, [])
        } else {
            let agent = entry.profiles.first ?? ""
            (id, profiles) = (agent, [AgentProfile(id: agent, agent: agent, title: entry.title)])
        }
    }

    public var isMoonship: Bool { profiles.isEmpty }
    /// The computer whose Moonship it is, where that is not the one it is
    /// listed of.
    public var elsewhere: String? { isMoonship && id != VersionReading.moonship ? entry?.on : nil }

    /// By its agent where several profiles run it, as the computer calls it.
    public var title: String {
        guard let first = profiles.first else { return "Moonship" }
        return profiles.count > 1 ? AgentName.title(first.agent) : first.title
    }

    /// A newer version is out that is not there yet.
    public var behind: Bool { reading.state == .behind && entry?.state != .done }
    public var underWay: Bool { entry.map { !$0.state.over } ?? false }

    /// Whether it needs the person: it asks something or did not go through,
    /// or it is behind and its computer, which does so much of `itself`, does
    /// not bring it.
    public func needs(_ itself: ByItself?) -> Bool {
        switch entry?.state {
        case .asks?, .quiet?: entry?.byItself == false
        case .failed?, .cut?: true
        case .waits?, .queued?, .runs?: false
        case .done?, nil: behind && !(reading.runs && itself?.brings(self) == true)
        }
    }

    /// What asks for its update.
    public var order: UpdateOrder {
        isMoonship
            ? UpdateOrder(moonship: reading)
            : UpdateOrder(profiles: profiles.map(\.id), title: title, reading: reading)
    }

    /// The agents of a computer, each program once, in the order it has its
    /// profiles in. Left out is what is not installed and what it told
    /// nothing of.
    public static func agents(
        _ profiles: [AgentProfile], readings: [String: VersionReading], book: [UpdateEntry]
    ) -> [UpdateThing] {
        var programs = [(name: String, profiles: [AgentProfile], reading: VersionReading)]()
        for profile in profiles {
            guard let reading = readings[profile.id], reading.state != .missing else { continue }
            if !reading.program.isEmpty, let at = programs.firstIndex(where: { $0.name == reading.program }) {
                programs[at].profiles.append(profile)
            } else {
                programs.append((reading.program, [profile], reading))
            }
        }
        return programs.map { program in
            let ids = program.profiles.map(\.id)
            return UpdateThing(program.profiles, reading: program.reading, entry: book.last { $0.of(ids) })
        }
    }

    /// As a page has them: first what is behind or under way, and in each
    /// part Moonship before the agents. What came by itself is among the rest.
    public static func inOrder(_ things: [UpdateThing]) -> [UpdateThing] {
        func place(_ thing: UpdateThing) -> Int {
            (thing.behind || thing.entry?.stands == false ? 0 : 2) + (thing.isMoonship ? 0 : 1)
        }
        return things.enumerated().sorted { (place($0.element), $0.offset) < (place($1.element), $1.offset) }
            .map(\.element)
    }
}

/// A computer's JSON, read as far as it can be.
private enum Loosely {
    static func object(_ text: String) -> [String: Any]? {
        (try? JSONSerialization.jsonObject(with: Data(text.utf8))) as? [String: Any]
    }
}

extension Request {
    /// It asks for a version, which the computer may have to find out first.
    var readsVersions: Bool { if case .versions = self { true } else { false } }
    /// It is about the alerts that a computer sends to closed phones.
    var asksForAlerts: Bool { if case .list(let words) = self { words.first == "alerts" } else { false } }
}
