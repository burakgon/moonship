import Foundation
import MoonshipLink
import Synchronization
import Testing

@testable import MoonshipHost

@Suite(.serialized)
struct VideoContinuityTests {
    @Test func sustainedPathChangesRecoverFrameCreditAndShrinkImmediately() {
        let start = ContinuousClock.now
        for quality in LiveQuality.allCases {
            var state = VideoFeedback(quality, now: start)
            func sample(_ frame: Int, _ rtt: Int) {
                let receipt = start + .milliseconds(frame * 38 + 40)
                state.record(sent: receipt - .milliseconds(rtt), received: receipt)
            }
            for frame in 0..<12 { sample(frame, 5) }
            #expect(state.capacity == 3)
            for frame in 12..<22 { sample(frame, 104) }
            #expect(state.capacity == 3)
            for frame in 22..<72 { sample(frame, 104 + frame % 4) }
            #expect(state.capacity == (quality == .lowData ? 6 : 9))
            #expect(state.floorMs == 104)
            sample(72, 7)
            #expect(state.capacity == 3)
            #expect(state.floorMs == 7)
            if quality != .adaptive { #expect(state.bitRate == quality.bits) }
        }
    }

    @Test func aFullWindowLearnsFromTheFirstBurstsOnANewPath() {
        // A 3-frame window originally fitted the local link. On the new
        // path, frames are sent in bursts while the producer waits for credit.
        let start = ContinuousClock.now
        for rtt in [100, 150] {
            var state = VideoFeedback(.adaptive, now: start)
            state.record(sent: start, received: start + .milliseconds(5))
            var departures = [30, 47, 64]
            var firstProbe: Int?
            for _ in 0..<24 {
                let sent = departures.removeFirst()
                let received = sent + rtt
                if received > 30 + 6 * rtt { break }
                let full = departures.count + 1 == state.capacity
                let previous = state.capacity
                state.record(
                    sent: start + .milliseconds(sent), received: start + .milliseconds(received),
                    waitingForCredit: full)
                if state.capacity == 4 && firstProbe == nil { firstProbe = received }
                if state.capacity > 4 { break }
                for _ in 0...(state.capacity - previous) {
                    departures.append(max(received, (departures.last ?? sent) + 17))
                }
            }
            #expect(firstProbe == 30 + 3 * rtt)
            #expect(state.floorMs == Double(rtt))
            #expect(state.capacity == (rtt == 100 ? 8 : 11))
            state.record(sent: start + .seconds(2), received: start + .milliseconds(2006))
            #expect(state.capacity == 3)
        }
    }

    @Test func extraCreditMustNotBuildAQueueEvenWhenTheEncoderIsWaiting() {
        let start = ContinuousClock.now
        for growing in [false, true] {
            var state = VideoFeedback(.adaptive, now: start)
            state.record(sent: start, received: start + .milliseconds(5))
            var probing = false
            for i in 0..<28 {
                let sent = start + .milliseconds(30 + i / 3 * 100 + i % 3 * 17)
                let delay = growing ? 100 + i * 3 : (probing ? 124 : 100)
                state.record(
                    sent: sent, received: sent + .milliseconds(delay), waitingForCredit: true)
                probing = probing || state.capacity == 4
                #expect(state.floorMs == 5)
                #expect(state.capacity <= 4)
            }
            if !growing { #expect(probing && state.capacity == 3) }
        }
    }

    @Test func queuesJitterAndIdlePeriodsCannotRaiseTheFloor() {
        let start = ContinuousClock.now
        var state = VideoFeedback(.adaptive, now: start)
        var clock = start
        func sample(_ ms: Int, spacing: Int = 42) {
            clock += .milliseconds(spacing)
            state.record(sent: clock - .milliseconds(ms), received: clock)
        }
        sample(5)
        for i in 0..<40 { sample(i % 2 == 0 ? 130 : 75) }
        #expect(state.capacity == 3 && state.floorMs == 5)
        #expect(state.bitRate < LiveQuality.adaptive.bits)
        for _ in 0..<12 { sample(90, spacing: 400) }
        #expect(state.capacity == 3)
        for _ in 0..<16 { sample(90) }
        #expect(state.capacity == 4)
        for _ in 0..<20 { sample(120) }
        #expect(state.capacity == 3 && state.floorMs == 5)
        for i in 0..<170 { sample(min(360, 60 + 4 * i)) }
        #expect(state.capacity <= 15)
        #expect(state.bitRate >= 900_000)
        sample(4)
        #expect(state.capacity == 3)
    }

    @Test func oneDelayedReceiptPerBurstDoesNotStrandAChangedRouteAtThreeFrames() {
        let start = ContinuousClock.now
        var state = VideoFeedback(.adaptive, now: start)
        state.record(sent: start, received: start + .milliseconds(4))
        for frame in 1...105 {
            // A Wi-Fi handoff adds 86ms, with an occasional late receipt.
            // The receipt following each delay is still ordered.
            let sent = start + .milliseconds(40 * frame)
            let delay = 90 + (frame % 10 == 7 ? 28 : frame % 3)
            state.record(sent: sent, received: sent + .milliseconds(delay))
        }
        #expect(state.floorMs == 90)
        #expect(state.capacity == 8)
    }

    @Test func consistentlyGrowingDelayNeverOpensASecondProbe() {
        let start = ContinuousClock.now
        var state = VideoFeedback(.adaptive, now: start)
        state.record(sent: start, received: start + .milliseconds(6))
        for frame in 1...100 {
            let sent = start + .milliseconds(frame * 41)
            state.record(sent: sent, received: sent + .milliseconds(25 + frame * 3))
            #expect(state.floorMs == 6)
            #expect(state.capacity <= 4)
        }
    }

    @Test func aBriefSpikeOrAStaleProbeCannotChangeTheSendWindow() {
        let start = ContinuousClock.now
        var state = VideoFeedback(.adaptive, now: start)
        state.record(sent: start, received: start + .milliseconds(6))
        for frame in 1...12 {
            let receipt = start + .milliseconds(100 + frame * 45)
            state.record(sent: receipt - .milliseconds(86), received: receipt)
        }
        #expect(state.capacity == 4)
        state.record(sent: start + .seconds(5), received: start + .milliseconds(5086))
        #expect(state.capacity == 3)
        #expect(state.floorMs == 6)
    }

    /// Leave QUIC itself up. The application on the other end stops making
    /// progress, as can happen with a route that silently loses packets.
    @Test func videoWithoutProgressStopsPromptly() async throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let frame = VideoFrame(number: 1, micros: 1, setup: [], payload: Data([0, 0, 0, 1, 1]))
        let host = try LinkListener(store: fixture.store, address: "127.0.0.1", port: 0) { channel, stream, _ in
            guard channel == .video else { return }
            try await stream.confirm()
            try await stream.send(frame.encode())
            _ = try await stream.receive()
        }
        let port = try await host.start()
        defer { host.stop() }
        let stream = try await DirectStream.dial("127.0.0.1", ticket: fixture.ticket, channel: .video, port: port)
        defer { stream.close() }
        let header = VideoHeader(width: 640, height: 360, rate: 60, allowsInput: false)
            .negotiating(.init(source: "silent", quality: .adaptive, idleSignals: true))
        let reader = VideoReader(stream: stream, header: header)
        let first = try await reader.next()
        #expect(first == frame)
        let start = ContinuousClock.now
        await #expect(throws: (any Error).self) {
            try await stream.limited(to: .seconds(3)) { try await reader.next() }
        }
        let elapsed = start.duration(to: .now)
        print("CHECK video silence", elapsed)
        #expect(elapsed > .milliseconds(500))
        #expect(elapsed < .milliseconds(1800))
    }

