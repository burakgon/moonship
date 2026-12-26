import Foundation

/// Where a computer is to connect to for a page that the phone shows by way
/// of it: a name, which that computer looks up, or an address, and the port.
public struct FarPlace: Codable, Hashable, Sendable {
    public let host: String
    public let port: UInt16

    public init(_ host: String, _ port: UInt16) throws {
        self.host = host
        self.port = port
        guard valid else { throw LinkFailure.invalid }
    }

    /// A page says it, and it becomes a word of a command where the computer
    /// is reached through another one: nothing else is a name or an address.
    public var valid: Bool {
        port > 0 && !host.hasPrefix("-") && (1...253).contains(host.utf8.count)
            && host.utf8.allSatisfy { letter in
                (UInt8(ascii: "a")...UInt8(ascii: "z")).contains(letter | 0x20)
                    || (UInt8(ascii: "0")...UInt8(ascii: "9")).contains(letter)
                    || [UInt8(ascii: "."), UInt8(ascii: "-"), UInt8(ascii: "_"), UInt8(ascii: ":")].contains(letter)
            }
    }

    /// Whether it is the computer itself: every name that ends in localhost
    /// is, which not every system knows.
    public var isOwn: Bool {
        let name = host.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: "."))
        return name == "localhost" || name.hasSuffix(".localhost")
    }

    /// What the computer answers before the first byte of the place comes.
    public enum Answer: UInt8, Sendable {
        /// This phone may open no web pages there.
        case refused = 0
        case stands = 1
        /// The name leads nowhere there.
        case unknown = 4
        /// Nothing answers there.
        case silent = 5
    }
}

/// What a computer answered that did not connect to a place.
public struct ReachFailure: Error, Equatable, Sendable {
    public let answer: FarPlace.Answer
    public init(_ answer: FarPlace.Answer) { self.answer = answer }
}
