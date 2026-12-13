import Foundation

/// A transfer starts with eight requests, then expands only after the peer
/// has moved at least 256 KiB. Unconsumed payload per direction stays at
/// or below one MiB, even if the very first reply arrives last.
enum TransferWindow {
    static let block = 32 * 1024
    static let reportingInterval = block * 8
    static func slots(_ completed: Int) -> Int { completed < reportingInterval ? 8 : 32 }
}

/// SFTP permits out-of-order replies and short reads away from EOF.
/// Keep each range outstanding once. Fill the tail of a short read before
/// extending the window. Only a contiguous prefix reaches the file.
struct FileReadWindow {
    private let limit: Int
    private var scheduled = 0
    private var missing: Range<Int>?
    private var eof: Int?
    private var buffered = [Int: (end: Int, data: Data)]()
    private(set) var received = 0

    init(limit: Int) throws {
        guard limit >= 0, limit < Int.max else { throw BridgeFailure.overflow }
        self.limit = limit
    }

    mutating func next(outstanding: Int) -> Range<Int>? {
        if let missing {
            self.missing = nil
            return missing
        }
        guard eof == nil, scheduled <= limit, outstanding + buffered.count < TransferWindow.slots(received) else {
            return nil
        }
        // Probe one byte past the permitted length. A directory listing
        // can be out of date or omit the size entirely.
        let start = scheduled
        scheduled += min(TransferWindow.block, limit - scheduled + 1)
        return start..<scheduled
    }

    mutating func accept(_ range: Range<Int>, bytes: Data?, consume: (Data) throws -> Void) throws {
        let start = range.lowerBound
        guard start >= received, !range.isEmpty, range.upperBound <= scheduled, buffered[start] == nil else {
            throw BridgeFailure.malformed
        }
        guard let bytes else {
            guard !buffered.keys.contains(where: { $0 >= start }) else { throw Self.changed }
            eof = min(eof ?? start, start)
            return
        }
        guard !bytes.isEmpty, bytes.count <= range.count else { throw BridgeFailure.malformed }
        guard bytes.count <= limit - start else { throw BridgeFailure.overflow }
        if let eof, start + bytes.count > eof { throw Self.changed }
        buffered[start] = (range.upperBound, bytes)
        while let part = buffered.removeValue(forKey: received) {
            try consume(part.data)
            received += part.data.count
            if received < part.end {
                missing = received..<part.end
                break
            }
        }
    }

    func verifyComplete() throws {
        guard received == eof, buffered.isEmpty, missing == nil else { throw Self.changed }
    }

    private static var changed: BridgeFailure {
        .remote(String(localized: "The file changed while downloading."))
    }
}
