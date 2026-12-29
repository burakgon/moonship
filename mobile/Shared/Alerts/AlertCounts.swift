import Foundation

/// The counts of the boxes that were opened, for each computer's key. The
/// service could hand one over again days later: one that comes twice, or
/// late, is taken for one that no key opens. The system may run the extension
/// twice at once, so a count is looked up and written down in one step.
struct AlertCounts: Sendable {
    let folder: URL

    /// In microseconds. Apple tries a phone that is off for a day at most.
    static let late: UInt64 = 25 * 3600 * 1_000_000

    /// Whether this is the first box with that count of the computer that
    /// knows this phone as `phone`, and not late: then it is written down.
    /// `now`: by that computer's clock. What was kept for a computer that is
    /// not among `phones` goes. Where nothing can be kept, none is the first.
    func take(_ count: UInt64, of phone: String, at now: Date, keeping phones: Set<String>) -> Bool {
        let files = FileManager.default
        try? files.createDirectory(at: folder, withIntermediateDirectories: true)
        let lock = folder.appending(path: "lock")
        let held = open(lock.path, O_CREAT | O_RDWR | O_CLOEXEC, 0o600)
        guard held >= 0 else { return false }
        defer { close(held) }
        var tries = 0
        while flock(held, LOCK_EX | LOCK_NB) != 0 {
            tries += 1
            guard tries < 500 else { return false }
            usleep(10_000)
        }
        for name in (try? files.contentsOfDirectory(atPath: folder.path)) ?? []
        where name != lock.lastPathComponent && !phones.contains(name) {
            try? files.removeItem(at: folder.appending(path: name))
        }
        let place = folder.appending(path: phone)
        var seen = Seen()
        if files.fileExists(atPath: place.path) {
            guard let kept = try? Data(contentsOf: place) else { return false }
            seen = Seen(kept)
        }
        let first = seen.take(count, at: UInt64(max(0, now.timeIntervalSince1970) * 1_000_000))
        do { try seen.data.write(to: place, options: .atomic) } catch { return false }
        return first
    }

    /// What is kept for one key: eight bytes for each number.
    struct Seen: Equatable {
        /// The highest count let go of: whatever is not above it is late,
        /// also after somebody set the phone's clock back.
        private(set) var floor: UInt64 = 0
        private(set) var counts = [UInt64]()

        init(_ data: Data = Data()) {
            guard data.count >= 8 else { return }
            let numbers = stride(from: 0, to: data.count - 7, by: 8).map { at in
                data.dropFirst(at).prefix(8).reduce(UInt64(0)) { $0 << 8 | UInt64($1) }
            }
            floor = numbers[0]
            counts = Array(numbers.dropFirst())
        }

        var data: Data {
            Data(([floor] + counts).flatMap { number in withUnsafeBytes(of: number.bigEndian) { Array($0) } })
        }

        mutating func take(_ count: UInt64, at now: UInt64) -> Bool {
            guard count > floor, !counts.contains(count) else { return false }
            let from = now > AlertCounts.late ? now - AlertCounts.late : 0
            counts.append(count)
            floor = max(floor, counts.filter { $0 < from }.max() ?? 0)
            counts.removeAll { $0 < from }
            return count >= from
        }
    }
}
