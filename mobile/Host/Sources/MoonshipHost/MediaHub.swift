import Foundation
import MoonshipLink

/// The input capability is scoped to one active capture and its client
/// certificate. Closing that capture invalidates its input channel.
@MainActor
final class MediaHub: Sendable {
    private struct Viewer: Hashable {
        let owner: Data
        let id: UUID
    }
    private struct View {
        let viewer: Viewer
        let sourceID: String
        let video: DirectStream
        let source: LiveCapture
        var control: DirectStream?
    }
    private var active = [UUID: View]()
    private var opening = Set<Viewer>()
    nonisolated init() {}

    func handle(_ channel: LinkChannel, stream: DirectStream, pin: Data, settings: HostStore.Settings) async throws {
        switch channel {
        case .displays:
            try await stream.confirm()
            let catalog = try await LiveCapture.catalog(settings)
            try await stream.reply(LinkMessage.encode(catalog))
        case .video:
            guard settings.screens else {
                try await stream.reply(Data([0]))
                return
            }
            try await stream.confirm()
            let request = try await stream.limited(to: .seconds(4)) {
                try await stream.message(VideoRequest.self, maximum: 1024)
            }
            try await share(request, stream: stream, pin: pin, settings: settings)
        case .input:
            guard settings.screens, settings.input else {
                try await stream.reply(Data([0]))
                return
            }
            let id = try await stream.limited(to: .seconds(3)) { try await stream.message(UUID.self, maximum: 128) }
            guard let view = active[id], view.viewer.owner == pin, view.source.header.allowsInput, view.video.active,
                view.control == nil
            else {
                try await stream.reply(Data([0]))
                return
            }
            active[id]?.control = stream
            defer { if active[id]?.control === stream { active[id]?.control = nil } }
            try await stream.confirm()
            stream.stayActive()
            while !Task.isCancelled {
                let packet = try await stream.message(ControlPacket.self, maximum: 4096)
                guard active[id]?.control === stream, view.video.active else { throw LinkFailure.rejected }
                do {
                    try view.source.perform(packet)
                    try await stream.send(Data([1]))
                } catch {
                    try await stream.reply(Data([0]))
                    return
                }
            }
        default: throw LinkFailure.invalid
        }
    }

    /// An authenticated viewer can replace its own lost transport while
    /// its old peer is still waiting for acknowledgements. A different
    /// device, another window and a legacy client retain independent slots.
    private func start(_ request: VideoRequest, stream: DirectStream, pin: Data, settings: HostStore.Settings)
        async throws -> LiveCapture
    {
        let viewer = Viewer(owner: pin, id: request.viewer ?? UUID())
        guard !opening.contains(viewer) else { throw LinkFailure.unavailable }
        let old = active.values.first { $0.viewer == viewer }
        if let old {
            guard old.sourceID == request.source else { throw LinkFailure.rejected }
            active.removeValue(forKey: old.source.header.id)
            old.control?.close()
            old.video.close()
        } else {
            let devices = active.values.filter { $0.viewer.owner == pin }.count
            let pending = opening.filter { $0.owner == pin }.count
            guard active.count + opening.count < 4, devices + pending < 2 else {
                throw LinkFailure.overflow
            }
        }
        opening.insert(viewer)
        defer { opening.remove(viewer) }
        await old?.source.stop()
        guard stream.active, !Task.isCancelled else { throw LinkFailure.disconnected }
        let capture = try await LiveCapture.select(request, settings: settings)
        guard stream.active, !Task.isCancelled else { throw LinkFailure.disconnected }
        do {
            try await capture.start()
            guard stream.active, !Task.isCancelled else { throw LinkFailure.disconnected }
        } catch {
            await capture.stop()
            throw error
        }
        active[capture.header.id] = View(
            viewer: viewer, sourceID: request.source, video: stream, source: capture)
        return capture
    }

    private func finish(_ id: UUID) async {
        // A replacement may have already revoked this capture.
        guard let view = active.removeValue(forKey: id) else { return }
        view.control?.close()
        await view.source.stop()
    }

    private func share(_ request: VideoRequest, stream: DirectStream, pin: Data, settings: HostStore.Settings)
        async throws
    {
        stream.stayActive()
        let capture = try await start(request, stream: stream, pin: pin, settings: settings)
        do {
            try await VideoFlow.run(
                stream, header: capture.header.negotiating(request), quality: request.quality, frames: capture.frames)
        } catch {
            await finish(capture.header.id)
            throw error
        }
        await finish(capture.header.id)
    }
}
