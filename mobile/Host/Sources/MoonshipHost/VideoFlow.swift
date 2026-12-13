import Foundation
import MoonshipLink

/// Estimate the delay to a decoded-picture receipt independently of the
/// current queue. A lifetime minimum breaks when Wi-Fi hands off to a
/// longer route without closing QUIC. A moving average alone would count
/// congestion as propagation delay and keep increasing the queue.
struct VideoFeedback {
    private struct Samples {
        let first: ContinuousClock.Instant
        var last: ContinuousClock.Instant
        var minimum: Double
        var maximum: Double
        var secondHighest: Double?
        var count = 1
        var stalls = 0

        init(_ value: Double, at now: ContinuousClock.Instant) {
            first = now
            last = now
            minimum = value
            maximum = value
        }

        mutating func add(_ value: Double, at now: ContinuousClock.Instant, stalled: Bool) {
            if last.duration(to: now) > .milliseconds(300) {
                self = Self(value, at: now)
                return
            }
            if stalled { stalls += 1 }
            minimum = min(minimum, value)
            secondHighest = max(secondHighest ?? 0, min(maximum, value))
            maximum = max(maximum, value)
            last = now
            count += 1
        }

        // Ignore at most one delayed receipt. Two spikes, a growing
        // queue or a second latency band still invalidate this series.
        var stable: Bool { (secondHighest ?? minimum) - minimum <= tolerance }
        var tolerance: Double { max(15, minimum * 0.2) }
        var duration: Duration { first.duration(to: last) }
    }

    private struct Probe {
        let baseline: Double
        let after: ContinuousClock.Instant
        let confirmation: Duration
    }

    private let quality: LiveQuality
    private(set) var bitRate: Int
    private(set) var capacity = 3
    private(set) var floorMs: Double?
    private var average: Double?
    private var changed: ContinuousClock.Instant
    private var samples: Samples?
    private var probe: Probe?
    private var nextAttempt: ContinuousClock.Instant

    init(_ quality: LiveQuality, now: ContinuousClock.Instant = .now) {
        self.quality = quality
        bitRate = quality.bits
        changed = now
        nextAttempt = now
    }

    private func window(_ baseline: Double) -> Int {
        min(15, Int((baseline * Double(quality.rate) / 1000).rounded(.up)) + 2)
    }

    mutating func record(
        sent: ContinuousClock.Instant, received now: ContinuousClock.Instant, waitingForCredit: Bool = false
    ) {
        let elapsed = sent.duration(to: now).components
        let ms = Double(elapsed.seconds) * 1000 + Double(elapsed.attoseconds) / 1e15
        guard ms >= 0, ms < 4_000 else { return }
        let prior = floorMs ?? ms
        var baseline = min(prior, ms)
        let band = max(12, baseline * 0.1)
        if ms <= baseline + band {
            samples = nil
            probe = nil
            nextAttempt = now
        } else if now >= nextAttempt && window(baseline) < 15 {
            if let updated = learn(ms, sent: sent, received: now, waitingForCredit: waitingForCredit) {
                baseline = updated
            }
        }
        floorMs = baseline
        capacity = min(15, window(baseline) + (probe == nil ? 0 : 1))
        let smoothed = ms + band < prior ? ms : 0.8 * (average ?? ms) + 0.2 * ms
        average = smoothed
        if quality == .adaptive, changed.duration(to: now) > .milliseconds(500) {
            if smoothed > baseline + max(24, baseline * 0.35) {
                bitRate = max(900_000, bitRate * 3 / 4)
            } else if smoothed < baseline + 12 {
                bitRate = min(quality.bits, bitRate + 300_000)
            }
            changed = now
        }
    }

    /// Give one additional frame of credit on a sustained shift. If that
    /// extra traffic grows a queue, keep the previous floor and back off.
    private mutating func learn(
        _ ms: Double, sent: ContinuousClock.Instant, received now: ContinuousClock.Instant, waitingForCredit: Bool
    ) -> Double? {
        if let probe {
            if now > probe.after + .seconds(2) {
                reject(at: now)
                return nil
            }
            // Wait for the new credit limit to fill before measuring it.
            guard sent >= probe.after else { return nil }
        }
        if let last = samples?.last {
            // The encoder must actually run out of credit across repeated
            // gaps. A static source or a lower frame rate is not a stall.
            let stalled = waitingForCredit && last.duration(to: now) >= .milliseconds(1500.0 / Double(quality.rate))
            samples?.add(ms, at: now, stalled: stalled)
        } else {
            samples = Samples(ms, at: now)
        }
        guard let series = samples else { return nil }
        guard series.stable else {
            if probe == nil { samples = Samples(ms, at: now) } else { reject(at: now) }
            return nil
        }
        // An outlier cannot be the observation that changes the limit.
        guard ms - series.minimum <= series.tolerance else { return nil }
        guard let test = probe else {
            // A credit-limited encoder fills the new slot immediately.
            // Require another burst at the new limit before trusting it.
            if series.stalls >= 2, series.count >= 6, series.duration >= .milliseconds(max(140, series.minimum * 1.5)) {
                probe = Probe(
                    baseline: series.minimum, after: now, confirmation: .milliseconds(max(140, series.minimum)))
                samples = nil
            } else if series.count >= 8 && series.duration >= .milliseconds(460) {
                probe = Probe(
                    baseline: series.minimum, after: now + .milliseconds(series.minimum),
                    confirmation: .milliseconds(240))
                samples = nil
            }
            return nil
        }
        guard series.count >= 6, series.duration >= test.confirmation else { return nil }
        guard series.minimum <= test.baseline + max(6, 450.0 / Double(quality.rate)) else {
            reject(at: now)
            return nil
        }
        samples = nil
        probe = nil
        return min(test.baseline, series.minimum)
    }

