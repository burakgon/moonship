import Foundation

/// What is wanted of a computer that another one is connected with. That one
/// opens the way and hands the bytes on as they are: it reads none of them.
public struct ThroughRequest: Encodable, Hashable, Sendable {
    public enum Purpose: Hashable, Sendable {
        /// Its Moonship, as if the phone had reached it by itself: first
        /// come the bytes that say which installation it is.
        case terminal
        /// Its files, by SFTP.
        case files
        /// What one of its programs serves on this port.
        case web(UInt16)
        /// What that computer reaches there.
        case reach(FarPlace)
        /// Which programs serve something: one message, and the end.
        case servers
        /// Its simulators and emulators.
        case devices
    }

    /// As the computer in between calls it.
    public let computer: String
    public let purpose: Purpose

    /// The name goes into a command there: only one that a computer can be
    /// kept under is a name.
    public init(_ computer: String, _ purpose: Purpose) throws {
        guard Self.isName(computer) else { throw LinkFailure.invalid }
        if case .web(0) = purpose { throw LinkFailure.invalid }
        self.computer = computer
        self.purpose = purpose
    }

    /// Up to 48 letters, digits, dots, dashes and underscores of ASCII, of
    /// which the first is a letter or a digit: a word of its own in any
    /// shell, and never a switch.
    public static func isName(_ text: String) -> Bool {
        func plain(_ letter: Unicode.Scalar) -> Bool {
            ("a"..."z").contains(letter) || ("A"..."Z").contains(letter) || ("0"..."9").contains(letter)
        }
        let letters = text.unicodeScalars
        guard let first = letters.first, plain(first), letters.count <= 48 else { return false }
        return letters.allSatisfy { plain($0) || $0 == "." || $0 == "-" || $0 == "_" }
    }

    /// What it is called in the opening of a stream and in the command.
    public var what: String {
        switch purpose {
        case .terminal: "terminal"
        case .files: "files"
        case .web: "web"
        case .reach: "reach"
        case .servers: "servers"
        case .devices: "devices"
        }
    }

    private enum Key: String, CodingKey { case computer, what, host, port }

    public func encode(to encoder: any Encoder) throws {
        var list = encoder.container(keyedBy: Key.self)
        try list.encode(computer, forKey: .computer)
        try list.encode(what, forKey: .what)
        switch purpose {
        case .web(let port): try list.encode(port, forKey: .port)
        case .reach(let place):
            try list.encode(place.host, forKey: .host)
            try list.encode(place.port, forKey: .port)
        case .terminal, .files, .servers, .devices: break
        }
    }
}

/// Why a computer opened no way to another one: its own sentence for a
/// person, or nothing where it said none.
public struct WayRefused: LocalizedError, Equatable, Sendable {
    public let why: String
    public var errorDescription: String? { why.isEmpty ? nil : why }

    /// The last line of what was said: an account's shell may have said
    /// something before it, and a command begins with its own name.
    public init(_ said: String) {
        let lines = said.split(whereSeparator: \.isNewline).map { $0.trimmingCharacters(in: .whitespaces) }
        let last = lines.last { !$0.isEmpty } ?? ""
        let sentence = last.hasPrefix("moonship: ") ? String(last.dropFirst(10)) : last
        why = String(sentence.prefix(400))
    }
}
