#if DEBUG
    import CoreVideo
    import CryptoKit
    import Foundation
    import MoonshipLink
    import Testing
    @testable import MoonshipHost

    @Test(.enabled(if: HostStore.fixtureDirectory != nil))
    func replacementIsBoundToOneAuthenticatedWindow() async throws {
        guard HostStore.fixtureDirectory != nil else { throw LinkFailure.rejected }
        let fixture = try Fixture()
        defer { fixture.clean() }
        let key = P256.Signing.PrivateKey()
        let other = try LinkTicket(grant: fixture.store.grant(key.publicKey.x963Representation), key: key)
        let settings = HostStore.Settings(
            addresses: ["127.0.0.1"], port: 47761, advertise: false, screens: true, input: true)
        let hub = MediaHub()
        let server = try LinkListener(store: fixture.store, address: "127.0.0.1", port: 0) { channel, stream, pin in
            try await hub.handle(channel, stream: stream, pin: pin, settings: settings)
        }
        defer { server.stop() }
        let port = try await server.start()
        func display(_ viewer: UUID?, _ ticket: LinkTicket, _ source: String = "sample-web") async throws
            -> (DirectStream, VideoHeader)
        {
            let request = VideoRequest(source: source, quality: .lowData, idleSignals: true, viewer: viewer)
            let picture = try await DirectStream.dial(
                "127.0.0.1", ticket: ticket, channel: .video, port: port,
                opening: LinkMessage.encode(request))
            do {
                return (
                    picture, try await picture.limited(to: .seconds(2)) { try await picture.message(VideoHeader.self) }
                )
            } catch {
                picture.close()
                throw error
            }
        }
        func input(_ id: UUID) async throws -> DirectStream {
            try await DirectStream.dial(
                "127.0.0.1", ticket: fixture.ticket, channel: .input, port: port,
                opening: LinkMessage.encode(id))
        }
        let viewer = UUID()
        let (one, a) = try await display(viewer, fixture.ticket)
        defer { one.close() }
        let control = try await input(a.id)
        defer { control.close() }
        let (two, b) = try await display(nil, fixture.ticket)
        defer { two.close() }
        let (three, _) = try await display(viewer, other)
        defer { three.close() }
        let (four, _) = try await display(nil, other)
        defer { four.close() }
        // Even at the helper's limit a viewer must be able to replace
        // its own broken connection, without evicting another window.
        await #expect(throws: (any Error).self) { try await display(UUID(), fixture.ticket) }
        await #expect(throws: (any Error).self) { try await display(viewer, fixture.ticket, "sample-mac") }
        try await control.send(LinkMessage.encode(ControlPacket(.move, x: 0.2, y: 0.6)))
        #expect(try await control.read(count: 1) == Data([1]))
        let (next, c) = try await display(viewer, fixture.ticket)
        defer { next.close() }
        #expect(c.id != a.id)
        await #expect(throws: (any Error).self) {
            try await control.limited(to: .seconds(1)) { try await control.receive() }
        }
        await #expect(throws: LinkFailure.rejected) { try await input(a.id) }
        for id in [b.id, c.id] {
            let working = try await input(id)
            working.close()
        }
        let (otherNext, _) = try await display(viewer, other)
        otherNext.close()
    }

    /// A Mac has one pointer: the device that takes control last has it, and
    /// the other is told so, and does nothing more.
    @Test(.enabled(if: HostStore.fixtureDirectory != nil))
    func theLastToTakeControlHasItAndTheOtherIsTold() async throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let key = P256.Signing.PrivateKey()
        let other = try LinkTicket(grant: fixture.store.grant(key.publicKey.x963Representation), key: key)
        let settings = HostStore.Settings(
            addresses: ["127.0.0.1"], port: 47761, advertise: false, screens: true, input: true)
        let hub = MediaHub()
        let server = try LinkListener(store: fixture.store, address: "127.0.0.1", port: 0) { channel, stream, pin in
            try await hub.handle(channel, stream: stream, pin: pin, settings: settings)
        }
        defer { server.stop() }
        let port = try await server.start()
        func watch(_ ticket: LinkTicket, _ source: String) async throws -> (DirectStream, UUID) {
            let request = VideoRequest(source: source, quality: .lowData, idleSignals: true, viewer: UUID())
            let video = try await DirectStream.dial(
                "127.0.0.1", ticket: ticket, channel: .video, port: port, opening: LinkMessage.encode(request))
            let header = try await video.limited(to: .seconds(2)) { try await video.message(VideoHeader.self) }
            // Its pictures are taken, as a phone takes them, until it is closed.
            Task {
                let reader = VideoReader(stream: video, header: header)
                while let frame = try? await reader.next() { video.write(frame.acknowledgement) }
            }
            return (video, header.id)
        }
        func control(_ ticket: LinkTicket, _ window: UUID) async throws -> DirectStream {
            try await DirectStream.dial(
                "127.0.0.1", ticket: ticket, channel: .input, port: port, opening: LinkMessage.encode(window))
        }
        func answer(_ input: DirectStream, _ packet: ControlPacket) async throws -> ControlReceipt? {
            try await input.send(LinkMessage.encode(packet))
            let byte = try await input.limited(to: .seconds(2)) { try await input.read(count: 1) }
            return byte.first.flatMap(ControlReceipt.init)
        }
        let (one, web) = try await watch(fixture.ticket, "sample-web")
        defer { one.close() }
        // Another window of the same device goes on beside it.
        let (two, mac) = try await watch(fixture.ticket, "sample-mac")
        defer { two.close() }
        let (three, others) = try await watch(other, "sample-web")
        defer { three.close() }
        let given = try await control(fixture.ticket, web)
        let second = try await control(fixture.ticket, mac)
        #expect(try await answer(given, ControlPacket(.click)) == .done)
        #expect(try await answer(second, ControlPacket(.click)) == .done)
        // Given up and taken again at once, before the Mac saw the first close.
        let first = try await control(fixture.ticket, web)
        #expect(try await answer(first, ControlPacket(.click)) == .done)
        let third = try await control(other, others)
        for former in [first, second] {
            let told = try await former.limited(to: .seconds(1)) { try await former.read(count: 1) }
            #expect(told.first.flatMap(ControlReceipt.init) == .taken)
        }
        // What was on its way is not done, and the way is closed.
        try await first.send(LinkMessage.encode(ControlPacket(.click)))
        await #expect(throws: (any Error).self) {
            try await first.limited(to: .seconds(4)) { try await first.read(count: 1) }
        }
        #expect(try await answer(third, ControlPacket(.click)) == .done)
        // It can be taken back.
        let back = try await control(fixture.ticket, web)
        #expect(try await answer(back, ControlPacket(.click)) == .done)
        let told = try await third.limited(to: .seconds(2)) { try await third.read(count: 1) }
        #expect(told.first.flatMap(ControlReceipt.init) == .taken)
    }

    @Test(.enabled(if: HostStore.fixtureDirectory != nil))
    func measureEncryptedCapture() async throws {
        guard HostStore.fixtureDirectory != nil else { throw LinkFailure.rejected }
        let env = ProcessInfo.processInfo.environment
        let fixture = try Fixture()
        defer { fixture.clean() }
        let second = P256.Signing.PrivateKey()
        let other = try LinkTicket(grant: fixture.store.grant(second.publicKey.x963Representation), key: second)
        let settings = HostStore.Settings(
            addresses: ["127.0.0.1"], port: 47761, advertise: false, screens: true, input: true)
        if env["MS_VIDEO_COLD"] != "1" { await LiveEncoder.prepare() }
        let hub = MediaHub()
        let listener = try LinkListener(
            store: fixture.store, address: "127.0.0.1", port: UInt16(env["MS_DIRECT_LISTEN"] ?? "") ?? 0
        ) { channel, stream, pin in
            try await hub.handle(channel, stream: stream, pin: pin, settings: settings)
        }
        defer { listener.stop() }
        let actual = try await listener.start()
        let port = UInt16(env["MS_DIRECT_RELAY"] ?? "") ?? actual
        func open(_ channel: LinkChannel, _ opening: Data = Data(), ticket: LinkTicket? = nil) async throws
            -> DirectStream
        {
            try await DirectStream.dial(
                "127.0.0.1", ticket: ticket ?? fixture.ticket, channel: channel, port: port,
                opening: opening, timeout: .seconds(4))
        }
        let picker = try await open(.displays)
        defer { picker.close() }
        let catalog = try await picker.message(ScreenCatalog.self)
        #expect(catalog.valid && catalog.state == .available && catalog.allowsInput)
        #expect(Set(catalog.sources.map(\.kind)) == [.display, .browser, .simulator])
        let id = env["MS_VIDEO_TARGET"] ?? "sample-web"
        let quality = LiveQuality(rawValue: env["MS_VIDEO_QUALITY"] ?? "") ?? .adaptive
        let request = VideoRequest(source: id, quality: quality, idleSignals: true)
        let start = DispatchTime.now().uptimeNanoseconds
        let stream = try await open(.video, LinkMessage.encode(request))
        defer { stream.close() }
        let signedIn = DispatchTime.now().uptimeNanoseconds
        let header = try await stream.limited(to: .seconds(5)) { try await stream.message(VideoHeader.self) }
        let ready = DispatchTime.now().uptimeNanoseconds
        let decoder = try LiveDecoder(header)
        #expect(header.idleSignals == true)
        let reader = VideoReader(stream: stream, header: header)
        let message = try LinkMessage.encode(header.id)
        let input = Task {
            do {
                let intrusion = try await open(.input, message, ticket: other)
                intrusion.close()
                Issue.record("A different client attached to a shared window")
            } catch LinkFailure.rejected {}
            return try await open(.input, message)
        }
        defer { input.cancel() }
        var controls: DirectStream?
        var frameTimes = [Double]()
        var elapsed = [Double]()
        var total = 0
        var arrival = 0.0
        var previousCapture = 0.0
        var worstGap = 0.0
        var slowFrames = 0
        var lastClick: UInt64?
        var clickToPixel: Double?
        let count = min(36_000, max(100, Int(env["MS_VIDEO_COUNT"] ?? "") ?? 242))
        let changing = env["MS_VIDEO_STEP_RTT"] != nil
        let point = CGPoint(x: 0.79, y: 0.12)
        for i in 0..<count {
            let packet = try await stream.limited(to: .seconds(5)) { try await reader.next() }
            let received = DispatchTime.now().uptimeNanoseconds
            let image = try await decoder.decode(packet)
            let now = DispatchTime.now().uptimeNanoseconds
            if i == 0 {
                let values = [signedIn, ready, packet.micros * 1000, received, now].map { Double($0 - start) / 1e6 }
                print("CHECK phases QUIC ready capture sent decoded", values)
            }
            stream.write(packet.acknowledgement)
            total += packet.payload.count
            frameTimes.append(Double(now / 1000 - packet.micros) / 1000)
            elapsed.append(Double(now - start) / 1e6)
            let captured = Double(packet.micros) / 1000
            let arrived = Double(received) / 1e6
            if i > 0 {
                let gap = elapsed[i] - elapsed[i - 1]
                worstGap = max(worstGap, gap)
                if gap > 60 {
                    slowFrames += 1
                    if slowFrames <= 8 {
                        print(
                            "CHECK gap", i, "decoded", gap, "source", captured - previousCapture,
                            "arrival", arrived - arrival, "decode", Double(now - received) / 1e6, "age", frameTimes[i])
                    }
                }
            }
            arrival = arrived
            previousCapture = captured
            if changing, i == count / 4 || i == count * 3 / 4, let home = HostStore.fixtureDirectory {
                let marker = i == count / 4 ? "video-step" : "video-return"
                try Data().write(to: home.appending(path: marker), options: .atomic)
            }
            if i == count / 2 {
                controls = try await input.value
                lastClick = DispatchTime.now().uptimeNanoseconds
                try await controls?.send(LinkMessage.encode(ControlPacket(.click, x: point.x, y: point.y)))
            } else if let lastClick, clickToPixel == nil {
                CVPixelBufferLockBaseAddress(image.image, .readOnly)
                let pixels = try #require(CVPixelBufferGetBaseAddressOfPlane(image.image, 0))
                let pitch = CVPixelBufferGetBytesPerRowOfPlane(image.image, 0)
                let x = Int(Double(header.width) * point.x) + Int(Double(min(header.width, header.height)) * 0.04)
                let y = Int(Double(header.height) * point.y)
                let white = pixels.load(fromByteOffset: y * pitch + x, as: UInt8.self)
                CVPixelBufferUnlockBaseAddress(image.image, .readOnly)
                if white > 150 { clickToPixel = Double(now - lastClick) / 1e6 }
            }
        }
        if changing {
            // Allow transient reordering at both switches. Time only the
            // end of each phase, on the same stream and with the same decoder.
            for (phase, end) in [("before", count / 4), ("step", count * 3 / 4), ("after", count)] {
                let begin = end - count / 8
                let rate = Double(end - 1 - begin) * 1000 / (elapsed[end - 1] - elapsed[begin])
                let times = frameTimes[begin..<end].sorted()
                print(
                    "CHECK segment", phase, "fps", rate, "p50", times[times.count / 2], "p95",
                    times[times.count * 95 / 100])
            }
        }
        print("CHECK gaps above 60 ms", slowFrames, "max", worstGap)
        let sorted = frameTimes.sorted()
        let fps = Double(count - 11) * 1000 / (elapsed[count - 1] - elapsed[10])
        print(
            "CHECK live \(id) \(header.width)x\(header.height) frames \(count) bytes \(total) fps \(fps) start \(elapsed[0]) p50 \(sorted[count/2]) p95 \(sorted[count*95/100]) max \(sorted[count-1]) click \(clickToPixel ?? -1)"
        )
        #expect(clickToPixel != nil)
        let control = try #require(controls)
        defer { control.close() }
        #expect(try await control.read(count: 1) == Data([1]))
        if env["MS_VIDEO_INTERRUPT"] == "1", let home = HostStore.fixtureDirectory {
            // Silence only the test relay's currently open loopback sockets.
            // Do not send a FIN or tell the receiver that it lost the route.
            let mark = ContinuousClock.now
            try Data().write(to: home.appending(path: "interrupt-video"), options: .atomic)
            await #expect(throws: (any Error).self) {
                try await stream.limited(to: .seconds(5)) {
                    while !Task.isCancelled {
                        let packet = try await reader.next()
                        stream.write(packet.acknowledgement)
                    }
                }
            }
            let detection = mark.duration(to: .now)
            #expect(detection > .milliseconds(500) && detection < .seconds(3))
            control.close()
            let next = try await open(.video, LinkMessage.encode(request))
            defer { next.close() }
            let video = try await next.limited(to: .seconds(4)) { try await next.message(VideoHeader.self) }
            #expect(video.id != header.id && video.idleSignals == true)
            let frames = VideoReader(stream: next, header: video)
            let fresh = try await next.limited(to: .seconds(5)) { try await frames.next() }
            let codec = try LiveDecoder(video)
            let image = try await codec.decode(fresh)
            next.write(fresh.acknowledgement)
            #expect(fresh.number == 1 && CVPixelBufferGetWidth(image.image) == video.width)
            print("CHECK restored capture", id, "detection", detection, "decoded", mark.duration(to: .now))
            await codec.stop()
            await decoder.stop()
            return
        }
        stream.close()
        await decoder.stop()
        await #expect(throws: (any Error).self) {
            try await control.limited(to: .seconds(3)) { try await control.receive() }
        }
    }
#endif
