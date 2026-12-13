import Compression
import Foundation

/// Independent blocks for Mac-to-phone terminal bytes only. The first
/// word is the original size, the second the transmitted size. Both are
/// network byte order. Equal sizes mean a literal block. No dictionary
/// survives a read, and sending never waits to fill the block.
struct TerminalBlock {
    static let maximum = 32 << 10
    static let headerSize = 8
    let plain: Int
    let wire: Int

    init(header: Data) throws {
        guard header.count == Self.headerSize else { throw LinkFailure.invalid }
        plain = try LinkMessage.size(header.prefix(4), maximum: Self.maximum)
        wire = try LinkMessage.size(header.suffix(4), maximum: plain)
    }

    static func encode(_ data: Data) throws -> Data {
        guard (1...maximum).contains(data.count) else { throw LinkFailure.overflow }
        var result = Data(capacity: headerSize + data.count)
        var size = UInt32(data.count).bigEndian
        withUnsafeBytes(of: &size) { result.append(contentsOf: $0) }
        let payload = compressed(data) ?? data
        size = UInt32(payload.count).bigEndian
        withUnsafeBytes(of: &size) { result.append(contentsOf: $0) }
        result.append(payload)
        return result
    }

    private static func compressed(_ data: Data) -> Data? {
        // Skip the codec on small echo and heartbeat messages. Keep
        // literals unless compression saves at least 1/8 of the data.
        guard data.count >= 384 else { return nil }
        var buffer = Data(count: data.count - data.count / 8)
        let count = buffer.withUnsafeMutableBytes { target in
            data.withUnsafeBytes { source -> Int in
                guard let to = target.bindMemory(to: UInt8.self).baseAddress,
                    let from = source.bindMemory(to: UInt8.self).baseAddress
                else { return 0 }
                return compression_encode_buffer(to, target.count, from, source.count, nil, COMPRESSION_LZ4_RAW)
            }
        }
        guard count > 0 else { return nil }
        buffer.count = count
        return buffer
    }

    func decode(_ data: Data) throws -> Data {
        guard data.count == wire else { throw LinkFailure.invalid }
        if plain == wire { return data }
        // The decoder can truncate at capacity. Reserve one extra byte
        // so an expansion larger than the declared size is rejected.
        var result = Data(count: plain + 1)
        let count = result.withUnsafeMutableBytes { target in
            data.withUnsafeBytes { source -> Int in
                guard let to = target.bindMemory(to: UInt8.self).baseAddress,
                    let from = source.bindMemory(to: UInt8.self).baseAddress
                else { return 0 }
                return compression_decode_buffer(to, target.count, from, source.count, nil, COMPRESSION_LZ4_RAW)
            }
        }
        guard count == plain else { throw LinkFailure.invalid }
        result.count = count
        return result
    }
}

extension DirectStream {
    public var terminalReadLimit: Int { usesTerminalBlocks ? TerminalBlock.maximum : 128 << 10 }

    public func terminalOutput(_ bytes: Data) throws -> Data {
        try usesTerminalBlocks ? TerminalBlock.encode(bytes) : bytes
    }

    public func receiveTerminalOutput() async throws -> Data {
        guard usesTerminalBlocks else { return try await receive() }
        let block = try TerminalBlock(header: await read(count: TerminalBlock.headerSize))
        return try block.decode(await read(count: block.wire))
    }
}
