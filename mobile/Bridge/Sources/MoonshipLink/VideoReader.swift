import Foundation
import Synchronization

/// Pairs can opt in to a zero-length idle record after the first picture.
/// Each idle record is acknowledged with a zero frame number. This stays
/// outside the H.264 decoder and the count of presented frames.
public final class VideoReader: Sendable {
    /// The computer is silent only while it is listened to. A viewer that is
    /// busy itself, as a phone is while it folds, asks for the next picture
    /// late: what came meanwhile waits for it, and nothing is wrong.
    private final class Progress: Sendable {
        private struct State {
            var started = false
            var waiting: ContinuousClock.Instant?
        }
        private let state = Mutex(State())

        /// The first picture is complete.
        var started: Bool { state.withLock { $0.started } }
        /// Since when the next bytes are waited for, in vain so far.
        var waiting: ContinuousClock.Instant? { state.withLock { $0.waiting } }

        func start() { state.withLock { $0.started = true } }
        func listen() { state.withLock { $0.waiting = .now } }
        func rest() { state.withLock { $0.waiting = nil } }
    }

    private let stream: DirectStream
    private let progress: Progress?
    private let budget: Duration
    private let timer: Task<Void, Never>?
    /// Until it is asked again whether the viewer listens, where it did not.
    private static let soon = Duration.milliseconds(100)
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
                guard let mark = progress.waiting else {
                    delay = Self.soon
                    continue
                }
                delay = budget - mark.duration(to: .now)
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
            guard let mark = progress.waiting else {
                delay = Self.soon
                continue
            }
            delay = check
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
            if progress.waiting == mark { return candidate }
        }
        return nil
    }

    /// The length and body can both arrive in fragments. Return a
    /// complete first chunk directly, without copying typical frames.
    private func readExactly(_ count: Int, progress: Progress) async throws -> Data {
        defer { progress.rest() }
        progress.listen()
        var bytes = try await stream.receive(maximum: count)
        if bytes.count < count {
            bytes.reserveCapacity(count)
            while bytes.count < count {
                progress.listen()
                bytes.append(try await stream.receive(maximum: count - bytes.count))
            }
        }
        return bytes
    }

    /// Only the active stream reader calls next(). The first complete
    /// frame has its own startup deadline. Keep an old peer's framing
    /// intact when it did not negotiate idle records.
    public func next() async throws -> VideoFrame {
        guard let progress else { return try await stream.videoFrame() }
        guard progress.started else {
            let frame = try await stream.videoFrame()
            progress.start()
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
