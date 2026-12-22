import CoreImage
import Metal
import MoonshipLink
import Network
import Observation
import UIKit

/// The layer is sized by UIKit. Only this serial rendering queue may
/// acquire its drawables and issue GPU commands. A busy GPU must never
/// block gesture delivery on the main thread.
private final class MetalOutput: @unchecked Sendable {
    private final class GPU: @unchecked Sendable {
        let device: any MTLDevice
        let commands: any MTLCommandQueue
        let jobs = DispatchQueue(label: "Moonship video output", qos: .userInitiated)
        lazy var context = CIContext(mtlCommandQueue: commands, options: [.cacheIntermediates: false])
        init?() {
            guard let device = MTLCreateSystemDefaultDevice(), let commands = device.makeCommandQueue() else {
                return nil
            }
            self.device = device
            self.commands = commands
        }
    }
    private static let gpu = GPU()
    private let gpu: GPU
    private let space: CGColorSpace
    let surface: CAMetalLayer

    @MainActor init?(space: CGColorSpace) {
        guard let gpu = Self.gpu else { return nil }
        self.gpu = gpu
        self.space = space
        let layer = CAMetalLayer()
        layer.device = gpu.device
        layer.pixelFormat = .bgra8Unorm
        layer.framebufferOnly = false
        layer.maximumDrawableCount = 2
        layer.colorspace = space
        surface = layer
    }

    func render(_ pixels: DecodedImage, finish: @escaping @MainActor @Sendable (Bool) -> Void) {
        gpu.jobs.async { [self] in
            autoreleasepool {
                guard let buffer = gpu.commands.makeCommandBuffer(), let drawable = surface.nextDrawable() else {
                    Task { @MainActor in finish(false) }
                    return
                }
                let image = CIImage(cvPixelBuffer: pixels.image)
                gpu.context.render(
                    image, to: drawable.texture, commandBuffer: buffer,
                    bounds: image.extent, colorSpace: space)
                buffer.present(drawable)
                buffer.addCompletedHandler { [pixels] result in
                    let success = result.status == .completed
                    withExtendedLifetime(pixels) {}
                    Task { @MainActor in finish(success) }
                }
                buffer.commit()
            }
        }
    }
}

/// Keep at most one frame in flight and the newest decoded replacement.
/// Never drop a compressed reference picture before decoding.
@MainActor final class LiveRenderer {
    private static let fallback = CIContext(options: [.cacheIntermediates: false])
    private let output: MetalOutput?
    let layer: CALayer
    private var waiting: DecodedImage?
    private var busy = false
    private var closed = false
    private var failures = 0
    #if DEBUG && targetEnvironment(simulator)
        var willDraw: (() -> Void)?
    #endif
    var onPresented: (() -> Void)?
    var onFailure: (() -> Void)?
    init() {
        output = MetalOutput(space: CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB())
        layer = output?.surface ?? CALayer()
        layer.isOpaque = true
        layer.contentsGravity = .resize
    }

    func resize(_ frame: CGRect) {
        layer.frame = frame
        if let waiting { show(waiting) }
    }

    func show(_ pixels: DecodedImage) {
        guard !closed else { return }
        guard !busy, !layer.bounds.isEmpty, layer.superlayer != nil else {
            waiting = pixels
            return
        }
        waiting = nil
        #if DEBUG && targetEnvironment(simulator)
            willDraw?()
            willDraw = nil
        #endif
        if let output {
            let size = CGSize(width: CVPixelBufferGetWidth(pixels.image), height: CVPixelBufferGetHeight(pixels.image))
            if output.surface.drawableSize != size { output.surface.drawableSize = size }
            busy = true
            output.render(pixels) { [weak self] success in
                guard let self, !closed else { return }
                busy = false
                if success {
                    failures = 0
                    onPresented?()
                } else {
                    failures += 1
                    if failures >= 3 {
                        onFailure?()
                        return
                    }
                }
                if let waiting { show(waiting) }
            }
        } else {
            let image = CIImage(cvPixelBuffer: pixels.image)
            guard let cg = Self.fallback.createCGImage(image, from: image.extent) else {
                onFailure?()
                return
            }
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            layer.contents = cg
            CATransaction.commit()
            onPresented?()
        }
    }

