import AppKit
import CoreGraphics
import CoreMedia
import CoreVideo
import Foundation
import MoonshipLink
import ScreenCaptureKit

/// ScreenCaptureKit output is read on a serial capture queue. Preserve
/// only the latest unencoded IOSurface when the peer falls behind.
private final class ScreenOutput: NSObject, SCStreamDelegate, SCStreamOutput, Sendable {
    let sink: AsyncThrowingStream<CaptureSample, any Error>.Continuation
    init(_ sink: AsyncThrowingStream<CaptureSample, any Error>.Continuation) { self.sink = sink }
    func stream(_ stream: SCStream, didStopWithError error: any Error) {
        sink.finish(throwing: LinkFailure.disconnected)
    }

    func stream(
        _ stream: SCStream, didOutputSampleBuffer sampleBuffer: CMSampleBuffer, of outputType: SCStreamOutputType
    ) {
        guard outputType == .screen, sampleBuffer.isValid, sampleBuffer.numSamples == 1,
            let details = CMSampleBufferGetSampleAttachmentsArray(sampleBuffer, createIfNecessary: false)
                as? [[SCStreamFrameInfo: Any]],
            let raw = details.first?[.status] as? Int, let status = SCFrameStatus(rawValue: raw)
        else { return }
        switch status {
        case .complete, .started:
            guard let image = sampleBuffer.imageBuffer else { return }
            sink.yield(CaptureSample(image))
        case .stopped, .blank, .suspended:
            sink.finish(throwing: LinkFailure.unavailable)
        default: break
        }
    }
}

@MainActor
final class LiveCapture {
    enum Target {
        case display(CGDirectDisplayID)
        case window(CGWindowID, pid_t)
        #if DEBUG
            case test
        #endif
    }
    let target: Target
    let header: VideoHeader
    let frames: AsyncThrowingStream<CaptureSample, any Error>
    private let output: ScreenOutput
    private let stream: SCStream?
    private let queue = DispatchQueue(label: "Moonship capture", qos: .userInteractive)
    #if DEBUG
        private var synthetic: Task<Void, Never>?
        private let pointer = TestPointer()
    #endif

    static func catalog(_ settings: HostStore.Settings) async throws -> ScreenCatalog {
        guard settings.screens else { return .init(state: .off) }
        #if DEBUG
            if HostStore.fixtureDirectory != nil {
                return .init(
                    state: .available, allowsInput: settings.input,
                    sources: [
                        .init(id: "sample-mac", kind: .display, name: "Studio", title: "", width: 1600, height: 1000),
                        .init(
                            id: "sample-web", kind: .browser, name: "Browser", title: "Orbit", width: 1280, height: 720),
                        .init(
                            id: "sample-sim", kind: .simulator, name: "Simulator", title: "Duo", width: 720,
                            height: 1248),
                    ])
            }
        #endif
        guard CGPreflightScreenCaptureAccess() else { return .init(state: .permission) }
        let available = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
        let displays = available.displays.compactMap { display -> SharedSurface? in
            let info = Self.surface(display)
            return info.valid ? info : nil
        }
        let windows = available.windows.compactMap { Self.surface($0) }.sorted {
            $0.name.localizedStandardCompare($1.name) == .orderedAscending
        }
        return .init(
            state: .available, allowsInput: settings.input && AXIsProcessTrusted(),
            sources: Array((displays + windows).prefix(512)))
    }

    private static func surface(_ display: SCDisplay) -> SharedSurface {
        let number = display.displayID
        let name =
            NSScreen.screens.first { screen in
                (screen.deviceDescription[.init("NSScreenNumber")] as? NSNumber)?.uint32Value == number
            }?.localizedName ?? "Mac"
        return .init(
            id: "display-\(number)", kind: .display, name: name, title: "", width: display.width, height: display.height
        )
    }

    private static func surface(_ window: SCWindow) -> SharedSurface? {
        guard window.isOnScreen, window.windowLayer == 0, let process = window.owningApplication,
            process.processID != getpid(), window.frame.width >= 64, window.frame.height >= 64,
            window.frame.width <= 32768, window.frame.height <= 32768
        else { return nil }
        let title = String((window.title ?? "").prefix(256))
        let app = String(process.applicationName.prefix(128))
        let id = process.bundleIdentifier.lowercased()
        let kind: SharedSurface.Kind
        if ["simulator", "emulator", "devicehub", "android.emulator"].contains(where: { id.contains($0) })
            || ["simulator", "emulator", "qemu-system-aarch64"].contains(app.lowercased())
        {
            kind = .simulator
        } else if ["chrome", "safari", "chromium", "firefox", "arc", "brave", "edge", "browser", "vivaldi", "moonship"]
            .contains(
                where: { id.contains($0) })
        {
            kind = .browser
        } else {
            kind = .window
        }
        let item = SharedSurface(
            id: "window-\(process.processID)-\(window.windowID)", kind: kind,
            name: app, title: title, width: Int(window.frame.width), height: Int(window.frame.height))
        return item.valid ? item : nil
    }

