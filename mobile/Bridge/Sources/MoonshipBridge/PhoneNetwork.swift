import Foundation
import MoonshipLink

/// What this phone tells a computer: who it is, and what is to change there.
/// Told once on every connection, by which the computer knows whose that is,
/// and again whenever a person presses something. The computer answers with
/// what the phone reaches through it. Both are JSON with their length before
/// them, on a stream of their own.
public struct NetworkQuestion: Encodable, Equatable, Sendable {
    public struct Phone: Encodable, Equatable, Sendable {
        public enum Kind: String, Encodable, Sendable { case phone, fold, tablet }

        /// 32 hexadecimal digits, made once for this installation of the app.
        public let id: String
        /// The one a person gave the phone here, else its model's.
        public let name: String
        public let model: String
        public let kind: Kind
        public let system, app: String
        /// The public halves of the keys that the app has for all computers:
        /// as a line of OpenSSH, and as X9.63 in Base64.
        public let key, direct: String
        /// By which it is known on the road (ADR-0087), and comes in from then
        /// on.
        public let link: String?

        public init(
            id: String, name: String, model: String, kind: Kind, system: String, app: String, key: String,
            direct: String, link: String? = nil
        ) {
            self.id = id
            self.name = name
            self.model = model
            self.kind = kind
            self.system = system
            self.app = app
            self.key = key
            self.direct = direct
            self.link = link
        }

        public static func isID(_ text: String) -> Bool {
            text.utf8.count == 32 && text.utf8.allSatisfy { (48...57).contains($0) || (97...102).contains($0) }
        }
    }

    public enum Change: Encodable, Equatable, Sendable {
        /// These computers are on this phone too.
        case use([String])
        /// All of them are, also one that is added there later.
        case useAll
        case leave([String])
        /// What the phone is called.
        case name(String)
        /// To what an agent asked for.
        case answer(UInt64, yes: Bool)
        /// The phone was removed there and is to be known again: only where a
        /// person pressed that.
        case join
        /// A person took the computer from the phone: it is to forget the
        /// phone too.
        case forget

        private enum Key: String, CodingKey { case use, leave, name, answer, yes, join, forget }

        public func encode(to encoder: any Encoder) throws {
            var list = encoder.container(keyedBy: Key.self)
            switch self {
            case .use(let names): try list.encode(names, forKey: .use)
            case .useAll: try list.encode("all", forKey: .use)
            case .leave(let names): try list.encode(names, forKey: .leave)
            case .name(let name): try list.encode(name, forKey: .name)
            case .answer(let id, let yes):
                try list.encode(id, forKey: .answer)
                try list.encode(yes, forKey: .yes)
            case .join: try list.encode(true, forKey: .join)
            case .forget: try list.encode(true, forKey: .forget)
            }
        }
    }

    private let network = 1
    public let phone: Phone
    public let changes: [Change]

    private enum Key: String, CodingKey {
        case network, phone
        case changes = "do"
    }

    public init(_ phone: Phone, _ changes: [Change] = []) {
        self.phone = phone
        self.changes = changes
    }

    public func encode(to encoder: any Encoder) throws {
        var list = encoder.container(keyedBy: Key.self)
        try list.encode(network, forKey: .network)
        try list.encode(phone, forKey: .phone)
        if !changes.isEmpty { try list.encode(changes, forKey: .changes) }
    }
}

/// What the computer answers. A member, or a word in a member, that this app
/// does not know is read past, so that a later computer is understood. What
/// has to be there and is not makes the whole answer unreadable: it is never
/// taken for "none".
public struct NetworkAnswer: Decodable, Equatable, Sendable {
    /// More than this is no answer.
    public static let limit = 256 << 10

    /// One that a later computer names otherwise is a desktop.
    public enum Kind: String, Sendable { case laptop, desktop, server }
    public enum Standing: String, Sendable {
        /// The computer in between is connected with it.
        case online
        /// It is to be connected, and that computer tries. Also what it is
        /// in a word that this app does not know.
        case away
        /// A person disconnected it there.
        case off
    }