    func clear() {
        closed = true
        onPresented = nil
        onFailure = nil
        waiting = nil
        layer.isHidden = true
        layer.removeFromSuperlayer()
    }
}

/// Count completed GPU renders on a wall-clock cadence even for a
/// completely still desktop. It may go idle for minutes between frames.
struct PlaybackMeter {
    private var mark: ContinuousClock.Instant
    private var count = 0
    init(start: ContinuousClock.Instant = .now) { mark = start }
    mutating func presented() { count += 1 }
    mutating func sample(at now: ContinuousClock.Instant = .now) -> Int? {
        let elapsed = mark.duration(to: now)
        guard elapsed >= .milliseconds(500) else { return nil }
        let rate = (Double(count) / (elapsed / .seconds(1))).rounded()
        count = 0
        mark = now
        return Int(rate)
    }
}

/// A missing route can come back while a viewer is frontmost. A peer
/// that answers repeatedly without providing a usable window needs the
/// user's attention instead. Identity and permission failures never retry.
struct VideoRecovery {
    private var outage: ContinuousClock.Instant?
    private var failures = 0
    private var retry = ConnectionRetry()
    var recovering: Bool { outage != nil }

    mutating func delay(
        temporary: Bool, displayed: Duration?, hasImage: Bool, answered: Bool, alternate: Bool,
        conserving: Bool, now: ContinuousClock.Instant = .now
    ) -> Duration? {
        guard temporary else { return nil }
        if let displayed, displayed >= .milliseconds(300) {
            self = Self()
        } else if answered {
            failures += 1
        }
        guard failures < 3, hasImage || (alternate && !recovering) else { return nil }
        let age = (outage ?? now).duration(to: now)
        guard age < .seconds(conserving ? 30 : 120) else { return nil }
        let first = !recovering
        if first { outage = now }
        return retry.delay(liveFor: first ? .zero : nil, outage: age, conserving: conserving)
    }
}

/// A single reader for video frames and another for input receipts.
/// A new generation never adopts a control gesture from a previous one.
@MainActor @Observable
final class LivePlayback {
    private(set) var renderer: LiveRenderer?
    private(set) var header: VideoHeader?
    private(set) var live = false
    private(set) var framesPerSecond: Int?
    private(set) var firstPicture: Int?
    private(set) var controlMs: Double?
    private(set) var controlling = false
    private(set) var requesting = false
    private(set) var ended = false
    // The input and video streams can close in either order. An unanswered
    // click must never be mistaken for an acknowledged one on the new stream.
    enum ControlNotice {
        /// The picture or the way to the Mac ended under it.
        case stopped, unconfirmed
        /// The Mac took no more: the window is covered there, or gone.
        case window
        /// The window has another shape than its picture had: it is shown anew.
        case reshaped
        /// It was asked for, and not given.
        case refused
        /// Another device has it now.
        case taken

        static func interruption(unanswered: Bool) -> Self { unanswered ? .unconfirmed : .stopped }
    }
    var controlNotice: ControlNotice?
    @ObservationIgnored private var generation = UUID()
    @ObservationIgnored private var inputID = UUID()
    @ObservationIgnored private var stream: DirectStream?
    @ObservationIgnored private var prepared: VideoRoutes.Channel?
    @ObservationIgnored private var input: DirectStream?
    @ObservationIgnored private var commands: Task<Void, Never>?
    /// What was sent and is not answered yet, in order.
    private struct Sent {
        let time: ContinuousClock.Instant
        /// Words the computer has not said it wrote.
        var words: String?
        /// The next in line goes once this one has arrived.
        var leads = false
    }
    @ObservationIgnored private var pending = [Sent]()
    /// Words wait behind those being written: a long text goes in pieces.
    private(set) var writing = false
    /// The rest of a text, and what was pressed since it was sent.
    @ObservationIgnored private var line = [ControlPacket]()
    @ObservationIgnored private var leading = false
    @ObservationIgnored private var unwritten = ""
    @ObservationIgnored private var motion = PointerQueue()
    @ObservationIgnored private var previousReceipt = ContinuousClock.Instant.now
    @ObservationIgnored private var deadline: Task<Void, Never>?
    @ObservationIgnored private var endpoint: DirectDestination?
    @ObservationIgnored private var source: String?

