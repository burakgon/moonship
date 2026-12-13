import Foundation
import Synchronization

/// Pairs can opt in to a zero-length idle record after the first picture.
/// Each idle record is acknowledged with a zero frame number. This stays
/// outside the H.264 decoder and the count of presented frames.
public final class VideoReader: Sendable {
    private final class Progress: Sendable {
        let last = Mutex<ContinuousClock.Instant?>(nil)
    }

    private let stream: DirectStream
    private let progress: Progress?
    private let budget: Duration
    private let timer: Task<Void, Never>?
    private static let idle = Data(repeating: 0, count: 4)
    private static let receipt = Data(repeating: 0, count: 8)

    public init(stream: DirectStream, header: VideoHeader, roundTrip: Duration? = nil) {
        self.stream = stream
        let budget = max(.milliseconds(1050), min(.seconds(4), (roundTrip ?? .zero) * 4 + .milliseconds(500)))
        self.budget = budget
        guard header.idleSignals == true else {
            progress = nil
            timer = nil
            return
        }
        let progress = Progress()
        self.progress = progress
        // One sleeper for the whole stream. Static screens produce an
        // idle record every 250–500 ms. Allow slack for longer paths.
        timer = Task.detached(priority: .userInitiated) {
            var delay = budget
            while !Task.isCancelled {
                do { try await Task.sleep(for: delay) } catch { return }
                guard !Task.isCancelled, stream.active else { return }
                guard let last = progress.last.withLock({ $0 }) else { continue }
                delay = budget - last.duration(to: .now)
                if delay <= .zero {
                    stream.close()
                    return
                }
            }
        }
    }

    deinit { timer?.cancel() }

    /// After a missed idle signal, a viewer may preflight an authenticated
    /// channel without requesting a capture. Keep reading the old channel.
    /// Any progress, including part of a single picture, cancels the switch.
    /// The independent timeout above still applies if no path responds.
    public func alternative<Path: Sendable>(
        _ prepare: @Sendable (Duration) async throws -> Path
    ) async throws -> Path? {
        guard let progress else { return nil }
        let check = max(.milliseconds(530), budget / 2)
        let grace = budget * 3 / 5
        var delay = check
        while stream.active && !Task.isCancelled {
            try await Task.sleep(for: delay)
            guard stream.active else { break }
            delay = check
            guard let mark = progress.last.withLock({ $0 }) else { continue }
            let age = mark.duration(to: .now)
            if age < check {
                delay = check - age
                continue
            }
            let remaining = budget - age
            guard remaining > .milliseconds(15) else { continue }
            guard let candidate = try? await prepare(remaining) else { continue }
            try await Task.sleep(until: mark + grace, clock: .continuous)
            guard !Task.isCancelled, stream.active else { break }
            if progress.last.withLock({ $0 == mark }) { return candidate }
        }
        return nil
    }

    /// The length and body can both arrive in fragments. Return a
    /// complete first chunk directly, without copying typical frames.
    private func readExactly(_ count: Int, progress: Progress) async throws -> Data {
        var bytes = try await stream.receive(maximum: count)
        progress.last.withLock { $0 = .now }
        if bytes.count < count {
            bytes.reserveCapacity(count)
            while bytes.count < count {
                bytes.append(try await stream.receive(maximum: count - bytes.count))
                progress.last.withLock { $0 = .now }
            }
        }
        return bytes
    }

    /// Only the active stream reader calls next(). The first complete
    /// frame has its own startup deadline. Keep an old peer's framing
    /// intact when it did not negotiate idle records.
    public func next() async throws -> VideoFrame {
        guard let progress else { return try await stream.videoFrame() }
        guard progress.last.withLock({ $0 != nil }) else {
            let frame = try await stream.videoFrame()
            progress.last.withLock { $0 = .now }
            return frame
        }
        while !Task.isCancelled {
            let prefix = try await readExactly(4, progress: progress)
            if prefix == Self.idle {
                stream.write(Self.receipt)
                continue
            }
            let length = try LinkMessage.size(prefix, maximum: VideoFrame.maximum)
            return try VideoFrame.decode(await readExactly(length, progress: progress))
        }
        throw CancellationError()
    }
}
