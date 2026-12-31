import AVFoundation
import CoreImage
import MoonshipBridge
import MoonshipLink
import Observation
import UIKit

/// How much a device's pictures may weigh, by the quality a person chose.
/// `needed`: how many pixels of this phone its longer side fills.
struct DeviceWatching: Equatable {
    let edge: Int
    let rate: Int
    let bits: Int

    init(_ quality: LiveQuality, needed: CGFloat) {
        // In steps, so that a turn or a line at the foot begins nothing anew.
        let enough = [960, 1280, 1600, 1920].first { CGFloat($0) >= needed } ?? 2048
        switch quality {
        case .adaptive: (edge, rate, bits) = (enough, 60, 8_000_000)
        case .sharp: (edge, rate, bits) = (2048, 60, 16_000_000)
        case .lowData: (edge, rate, bits) = (960, 30, 1_800_000)
        }
    }

    /// For one that is only there to be glanced at, over a chat.
    init(smallOver constrained: Bool) { (edge, rate, bits) = (480, constrained ? 5 : 20, constrained ? 200_000 : 700_000) }
}

/// The pictures of the device in front, from the line to this phone's glass.
///
/// What comes of one watch is taken in its order: a screen, and the pictures
/// of it, each decoded after the one before. A watch that takes the place of
/// another, for a sharper picture or as the device was turned, does so with
/// its first picture, so that nothing goes dark between them.
@MainActor @Observable
final class DevicePlayback {
    private(set) var renderer: LiveRenderer?
    /// The screen that the picture in sight is of.
    private(set) var screen: DeviceScreen?
    /// Why nothing comes of it now.
    private(set) var wait: DeviceWait?
    /// Its picture is in sight, and is how the device looks now.
    private(set) var live = false
    private(set) var framesPerSecond: Int?

    private enum Piece: Sendable {
        case screen(DeviceScreen)
        case picture(VideoFrame)
        case waits(DeviceWait)
    }
    private struct Watch {
        let number: UInt32
        let pieces: AsyncStream<Piece>.Continuation
    }
    @ObservationIgnored private var current: Watch?
    /// Asked for, and without a picture so far.
    @ObservationIgnored private var next: Watch?
    @ObservationIgnored private var count: UInt32 = 0
    @ObservationIgnored private(set) var device: Device.ID?
    @ObservationIgnored private var meter = PlaybackMeter()
    @ObservationIgnored private var sampling: Task<Void, Never>?
    /// It is made of the same pictures.
    @ObservationIgnored var film: DeviceFilm?

    // MARK: The watches

    func watch(_ device: Device.ID, _ how: DeviceWatching, on line: DeviceLine) {
        if let next { leaves(next, line) }
        next = nil
        if self.device != device {
            forget(line)
            self.device = device
        }
        count += 1
        let (stream, pieces) = AsyncStream<Piece>.makeStream()
        let number = count
        next = Watch(number: number, pieces: pieces)
        Task { await plays(stream, number, line) }
        line.say(
            "watch",
            [
                "watch": .number(Double(number)), "device": .string(device), "as": .string("h264"),
                "edge": .number(Double(how.edge)), "rate": .number(Double(how.rate)),
                "bits": .number(Double(how.bits)),
            ])
    }

    /// The line is gone. The last picture stays, for as long as that takes.
    func lost() {
        for watch in [current, next] { watch?.pieces.finish() }
        (current, next, live, framesPerSecond) = (nil, nil, false, nil)
        sampling?.cancel()
    }

    /// Nothing is watched any more.
    func stop(_ line: DeviceLine?) {
        if let next { leaves(next, line) }
        forget(line)
        lost()
    }

    private func forget(_ line: DeviceLine?) {
        if let current { leaves(current, line) }
        (current, renderer, screen, wait) = (nil, nil, nil, nil)
        (live, device, framesPerSecond) = (false, nil, nil)
    }

    private func leaves(_ watch: Watch, _ line: DeviceLine?) {
        watch.pieces.finish()
        line?.say("unwatch", ["watch": .number(Double(watch.number))])
    }

    // MARK: What comes

    func takes(_ frame: VideoFrame, of number: UInt32) { watch(number)?.pieces.yield(.picture(frame)) }