    /// The computer that answers.
    public struct Here: Decodable, Equatable, Sendable {
        /// Which installation it is, as its greeting says too.
        public let id: Data?
        public let name, system, moonship: String
        public let kind: Kind
        /// Where it is found on the road from now on. Nil says nothing: it is
        /// told the next time.
        public let link: RoadWay?
    }

    /// This phone, as the computer keeps it.
    public struct You: Decodable, Equatable, Sendable {
        public let name: String
        /// All its computers are on this phone, also one that comes later.
        public let all: Bool
    }

    /// A computer that the one that answers is connected with.
    public struct Neighbour: Decodable, Equatable, Sendable, Identifiable {
        /// How it is called in a way through the other one.
        public let name: String
        /// Which installation it is; nil for one that was never reached.
        public let installation: Data?
        /// How it is called where a person reads it.
        public let title: String
        public let system, moonship: String
        public let kind: Kind
        public let standing: Standing
        /// Why it is not connected, in a sentence.
        public let why: String
        /// It is on this phone.
        public let yours: Bool
        public var id: String { name }
    }

    /// An agent asks for a change, and a person has to say yes.
    public struct Ask: Decodable, Hashable, Sendable, Identifiable {
        public let id: UInt64
        /// The agent, and the project it works in.
        public let by, project: String
        /// The phone it is about, and whether that is this one.
        public let phone: String
        public let you: Bool
        /// The computers it would have then, and would have no more, by the
        /// names that ways through them go by.
        public let adds, leaves: [String]
        /// It would have all of them, also one that comes later.
        public let all: Bool
    }

    /// Something that was asked for and did not come to be.
    public struct Failure: Decodable, Equatable, Sendable {
        public let what, computer, why: String
    }

    /// Another one with every change that concerns a phone. A lower one is as
    /// new as a higher one.
    public let revision: UInt64
    public let here: Here
    /// What the computer knows of this phone; nil where it was removed there,
    /// though it can still sign in.
    public let known: Known?
    public let asks: [Ask]
    public let failed: [Failure]

    public struct Known: Equatable, Sendable {
        public let you: You
        public let computers: [Neighbour]
    }

    private enum Key: String, CodingKey { case network, revision, here, you, computers, asks, failed }

    public init(from decoder: any Decoder) throws {
        let list = try decoder.container(keyedBy: Key.self)
        // A later one goes on saying what this one reads.
        guard try list.decode(Int.self, forKey: .network) >= 1 else { throw BridgeFailure.malformed }
        revision = try list.decode(UInt64.self, forKey: .revision)
        here = try list.decode(Here.self, forKey: .here)
        switch (list.contains(.you), list.contains(.computers)) {
        case (false, false): known = nil
        case (true, true):
            // Each name is that of one computer: another entry with it could
            // only lead to the same.
            var names = Set<String>()
            let rows = try list.decode(Lossy<Neighbour>.self, forKey: .computers).items
            known = Known(
                you: try list.decode(You.self, forKey: .you),
                computers: rows.filter { names.insert($0.name).inserted })
        default: throw BridgeFailure.malformed
        }
        asks = (try? list.decode(Lossy<Ask>.self, forKey: .asks))?.items ?? []
        failed = (try? list.decode(Lossy<Failure>.self, forKey: .failed))?.items ?? []
    }

    public init(reading message: Data) throws {
        guard message.count <= Self.limit, let read = try? JSONDecoder().decode(Self.self, from: message) else {
            throw BridgeFailure.malformed
        }
        self = read
    }
}

extension LinkMessage {
    /// The message that a command wrote: an account's shell may have said
    /// something before it, and nothing comes after it. It is where a length
    /// and that many bytes of JSON reach exactly to the end.
    static func written(_ bytes: Data) throws -> Data {
        let all = [UInt8](bytes)
        for start in all.indices where all.count - start > 4 {
            let length = all[start..<start + 4].reduce(0) { $0 << 8 | Int($1) }
            guard length == all.count - start - 4, [UInt8(ascii: "{"), UInt8(ascii: "[")].contains(all[start + 4])
            else { continue }
            return Data(all[(start + 4)...])
        }
        throw BridgeFailure.malformed
    }
}

