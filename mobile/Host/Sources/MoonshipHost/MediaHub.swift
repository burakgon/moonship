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
            guard let view = active[id], view.viewer.owner == pin, view.source.header.allowsInput, view.video.active
            else {
                try await stream.reply(Data([0]))
                return
            }
            // Taken anew before this Mac saw the former way close.
            view.control?.close()
            active[id]?.control = stream
            defer { if active[id]?.control === stream { active[id]?.control = nil } }
            takeOver(for: pin)
            try await stream.confirm()
            stream.stayActive()
            while !Task.isCancelled {
                let packet = try await stream.message(ControlPacket.self, maximum: 4096)
                // Taken over by another device: nothing more is done for this
                // one, which is being told.
                guard active[id] == nil || active[id]?.control === stream else { continue }
                guard active[id] != nil, view.video.active else { throw LinkFailure.rejected }
                do {
                    try view.source.perform(packet)
                    try await stream.send(Data([ControlReceipt.done.rawValue]))
                } catch {
                    try await stream.reply(Data([ControlReceipt.refused.rawValue]))
                    return
                }
            }
        default: throw LinkFailure.invalid
        }
    }

    /// This Mac has one pointer and one keyboard: the device that takes
    /// control last has them, and the one that had them is told, in the
    /// place of its next receipt. The windows of one device go on as they are.
    private func takeOver(for pin: Data) {
        for (id, view) in active where view.viewer.owner != pin {
            guard let former = view.control else { continue }
            active[id]?.control = nil
            Task {
                try? await former.send(Data([ControlReceipt.taken.rawValue]))
                // It hangs up once it has read this. One that does not is let go.
                try? await Task.sleep(for: .seconds(2))
                former.close()
            }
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