    func hears(_ told: ChatValue) {
        guard let number = told["watch"]?.int.flatMap(UInt32.init(exactly:)), let watch = watch(number) else { return }
        switch told["is"]?.string {
        case "screen": if let screen = DeviceScreen(told) { watch.pieces.yield(.screen(screen)) }
        case "waits": watch.pieces.yield(.waits(DeviceWait(told)))
        case "ended": watch.pieces.yield(.waits(.fault(told["why"]?.string)))
        default: break
        }
    }

    private func watch(_ number: UInt32) -> Watch? {
        current?.number == number ? current : next?.number == number ? next : nil
    }

    private func plays(_ pieces: AsyncStream<Piece>, _ number: UInt32, _ line: DeviceLine) async {
        let of: [String: ChatValue] = ["watch": .number(Double(number))]
        var codec: LiveDecoder?
        var screen: DeviceScreen?
        var output: LiveRenderer?
        var asked = false
        func puts(away codec: LiveDecoder?) {
            // To end one can take a while, and nobody waits for that.
            if let codec { Task.detached(priority: .utility) { await codec.stop() } }
        }
        defer { puts(away: codec) }
        for await piece in pieces {
            guard watch(number) != nil else { return }
            switch piece {
            case .waits(let why):
                wait = why
                if why != .dark { live = false }
            case .screen(let told):
                // It is on again, as it was before.
                if wait == .dark { wait = nil }
                if told == screen, codec != nil { continue }
                puts(away: codec)
                (codec, screen, output, asked) = (LiveDecoder(), told, nil, false)
            case .picture(let frame):
                guard let decoder = codec, let screen else { continue }
                func saw() { line.say("ack", of.merging(["number": .number(Double(frame.number))]) { one, _ in one }) }
                // A decoder takes its time to begin, and that is not the line's.
                let first = output == nil
                if first { saw() }
                let pixels = try? await decoder.decode(frame)
                guard watch(number) != nil else { return }
                if !first { saw() }
                guard let pixels else {
                    // The next whole one begins anew. The later ones are made
                    // of this, and nobody can read them before that.
                    puts(away: decoder)
                    codec = LiveDecoder()
                    if !asked { line.say("whole", of) }
                    asked = true
                    continue
                }
                asked = false
                // The last pictures of a screen that goes off come after that is said.
                if wait != nil, wait != .dark { wait = nil }
                let shown = output ?? begins(screen, number, line)
                output = shown
                shown.show(pixels)
                film?.add(pixels, at: frame.micros)
            }
        }
    }

    /// The first picture of a screen is here: from now on this is in sight.
    private func begins(_ screen: DeviceScreen, _ number: UInt32, _ line: DeviceLine) -> LiveRenderer {
        let fresh = LiveRenderer()
        fresh.onPresented = { [weak self, weak fresh] in
            guard let self, renderer === fresh else { return }
            meter.presented()
            if !live, wait == nil || wait == .dark {
                live = true
                measures()
            }
        }
        if let next, next.number == number {
            if let current { leaves(current, line) }
            (current, self.next) = (next, nil)
        }
        // The one before stays on the glass until this one is on it.
        (renderer, self.screen) = (fresh, screen)
        return fresh
    }

    private func measures() {
        meter = PlaybackMeter()
        sampling?.cancel()
        sampling = Task { [weak self] in
            while (try? await Task.sleep(for: .seconds(1))) != nil {
                guard let self, live else { return }
                framesPerSecond = meter.sample()
            }
        }
    }
}

/// A film of a device's screen, made on this phone of the pictures as they
/// come. A device that is turned meanwhile stands in the middle of it.
final class DeviceFilm: Sendable {
    let began = Date.now
    private struct Shot: Sendable {
        let picture: DecodedImage
        let micros: UInt64
    }
    private let shots: AsyncStream<Shot>.Continuation
    private let made: Task<URL, any Error>

    /// `name`: of the file, without its ending.
    init(_ name: String) {
        let (stream, shots) = AsyncStream<Shot>.makeStream()
        self.shots = shots
        made = Task.detached(priority: .userInitiated) { try await Self.makes(stream, name) }
    }

    func add(_ picture: DecodedImage, at micros: UInt64) { shots.yield(Shot(picture: picture, micros: micros)) }

    /// Where it is, once it is written to its end.
    func end() async throws -> URL {
        shots.finish()
        return try await made.value
    }

    struct Nothing: LocalizedError {
        var errorDescription: String? { String(localized: "Nothing was recorded.") }
    }