    static func select(_ request: VideoRequest, settings: HostStore.Settings) async throws -> LiveCapture {
        guard settings.screens, !request.source.isEmpty, request.source.utf8.count <= 128 else {
            throw LinkFailure.rejected
        }
        #if DEBUG
            if HostStore.fixtureDirectory != nil {
                let list = try await catalog(settings)
                guard let info = list.sources.first(where: { $0.id == request.source }) else {
                    throw LinkFailure.invalid
                }
                return try LiveCapture(
                    target: .test, filter: nil, size: CGSize(width: info.width, height: info.height),
                    quality: request.quality, allowInput: settings.input)
            }
        #endif
        guard CGPreflightScreenCaptureAccess() else { throw LinkFailure.rejected }
        let available = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
        let target: Target
        let filter: SCContentFilter
        if let screen = available.displays.first(where: { Self.surface($0).id == request.source }) {
            target = .display(screen.displayID)
            filter = SCContentFilter(display: screen, excludingWindows: [])
        } else if let window = available.windows.first(where: { Self.surface($0)?.id == request.source }),
            let process = window.owningApplication
        {
            target = .window(window.windowID, process.processID)
            filter = SCContentFilter(desktopIndependentWindow: window)
        } else {
            throw LinkFailure.unavailable
        }
        let scale = CGFloat(filter.pointPixelScale)
        let size = CGSize(width: filter.contentRect.width * scale, height: filter.contentRect.height * scale)
        return try LiveCapture(
            target: target, filter: filter, size: size, quality: request.quality,
            allowInput: settings.input && AXIsProcessTrusted())
    }

    private init(target: Target, filter: SCContentFilter?, size: CGSize, quality: LiveQuality, allowInput: Bool) throws
    {
        guard size.width >= 16, size.height >= 16, size.width <= 65536, size.height <= 65536 else {
            throw LinkFailure.invalid
        }
        self.target = target
        let scale = min(1, CGFloat(quality.edge) / max(size.width, size.height))
        let width = Int((size.width * scale / 2).rounded()) * 2
        let height = Int((size.height * scale / 2).rounded()) * 2
        header = VideoHeader(width: width, height: height, rate: quality.rate, allowsInput: allowInput)
        guard header.valid else { throw LinkFailure.invalid }
        let pair = AsyncThrowingStream<CaptureSample, any Error>.makeStream(bufferingPolicy: .bufferingNewest(1))
        frames = pair.stream
        output = ScreenOutput(pair.continuation)
        if let filter {
            let options = SCStreamConfiguration()
            options.width = width
            options.height = height
            options.minimumFrameInterval = CMTime(value: 1, timescale: Int32(quality.rate))
            options.pixelFormat = kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
            options.scalesToFit = true
            options.preservesAspectRatio = true
            options.showsCursor = true
            options.queueDepth = 3
            options.capturesAudio = false
            options.captureMicrophone = false
            let source = SCStream(filter: filter, configuration: options, delegate: output)
            try source.addStreamOutput(output, type: .screen, sampleHandlerQueue: queue)
            stream = source
        } else {
            stream = nil
        }
    }

    func start() async throws {
        #if DEBUG
            if case .test = target {
                synthetic = Task.detached(priority: .userInitiated) { [output, header, pointer] in
                    do {
                        var number = 0
                        var deadline = ContinuousClock.now
                        while !Task.isCancelled {
                            output.sink.yield(try TestPattern.sample(header, index: number, pointer: pointer.value))
                            number += 1
                            deadline = max(.now, deadline + .nanoseconds(1_000_000_000 / header.rate))
                            try await Task.sleep(until: deadline, clock: .continuous)
                        }
                    } catch { output.sink.finish(throwing: error) }
                }
                return
            }
        #endif
        guard let stream else { throw LinkFailure.unavailable }
        try await stream.startCapture()
    }

    func stop() async {
        output.sink.finish()
        #if DEBUG
            synthetic?.cancel()
            synthetic = nil
        #endif
        try? await stream?.stopCapture()
    }

    func perform(_ packet: ControlPacket) throws {
        guard header.allowsInput, packet.valid else { throw LinkFailure.rejected }
        #if DEBUG
            if case .test = target {
                pointer.set(.init(x: packet.x, y: packet.y))
                return
            }
        #endif
        try MacControl.apply(packet, to: target, header: header)
    }
}