    @Test func progressWithinASingleFrameKeepsTheStreamAlive() async throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let frame = VideoFrame(number: 1, micros: 1, setup: [], payload: Data([0, 0, 0, 1, 1]))
        let next = VideoFrame(number: 2, micros: 2, setup: [], payload: Data([0, 0, 0, 4, 2, 3, 4, 5]))
        let host = try LinkListener(store: fixture.store, address: "127.0.0.1", port: 0) { channel, stream, _ in
            guard channel == .video else { return }
            try await stream.confirm()
            try await stream.send(frame.encode())
            let message = try next.encode()
            for offset in stride(from: 0, to: message.count, by: 8) {
                try await Task.sleep(for: .milliseconds(490))
                try await stream.send(message.subdata(in: offset..<min(message.count, offset + 8)))
            }
            _ = try await stream.receive()
        }
        let port = try await host.start()
        defer { host.stop() }
        let stream = try await DirectStream.dial("127.0.0.1", ticket: fixture.ticket, channel: .video, port: port)
        defer { stream.close() }
        let header = VideoHeader(width: 640, height: 360, rate: 60, allowsInput: false)
            .negotiating(.init(source: "slow", quality: .adaptive, idleSignals: true))
        let reader = VideoReader(stream: stream, header: header)
        #expect(try await reader.next() == frame)
        let second = try await stream.limited(to: .seconds(4)) { try await reader.next() }
        #expect(second == next)
    }

    /// A phone that folds, or brings up its keyboard for the first time, may
    /// ask for the next picture only after a second and more. What was sent
    /// meanwhile waits for it: that is no silence of the computer.
    @Test func aBusyViewerKeepsItsStream() async throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let first = VideoFrame(number: 1, micros: 1, setup: [], payload: Data([0, 0, 0, 1, 1]))
        let second = VideoFrame(number: 2, micros: 2, setup: [], payload: Data([0, 0, 0, 1, 2]))
        let host = try LinkListener(store: fixture.store, address: "127.0.0.1", port: 0) { channel, stream, _ in
            guard channel == .video else { return }
            try await stream.confirm()
            try await stream.send(first.encode())
            try await stream.send(second.encode())
            _ = try await stream.receive()
        }
        let port = try await host.start()
        defer { host.stop() }
        let stream = try await DirectStream.dial("127.0.0.1", ticket: fixture.ticket, channel: .video, port: port)
        defer { stream.close() }
        let header = VideoHeader(width: 640, height: 360, rate: 60, allowsInput: false)
            .negotiating(.init(source: "busy", quality: .adaptive, idleSignals: true))
        let reader = VideoReader(stream: stream, header: header)
        #expect(try await reader.next() == first)
        let standby = Task {
            try await reader.alternative { _ in
                Issue.record("A viewer that is busy itself should not look for another way")
                return false
            }
        }
        defer { standby.cancel() }
        try await Task.sleep(for: .milliseconds(1600))
        #expect(stream.active)
        #expect(try await stream.limited(to: .seconds(2)) { try await reader.next() } == second)
    }

    @Test func recoveredOriginalStreamDiscardsItsStandby() async throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let request = AsyncStream<Void>.makeStream()
        defer { request.continuation.finish() }
        let first = VideoFrame(number: 1, micros: 1, setup: [], payload: Data([0, 0, 0, 1, 1]))
        let second = VideoFrame(number: 2, micros: 2, setup: [], payload: Data([0, 0, 0, 1, 2]))
        let host = try LinkListener(store: fixture.store, address: "127.0.0.1", port: 0) { _, stream, _ in
            try await stream.confirm()
            try await stream.send(first.encode())
            var requests = request.stream.makeAsyncIterator()
            guard await requests.next() != nil else { return }
            try await stream.send(second.encode())
            _ = try await stream.receive()
        }
        let port = try await host.start()
        defer { host.stop() }
        let stream = try await DirectStream.dial("127.0.0.1", ticket: fixture.ticket, channel: .video, port: port)
        defer { stream.close() }
        let header = VideoHeader(width: 640, height: 360, rate: 60, allowsInput: false)
            .negotiating(.init(source: "resumed", quality: .adaptive, idleSignals: true))
        let reader = VideoReader(stream: stream, header: header)
        #expect(try await reader.next() == first)
        let attempts = Mutex(0)
        let alternative = Task {
            try await reader.alternative { deadline in
                #expect(deadline > .zero)
                let attempt = attempts.withLock {
                    $0 += 1
                    return $0
                }
                if attempt == 1 {
                    request.continuation.yield()
                    try await Task.sleep(for: .milliseconds(180))
                }
                return attempt
            }
        }
        defer { alternative.cancel() }
        let next = try await stream.limited(to: .seconds(3)) { try await reader.next() }
        #expect(next == second)
        // A viewer goes on listening: now in vain.
        let listening = Task { try await reader.next() }
        defer { listening.cancel() }
        #expect(try await alternative.value == 2)
        #expect(stream.active)
    }

    @Test func unsolicitedIdleReceiptsCannotChangeVideoCredit() async throws {
        let window = VideoWindow(.adaptive)
        try await window.begin(1)
        await #expect(throws: LinkFailure.invalid) { try await window.acknowledge(0) }
        #expect(await !window.needsSignal())
        try await window.acknowledge(1)
        await window.stop()
    }

    #if DEBUG
        @Test func staticImageDoesNotCountAsADeadRoute() async throws {
            let fixture = try Fixture()
            defer { fixture.clean() }
            let header = VideoHeader(width: 640, height: 360, rate: 60, allowsInput: false)
                .negotiating(.init(source: "still", quality: .adaptive, idleSignals: true))
            let frames = AsyncThrowingStream<CaptureSample, any Error>.makeStream(bufferingPolicy: .bufferingNewest(1))
            defer { frames.continuation.finish() }
            let host = try LinkListener(store: fixture.store, address: "127.0.0.1", port: 0) { channel, stream, _ in
                guard channel == .video else { return }
                try await stream.confirm()
                try await VideoFlow.run(stream, header: header, quality: .adaptive, frames: frames.stream)
            }
            let port = try await host.start()
            defer { host.stop() }
            let stream = try await DirectStream.dial("127.0.0.1", ticket: fixture.ticket, channel: .video, port: port)
            defer { stream.close() }
            let remote = try await stream.limited(to: .seconds(4)) { try await stream.message(VideoHeader.self) }
            #expect(remote.idleSignals == true && remote.id == header.id)
            let reader = VideoReader(stream: stream, header: remote)
            frames.continuation.yield(try TestPattern.sample(header, index: 1))
            let first = try await stream.limited(to: .seconds(5)) { try await reader.next() }
            let standby = Task {
                try await reader.alternative { _ in
                    Issue.record("An idle but responsive display should not open a standby channel")
                    return false
                }
            }
            defer { standby.cancel() }
            stream.write(first.acknowledgement)
            let start = ContinuousClock.now
            let later = Task {
                try await Task.sleep(for: .milliseconds(2350))
                frames.continuation.yield(try TestPattern.sample(header, index: 2))
            }
            defer { later.cancel() }
            let second = try await stream.limited(to: .seconds(5)) { try await reader.next() }
            try await later.value
            stream.write(second.acknowledgement)
            #expect(first.number == 1 && second.number == 2)
            #expect(start.duration(to: .now) >= .seconds(2))
        }

    #endif

    @Test func oldPeersOnlyReceivePictures() throws {
        let json = Data(#"{"source":"window","quality":"adaptive"}"#.utf8)
        let request = try JSONDecoder().decode(VideoRequest.self, from: json)
        let header = VideoHeader(width: 640, height: 360, rate: 60, allowsInput: false)
        #expect(request.viewer == nil)
        let legacy = header.negotiating(request)
        #expect(legacy.idleSignals == nil)
        let payload = try JSONEncoder().encode(legacy)
        #expect(!String(decoding: payload, as: UTF8.self).contains("idleSignals"))
        #expect(try JSONDecoder().decode(VideoHeader.self, from: payload).idleSignals == nil)
        let current = header.negotiating(.init(source: "window", quality: .adaptive, idleSignals: true))
        #expect(current.id == header.id && current.idleSignals == true)
        #expect(current.negotiating(request).idleSignals == nil)
    }
}