    @ObservationIgnored private var meter = PlaybackMeter()
    @ObservationIgnored private var sampling: Task<Void, Never>?

    private static func milliseconds(_ duration: Duration) -> Double {
        let parts = duration.components
        return Double(parts.seconds) * 1000 + Double(parts.attoseconds) / 1e15
    }

    func run(_ request: VideoRequest, on routes: VideoRoutes, constrained: Bool) async {
        let reuse = endpoint?.ticket == routes.selected.ticket && source == request.source
        // Started anew, for another quality or another shape, it is only
        // watched again: the person is told.
        let lost = controlling || requesting ? ControlNotice.interruption(unanswered: !pending.isEmpty) : nil
        stop(keepPicture: reuse)
        let token = generation
        source = request.source
        ended = false
        if let lost { controlNotice = lost }
        var recovery = VideoRecovery()
        while !Task.isCancelled && generation == token {
            let start = ContinuousClock.now
            let temporary = await receive(
                request, on: routes, recovering: recovery.recovering, token: token, start: start)
            guard generation == token else { return }
            let displayed = firstPicture.map { start.duration(to: .now) - .milliseconds($0) }
            let delay = recovery.delay(
                temporary: temporary, displayed: displayed, hasImage: renderer != nil, answered: stream != nil,
                alternate: routes.other != nil, conserving: constrained || ProcessInfo.processInfo.isLowPowerModeEnabled
            )
            // A replacement capture always starts view-only. Never deliver
            // an input or an acknowledgement from the preceding one.
            if controlling || requesting { controlNotice = .interruption(unanswered: !pending.isEmpty) }
            pause()
            guard !Task.isCancelled else { return }
            guard let delay else {
                stop()
                ended = true
                return
            }
            if delay > .zero {
                do { try await Task.sleep(for: delay) } catch { return }
            }
        }
    }