    private mutating func reject(at now: ContinuousClock.Instant) {
        probe = nil
        samples = nil
        nextAttempt = now + .seconds(2)
    }
}

/// The window covers bandwidth in flight plus at most two extra
/// frames. Only raw source frames can be replaced. Encoded H.264
/// references and the corresponding acknowledgements stay ordered.
actor VideoWindow {
    private var feedback: VideoFeedback
    private var sent = [(UInt64, ContinuousClock.Instant)]()
    private var lastPicture: ContinuousClock.Instant?
    private var signal: ContinuousClock.Instant?
    private var waiter: CheckedContinuation<Void, any Error>?
    private var closed = false

    init(_ quality: LiveQuality) {
        feedback = VideoFeedback(quality)
    }

    func reserve() async throws -> Int {
        if !closed, sent.count >= feedback.capacity {
            try await withCheckedThrowingContinuation { waiter = $0 }
        }
        guard !closed, !Task.isCancelled else { throw CancellationError() }
        return feedback.bitRate
    }

    func begin(_ number: UInt64) throws {
        guard !closed, sent.count < 16 else { throw LinkFailure.overflow }
        sent.append((number, .now))
    }

    func pictureSent() { lastPicture = .now }

    /// Only one unacknowledged idle record can be in flight. A record
    /// never consumes frame credit or contributes to bitrate feedback.
    func needsSignal() -> Bool {
        guard !closed, signal == nil, let lastPicture, lastPicture.duration(to: .now) >= .milliseconds(210)
        else { return false }
        signal = .now
        return true
    }

    func acknowledge(_ number: UInt64) throws {
        if number == 0 {
            guard signal != nil else { throw LinkFailure.invalid }
            signal = nil
            return
        }
        guard let (expected, start) = sent.first, expected == number else { throw LinkFailure.invalid }
        sent.removeFirst()
        feedback.record(sent: start, received: .now, waitingForCredit: waiter != nil)
        if sent.count < feedback.capacity {
            let continuation = waiter
            waiter = nil
            continuation?.resume()
        }
    }

    var stalled: Bool {
        if let signal, signal.duration(to: .now) > .seconds(4) { return true }
        guard let (_, start) = sent.first else { return false }
        return start.duration(to: .now) > .seconds(4)
    }
    func stop() {
        closed = true
        let old = waiter
        waiter = nil
        old?.resume(throwing: CancellationError())
    }
}

enum VideoFlow {
    static func run(
        _ stream: DirectStream, header: VideoHeader, quality: LiveQuality,
        frames: AsyncThrowingStream<CaptureSample, any Error>
    ) async throws {
        let window = VideoWindow(quality)
        let encoder = try LiveEncoder(header: header, bits: quality.bits)
        do {
            try await stream.send(LinkMessage.encode(header))
            try await withThrowingTaskGroup(of: Void.self) { group in
                group.addTask {
                    var index: UInt64 = 1
                    var iterator = frames.makeAsyncIterator()
                    while !Task.isCancelled {
                        let bits = try await window.reserve()
                        guard let sample = try await iterator.next() else { return }
                        guard let frame = try await encoder.encode(sample, number: index, bits: bits) else { continue }
                        let data = try frame.encode()
                        try await window.begin(index)
                        try await stream.send(data)
                        if header.idleSignals == true { await window.pictureSent() }
                        index += 1
                    }
                }
                group.addTask {
                    while !Task.isCancelled {
                        let data = try await stream.read(count: 8)
                        let number = data.withUnsafeBytes { UInt64(bigEndian: $0.loadUnaligned(as: UInt64.self)) }
                        try await window.acknowledge(number)
                    }
                }
                group.addTask {
                    while !Task.isCancelled {
                        try await Task.sleep(for: header.idleSignals == true ? .milliseconds(250) : .seconds(1))
                        if await window.stalled { throw LinkFailure.timeout }
                        if header.idleSignals == true, await window.needsSignal() {
                            try await stream.send(Data(repeating: 0, count: 4))
                        }
                    }
                }
                let first = await group.nextResult()
                group.cancelAll()
                stream.close()
                await window.stop()
                try first?.get()
            }
            await encoder.stop()
        } catch {
            await encoder.stop()
            throw error
        }
    }
}
