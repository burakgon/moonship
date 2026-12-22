import Foundation

public struct SharedSurface: Codable, Sendable, Equatable, Identifiable {
    public enum Kind: String, Sendable, Codable { case display, window, browser, simulator }
    public let id: String
    public let kind: Kind
    public let name: String
    public let title: String
    public let width: Int
    public let height: Int

    public init(id: String, kind: Kind, name: String, title: String, width: Int, height: Int) {
        self.id = id
        self.kind = kind
        self.name = name
        self.title = title
        self.width = width
        self.height = height
    }
    public var valid: Bool {
        !id.isEmpty && id.utf8.count <= 128 && !name.isEmpty && name.utf8.count <= 1024 && title.utf8.count <= 4096
            && (1...32768).contains(width) && (1...32768).contains(height)
    }
}

public struct ScreenCatalog: Codable, Sendable {
    public enum State: String, Codable, Sendable { case off, permission, available }
    public let state: State
    public let allowsInput: Bool
    public let sources: [SharedSurface]
    public init(state: State, allowsInput: Bool = false, sources: [SharedSurface] = []) {
        self.state = state
        self.allowsInput = allowsInput
        self.sources = sources
    }
    public var valid: Bool {
        sources.count <= 512 && sources.allSatisfy(\.valid) && Set(sources.map(\.id)).count == sources.count
    }
}

public enum LiveQuality: String, Codable, Sendable, CaseIterable {
    case adaptive, sharp, lowData
    public var edge: Int {
        switch self {
        case .adaptive: 1600
        case .sharp: 2048
        case .lowData: 960
        }
    }
    public var rate: Int { self == .lowData ? 30 : 60 }
    public var bits: Int {
        switch self {
        case .adaptive: 6_000_000
        case .sharp: 12_000_000
        case .lowData: 1_800_000
        }
    }
}

public struct VideoRequest: Codable, Sendable {
    public let source: String
    public let quality: LiveQuality
    public let idleSignals: Bool?
    /// Identifies one viewer across transport changes. This is not an
    /// input capability. Input always needs the newly issued capture ID.
    public let viewer: UUID?
    public init(source: String, quality: LiveQuality, idleSignals: Bool = false, viewer: UUID? = nil) {
        self.viewer = viewer
        self.idleSignals = idleSignals ? true : nil
        self.source = source
        self.quality = quality
    }
}

public struct VideoHeader: Codable, Sendable {
    public let id: UUID
    public let width: Int
    public let height: Int
    public let rate: Int
    public let allowsInput: Bool
    public private(set) var idleSignals: Bool?

    public func negotiating(_ request: VideoRequest) -> Self {
        var copy = self
        copy.idleSignals = request.idleSignals == true ? true : nil
        return copy
    }

    public init(width: Int, height: Int, rate: Int, allowsInput: Bool) {
        id = UUID()
        self.width = width
        self.height = height
        self.rate = rate
        self.allowsInput = allowsInput
    }
    public var valid: Bool {
        (16...2048).contains(width) && width % 2 == 0 && (16...2048).contains(height) && height % 2 == 0
            && (1...60).contains(rate)
    }
}

extension Data {
    fileprivate mutating func put<T: FixedWidthInteger>(_ value: T) {
        Swift.withUnsafeBytes(of: value.bigEndian) { append(contentsOf: $0) }
    }
}

/// An ordered access unit with four-byte AVCC lengths. SPS and PPS
/// accompany every keyframe. Sequence numbers are also the receiver's
/// cumulative acknowledgements. No wall-clock synchronization required.
public struct VideoFrame: Sendable, Equatable {
    public static let maximum = 6 << 20
    public let number: UInt64
    public let micros: UInt64
    public let setup: [Data]
    public let payload: Data
    public init(number: UInt64, micros: UInt64, setup: [Data], payload: Data) {
        self.number = number
        self.micros = micros
        self.setup = setup
        self.payload = payload
    }

    public var acknowledgement: Data { Swift.withUnsafeBytes(of: number.bigEndian) { Data($0) } }

    public func encode() throws -> Data {
        let size = 17 + setup.reduce(0) { $0 + 2 + $1.count } + payload.count
        guard (1...Self.maximum).contains(size), number > 0, payload.count >= 5,
            setup.isEmpty || (2...8).contains(setup.count), setup.allSatisfy({ (1...8192).contains($0.count) })
        else { throw LinkFailure.overflow }
        var data = Data()
        data.reserveCapacity(size + 4)
        data.put(UInt32(size))
        data.put(number)
        data.put(micros)
        data.append(UInt8(setup.count))
        for parameter in setup {
            data.put(UInt16(parameter.count))
            data.append(parameter)
        }
        data.append(payload)
        return data
    }