    private func receive(
        _ request: VideoRequest, on routes: VideoRoutes, recovering: Bool, token: UUID, start: ContinuousClock.Instant
    ) async -> Bool {
        let screen = LiveRenderer()
        #if DEBUG && targetEnvironment(simulator)
            var stages = ["renderer": Int(Self.milliseconds(start.duration(to: .now)))]
            screen.willDraw = { stages["attached"] = Int(Self.milliseconds(start.duration(to: .now))) }
        #endif
        screen.onFailure = { [weak self, weak screen] in
            guard let self, generation == token, renderer === screen else { return }
            stream?.close()
        }
        screen.onPresented = { [weak self, weak screen] in
            guard let self, generation == token, renderer === screen else { return }
            if !live {
                live = true
                firstPicture = Int(Self.milliseconds(start.duration(to: .now)).rounded())
                startSampling(token)
                #if DEBUG && targetEnvironment(simulator)
                    LiveFixture.rendered(self, source: request.source, stages: stages)
                #endif
            } else {
                meter.presented()
            }
        }
        var current: DirectStream?
        var decoder: LiveDecoder?
        defer {
            current?.close()
            if let decoder {
                // Invalidation can join the VideoToolbox worker. At this point
                // the current capture no longer needs the codec.
                Task.detached(priority: .utility) { await decoder.stop() }
            }
        }
        do {
            let ready = prepared
            prepared = nil
            let path = try await routes.open(request, recovering: recovering, prepared: ready)
            let channel = path.stream
            let handshake = start.duration(to: .now)
            #if DEBUG && targetEnvironment(simulator)
                stages["path"] = Int(Self.milliseconds(start.duration(to: .now)))
            #endif
            current = channel
            guard generation == token, !Task.isCancelled else { return false }
            stream = channel
            endpoint = path.route
            channel.stayActive()
            let video = try await channel.limited(to: .seconds(6)) {
                try await channel.message(VideoHeader.self, maximum: 1024)
            }
            #if DEBUG && targetEnvironment(simulator)
                stages["header"] = Int(Self.milliseconds(start.duration(to: .now)))
            #endif
            let reader = VideoReader(stream: channel, header: video, roundTrip: handshake / 2)
            let standby = Task { [weak self] in
                guard let channel = try? await reader.alternative({ try await routes.prepare(timeout: $0) }),
                    !Task.isCancelled, let self, self.generation == token, self.stream === path.stream,
                    path.stream.active
                else { return }
                self.prepared = channel
                path.stream.close()
            }
            defer { standby.cancel() }
            let codec = try LiveDecoder(video)
            decoder = codec
            guard generation == token, !Task.isCancelled else { throw CancellationError() }
            var started = false
            while !Task.isCancelled && token == generation {
                let frame: VideoFrame
                if started {
                    frame = try await reader.next()
                } else {
                    frame = try await channel.limited(to: .seconds(6)) { try await reader.next() }
                }
                let pixels = try await codec.decode(frame)
                guard generation == token, !Task.isCancelled else { break }
                if !started {
                    #if DEBUG && targetEnvironment(simulator)
                        stages["picture"] = Int(Self.milliseconds(start.duration(to: .now)))
                    #endif
                    let old = renderer
                    renderer = screen
                    header = video
                    old?.clear()
                }
                screen.show(pixels)
                started = true
                channel.write(frame.acknowledgement)
            }
        } catch let fault as LinkFailure {
            return fault == .disconnected || fault == .timeout
        } catch let error as NWError {
            if case .posix = error { return true }
        } catch {}
        return false
    }

    #if DEBUG && targetEnvironment(simulator)
        func interruptFixture() {
            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestHost") { stream?.close() }
        }
    #endif

    private func startSampling(_ token: UUID) {
        meter = PlaybackMeter()
        sampling?.cancel()
        sampling = Task { [weak self] in
            while !Task.isCancelled {
                do { try await Task.sleep(for: .seconds(1)) } catch { return }
                guard let self, generation == token, live else { return }
                framesPerSecond = meter.sample()
            }
        }
    }

    private func pause() {
        sampling?.cancel()
        sampling = nil
        turnOffInput()
        stream?.close()
        stream = nil
        live = false
        framesPerSecond = nil
        firstPicture = nil
        renderer?.onFailure = nil
        renderer?.onPresented = nil
    }

    func stop(keepPicture: Bool = false) {
        generation = UUID()
        prepared?.stream.close()
        prepared = nil
        pause()
        guard !keepPicture else { return }
        renderer?.clear()
        renderer = nil
        endpoint = nil
        source = nil
        header = nil
    }

    func turnOffInput() {
        unwritten += (pending.compactMap(\.words) + line.map { $0.kind == .type ? $0.text : "" }).joined()
        line.removeAll()
        leading = false
        writing = false
        inputID = UUID()
        commands?.cancel()
        commands = nil
        deadline?.cancel()
        deadline = nil
        input?.close()
        input = nil
        pending.removeAll()
        motion = PointerQueue()
        controlMs = nil
        controlling = false
        requesting = false
    }