extension NetworkAnswer.Here {
    private enum Key: String, CodingKey { case id, name, kind, system, moonship, link }

    public init(from decoder: any Decoder) throws {
        let list = try decoder.container(keyedBy: Key.self)
        name = try list.shown(.name)
        link = try? list.decode(RoadWay.self, forKey: .link)
        id = list.installation(.id)
        kind = list.word(.kind) ?? .desktop
        system = list.text(.system)
        moonship = list.text(.moonship)
    }
}

extension NetworkAnswer.You {
    private enum Key: String, CodingKey { case name, all }

    public init(from decoder: any Decoder) throws {
        let list = try decoder.container(keyedBy: Key.self)
        name = try list.shown(.name)
        all = list.flag(.all)
    }
}

extension NetworkAnswer.Neighbour {
    private enum Key: String, CodingKey { case name, id, title, kind, system, moonship, state, why, yours }

    public init(from decoder: any Decoder) throws {
        let list = try decoder.container(keyedBy: Key.self)
        name = try list.decode(String.self, forKey: .name)
        guard ThroughRequest.isName(name) else { throw BridgeFailure.malformed }
        installation = list.installation(.id)
        let title = list.text(.title)
        self.title = title.isEmpty ? name : title
        kind = list.word(.kind) ?? .desktop
        system = list.text(.system)
        moonship = list.text(.moonship)
        standing = list.word(.state) ?? .away
        why = list.text(.why)
        yours = list.flag(.yours)
    }
}

extension NetworkAnswer.Ask {
    private enum Key: String, CodingKey { case id, by, project, phone, you, adds, leaves, all }

    public init(from decoder: any Decoder) throws {
        let list = try decoder.container(keyedBy: Key.self)
        id = try list.decode(UInt64.self, forKey: .id)
        by = list.text(.by)
        project = list.text(.project)
        phone = list.text(.phone)
        you = list.flag(.you)
        // A person says yes to what is read here: where that cannot be read
        // whole there is nothing to say yes to.
        adds = try list.decodeIfPresent([String].self, forKey: .adds) ?? []
        leaves = try list.decodeIfPresent([String].self, forKey: .leaves) ?? []
        all = list.flag(.all)
        guard all || !adds.isEmpty || !leaves.isEmpty, you || !phone.isEmpty else { throw BridgeFailure.malformed }
    }
}

extension NetworkAnswer.Failure {
    private enum Key: String, CodingKey { case what, computer, why }

    public init(from decoder: any Decoder) throws {
        let list = try decoder.container(keyedBy: Key.self)
        what = list.text(.what)
        computer = list.text(.computer)
        why = try list.shown(.why)
    }
}

extension KeyedDecodingContainer {
    /// A line for a person: without what could turn it round or break it.
    fileprivate func text(_ key: Key) -> String {
        let told = (try? decodeIfPresent(String.self, forKey: key)) ?? ""
        let plain = told.unicodeScalars.filter { scalar in
            !scalar.properties.isBidiControl && scalar.properties.generalCategory != .control
                && scalar.properties.generalCategory != .lineSeparator
                && scalar.properties.generalCategory != .paragraphSeparator
        }
        return String(String(String.UnicodeScalarView(plain)).trimmingCharacters(in: .whitespaces).prefix(400))
    }

    /// One that has to be there.
    fileprivate func shown(_ key: Key) throws -> String {
        let told = text(key)
        guard !told.isEmpty else { throw BridgeFailure.malformed }
        return told
    }

    fileprivate func flag(_ key: Key) -> Bool { (try? decodeIfPresent(Bool.self, forKey: key)) == true }

    /// A word of a known set; nil for one that is not in it.
    fileprivate func word<Word: RawRepresentable<String>>(_ key: Key) -> Word? { Word(rawValue: text(key)) }

    fileprivate func installation(_ key: Key) -> Data? {
        guard let bytes = Data(digits: text(key)), bytes.count == 16 else { return nil }
        return bytes
    }
}