    public static func decode(_ data: Data) throws -> Self {
        guard (22...maximum).contains(data.count) else { throw LinkFailure.invalid }
        var cursor = 0
        func pop<T: FixedWidthInteger>(_ type: T.Type) throws -> T {
            guard MemoryLayout<T>.size <= data.count - cursor else { throw LinkFailure.invalid }
            let value = data.withUnsafeBytes { $0.loadUnaligned(fromByteOffset: cursor, as: type) }
            cursor += MemoryLayout<T>.size
            return T(bigEndian: value)
        }
        func read(_ count: Int) throws -> Data {
            guard count > 0, count <= data.count - cursor else { throw LinkFailure.invalid }
            defer { cursor += count }
            return data.subdata(in: (data.startIndex + cursor)..<(data.startIndex + cursor + count))
        }
        let number = try pop(UInt64.self)
        let micros = try pop(UInt64.self)
        let parameters = try Int(pop(UInt8.self))
        guard number > 0, parameters == 0 || (2...8).contains(parameters) else { throw LinkFailure.invalid }
        var setup = [Data]()
        for _ in 0..<parameters {
            let size = try Int(pop(UInt16.self))
            guard size <= 8192 else { throw LinkFailure.overflow }
            setup.append(try read(size))
        }
        let start = cursor
        var units = 0
        while cursor < data.count {
            let length = try Int(pop(UInt32.self))
            guard length > 0, length <= data.count - cursor, units < 4096 else { throw LinkFailure.invalid }
            cursor += length
            units += 1
        }
        guard units > 0 else { throw LinkFailure.invalid }
        cursor = start
        return Self(number: number, micros: micros, setup: setup, payload: try read(data.count - start))
    }
}

public struct ControlPacket: Codable, Sendable, Equatable {
    public enum Kind: String, Codable, Sendable {
        case click, doubleClick, alternateClick, move, scroll, drag, type, key
    }
    public enum Key: String, Codable, Sendable, CaseIterable {
        case enter, escape, delete, tab, up, down, left, right, space, copy, paste, undo, selectAll
    }
    public let kind: Kind
    public let x: Double
    public let y: Double
    public let dx: Double
    public let dy: Double
    public let text: String
    public let key: Key?
    public init(
        _ kind: Kind, x: Double = 0.5, y: Double = 0.5, dx: Double = 0, dy: Double = 0, text: String = "",
        key: Key? = nil
    ) {
        self.kind = kind
        self.x = x
        self.y = y
        self.dx = dx
        self.dy = dy
        self.text = text
        self.key = key
    }
    public var valid: Bool {
        guard (0...1).contains(x), (0...1).contains(y), dx.isFinite, dy.isFinite else { return false }
        switch kind {
        case .drag: return (0...1).contains(dx) && (0...1).contains(dy)
        case .scroll: return abs(dx) <= 1200 && abs(dy) <= 1200
        case .key: return key != nil
        case .type: return !text.isEmpty && text.utf16.count <= Self.longestText && !text.utf8.contains(0)
        default: return true
        }
    }

    /// The most UTF-16 units one message types.
    public static let longestText = 512
}

extension String {
    /// This text in parts of no more than `limit` UTF-16 units, for a message
    /// or a key event that takes no more. A character stays whole, unless it
    /// alone is longer: such a one is parted between its scalars.
    public func parts(atMost limit: Int) -> [String] {
        var parts = [String]()
        var part = ""
        func add(_ piece: String) {
            if !part.isEmpty, part.utf16.count + piece.utf16.count > limit {
                parts.append(part)
                part = ""
            }
            part += piece
        }
        for character in self {
            if character.utf16.count > limit {
                for scalar in character.unicodeScalars { add(String(scalar)) }
            } else {
                add(String(character))
            }
        }
        return part.isEmpty ? parts : parts + [part]
    }
}

/// What the Mac answers to each control message, one byte.
public enum ControlReceipt: UInt8, Sendable {
    /// Not done, and nothing after it will be: the window is covered or gone,
    /// or has another shape than its picture.
    case refused = 0
    case done = 1
    /// Another device took control. A phone from before this one takes it for
    /// a refusal, and stops as it should.
    case taken = 2
}