    func turnOnInput() {
        guard live, let header, header.allowsInput, let endpoint, !requesting, !controlling else { return }
        turnOffInput()
        controlNotice = nil
        let id = inputID
        requesting = true
        commands = Task { [weak self] in
            do {
                let channel = try await endpoint.open(.input, opening: LinkMessage.encode(header.id))
                defer { channel.close() }
                guard !Task.isCancelled, let self, inputID == id, live else { return }
                channel.stayActive()
                input = channel
                controlling = true
                requesting = false
                while !Task.isCancelled {
                    let reply = try await channel.read(count: 1)
                    guard !Task.isCancelled, inputID == id else { return }
                    let receipt = reply.first.flatMap(ControlReceipt.init)
                    if receipt == .refused || receipt == .taken {
                        // Said outright: what was refused was not done, nor
                        // what was sent after it.
                        turnOffInput()
                        controlNotice = receipt == .taken ? .taken : .window
                        return
                    }
                    guard receipt == .done, !pending.isEmpty else { throw LinkFailure.rejected }
                    let arrived = pending.removeFirst()
                    let elapsed = Self.milliseconds(arrived.time.duration(to: .now))
                    if arrived.leads { advance() }
                    if let fresh = motion.release(pending: pending.count) { send(fresh) }
                    if pending.isEmpty {
                        if controlMs == nil || previousReceipt.duration(to: .now) > .milliseconds(200) {
                            controlMs = elapsed
                            previousReceipt = .now
                        }
                        deadline?.cancel()
                        deadline = nil
                    }
                }
            } catch {
                guard !Task.isCancelled, let self, inputID == id else { return }
                controlNotice = controlling ? .interruption(unanswered: !pending.isEmpty) : .refused
                turnOffInput()
            }
        }
    }

    func send(_ packet: ControlPacket) {
        guard controlling, live, packet.valid else { return }
        // Pressed after a text was sent: it comes after its last word too.
        if leading, packet.kind != .move, packet.kind != .scroll {
            line.append(packet)
        } else {
            deliver(packet)
        }
    }

    /// Writes a text on the computer, in pieces it takes, each once the one
    /// before it has arrived. What did not arrive is kept for `takeUnwritten`.
    func write(_ text: String) {
        guard controlling, live else {
            unwritten += text
            return
        }
        let pieces = text.filter { $0 != "\0" }.parts(atMost: ControlPacket.longestText)
        line += pieces.map { ControlPacket(.type, text: $0) }
        if !leading { advance() }
    }

    /// The words control ended before: they are not on the computer, or are
    /// not known to be.
    func takeUnwritten() -> String {
        defer { unwritten = "" }
        return unwritten
    }

    private func advance() {
        leading = !line.isEmpty
        guard leading else {
            writing = false
            return
        }
        // On a way that is closing it stays in line, and is given back.
        guard input?.active == true else { return }
        let next = line.removeFirst()
        writing = line.contains { $0.kind == .type }
        deliver(next, leads: true)
    }

    private func deliver(_ packet: ControlPacket, leads: Bool = false) {
        guard controlling, live, let input, input.active else { return }
        guard let packet = motion.admit(packet, pending: pending.count) else { return }
        guard pending.count < 32, let data = try? LinkMessage.encode(packet) else {
            line.insert(packet, at: 0)
            lostReceipt()
            return
        }
        let id = inputID
        if deadline == nil {
            deadline = Task { [weak self] in
                while let self, inputID == id, let time = pending.first?.time {
                    // This thread may have been busy for longer than that: an
                    // answer that is here already has its turn first.
                    let limit = max(time + .seconds(2), .now + .milliseconds(250))
                    do { try await Task.sleep(until: limit, clock: .continuous) } catch { return }
                    if !Task.isCancelled, inputID == id, pending.first?.time == time {
                        lostReceipt()
                        return
                    }
                }
            }
        }
        pending.append(Sent(time: .now, words: packet.kind == .type ? packet.text : nil, leads: leads))
        input.write(data)
    }
    private func lostReceipt() {
        turnOffInput()
        controlNotice = .unconfirmed
    }
}