    private static func makes(_ shots: AsyncStream<Shot>, _ name: String) async throws -> URL {
        let folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let file = folder.appending(path: name + ".mp4")
        var reel: Reel?
        var last: (shot: Shot, came: ContinuousClock.Instant)?
        var first: UInt64 = 0
        do {
            for await shot in shots {
                if reel == nil { (reel, first) = (try Reel(file, like: shot.picture.image), shot.micros) }
                if let last, shot.micros <= last.shot.micros { continue }
                last = (shot, .now)
                try reel?.put(shot.picture.image, at: shot.micros - first)
            }
            guard let reel, let last else { throw Nothing() }
            // A screen that stood still at the end is seen for as long as it did.
            let stood = last.came.duration(to: .now).components
            let after = UInt64(stood.seconds) * 1_000_000 + UInt64(stood.attoseconds / 1_000_000_000_000)
            try await reel.end(with: last.shot.picture.image, at: last.shot.micros - first + max(1, after))
            return file
        } catch {
            try? FileManager.default.removeItem(at: folder)
            throw error
        }
    }

    /// Writes pictures into a file, all of them in the shape of the first one.
    private final class Reel {
        private let writer: AVAssetWriter
        private let input: AVAssetWriterInput.PixelBufferReceiver
        private let size: CGSize
        private let context = CIContext(options: [.cacheIntermediates: false])

        init(_ file: URL, like image: CVPixelBuffer) throws {
            let (width, height) = (CVPixelBufferGetWidth(image), CVPixelBufferGetHeight(image))
            size = CGSize(width: width, height: height)
            writer = try AVAssetWriter(outputURL: file, fileType: .mp4)
            let video = AVAssetWriterInput(
                mediaType: .video,
                outputSettings: [
                    AVVideoCodecKey: AVVideoCodecType.h264, AVVideoWidthKey: width, AVVideoHeightKey: height,
                    AVVideoCompressionPropertiesKey: [AVVideoAverageBitRateKey: 12_000_000],
                ])
            input = writer.inputPixelBufferReceiver(
                for: video,
                pixelBufferAttributes: CVPixelBufferCreationAttributes(
                    pixelFormatType: CVPixelFormatType(rawValue: CVPixelBufferGetPixelFormatType(image)),
                    size: CVImageSize(width: width, height: height)))
            try writer.start()
            writer.startSession(atSourceTime: .zero)
        }

        private static func time(_ micros: UInt64) -> CMTime { CMTime(value: Int64(micros), timescale: 1_000_000) }

        /// Where the writer is not through with those before, this one is left out.
        func put(_ image: CVPixelBuffer, at micros: UInt64) throws {
            if let fits = try fits(image) { _ = try input.appendImmediately(fits, with: Self.time(micros)) }
        }

        func end(with image: CVPixelBuffer, at micros: UInt64) async throws {
            if let fits = try fits(image) { try await input.append(fits, with: Self.time(micros)) }
            input.finish()
            await writer.finishWriting()
            guard writer.status == .completed else { throw writer.error ?? Nothing() }
        }

        /// The picture itself, or where the device was turned meanwhile, that
        /// in the middle of one of this shape.
        private func fits(_ image: CVPixelBuffer) throws -> CVReadOnlyPixelBuffer? {
            nonisolated(unsafe) let image = image
            let own = CGSize(width: CVPixelBufferGetWidth(image), height: CVPixelBufferGetHeight(image))
            if own == size { return CVReadOnlyPixelBuffer(unsafeBuffer: image) }
            guard let room = try input.pixelBufferPool?.makeMutablePixelBuffer() else { return nil }
            let by = min(size.width / own.width, size.height / own.height)
            let all = CGRect(origin: .zero, size: size)
            let turned = CIImage(cvPixelBuffer: image).transformed(by: CGAffineTransform(scaleX: by, y: by))
                .transformed(
                    by: CGAffineTransform(
                        translationX: (size.width - own.width * by) / 2, y: (size.height - own.height * by) / 2))
                .composited(over: CIImage(color: .black).cropped(to: all))
            room.withUnsafeBuffer {
                context.render(turned, to: $0, bounds: all, colorSpace: CGColorSpace(name: CGColorSpace.sRGB))
            }
            return CVReadOnlyPixelBuffer(room)
        }
    }
}
