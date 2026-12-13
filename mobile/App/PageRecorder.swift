import AVKit
import MoonshipBridge
import SwiftUI
import WebKit

/// A separate folder for each clip keeps the share name readable while
/// sheets, uploads and AVPlayer may hold different revisions of the clip.
final class PageClip: Identifiable, Sendable {
    let id = UUID()
    let url: URL

    init() throws {
        let folder = FileManager.default.temporaryDirectory.appending(
            path: "Moonship-Recordings", directoryHint: .isDirectory
        )
        .appending(path: id.uuidString, directoryHint: .isDirectory)
        try FileManager.default.createDirectory(
            at: folder, withIntermediateDirectories: true,
            attributes: [.protectionKey: FileProtectionType.complete])
        url = folder.appending(path: "Preview.mp4")
    }

    deinit { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }

    static func cleanPreviousLaunch() {
        let root = FileManager.default.temporaryDirectory.appending(
            path: "Moonship-Recordings", directoryHint: .isDirectory)
        try? FileManager.default.removeItem(at: root)
    }
}

@MainActor @Observable
final class PageRecorder {
    private(set) var started: Date?
    private(set) var finishing = false
    private(set) var clip: PageClip?
    var failure: String?
    @ObservationIgnored private var job: Task<Void, Never>?

    func start(in web: WKWebView) {
        guard job == nil else { return }
        failure = nil
        started = Date()
        job = Task { [weak web] in
            defer {
                finishing = false
                started = nil
                job = nil
            }
            guard let web else { return }
            var movie: PageMovie?
            do {
                let file = try PageClip()
                let clock = ContinuousClock()
                let beginning = clock.now
                func elapsed() -> Double {
                    let duration = beginning.duration(to: clock.now).components
                    return min(60, Double(duration.seconds) + Double(duration.attoseconds) * 1e-18)
                }
                while started != nil && elapsed() < 60 {
                    try Task.checkCancellation()
                    let tick = clock.now
                    guard web.window != nil, web.bounds.width > 1, web.bounds.height > 1 else { break }
                    let configuration = WKSnapshotConfiguration()
                    configuration.afterScreenUpdates = false
                    let screenScale = max(1, web.traitCollection.displayScale)
                    let maxEdge = max(web.bounds.width, web.bounds.height) * screenScale
                    configuration.snapshotWidth = NSNumber(value: web.bounds.width * min(1, 1280 / maxEdge))
                    let snapshot = try await web.takeSnapshot(configuration: configuration)
                    try Task.checkCancellation()
                    guard let image = snapshot.cgImage else { throw CocoaError(.fileReadUnknown) }
                    if movie == nil {
                        let ratio = min(1, 1280 / Double(max(image.width, image.height)))
                        let width = max(16, Int(Double(image.width) * ratio / 2) * 2)
                        let height = max(16, Int(Double(image.height) * ratio / 2) * 2)
                        movie = try PageMovie(url: file.url, width: width, height: height)
                    }
                    try await movie?.append(image, at: elapsed())
                    try await clock.sleep(until: tick.advanced(by: .milliseconds(84)), tolerance: .milliseconds(5))
                }
                try Task.checkCancellation()
                guard let movie else { throw CocoaError(.fileWriteUnknown) }
                finishing = true
                started = nil
                _ = try await movie.finish(at: elapsed())
                try Task.checkCancellation()
                clip = file
            } catch {
                await movie?.cancel()
                if !Task.isCancelled { failure = error.localizedDescription }
            }
        }
    }

    func stop() {
        if started != nil {
            finishing = true
            started = nil
        }
    }
    func discard() {
        job?.cancel()
        started = nil
        clip = nil
        failure = nil
    }
}

struct MovieReview: View {
    let clip: PageClip
    let host: Computer
    let terminal: Terminal?
    let discard: () -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var player: AVPlayer?
    @State private var sending = false
    @State private var path: String?
    @State private var issue: String?

    var body: some View {
        VStack(spacing: 16) {
            VideoPlayer(player: player).clipShape(.rect(cornerRadius: 18))
                .onAppear { player = AVPlayer(url: clip.url) }
                .onDisappear {
                    player?.pause()
                    player = nil
                }
                .accessibilityIdentifier("clip-player")
            HStack(spacing: 14) {
                Button("Discard recording", systemImage: "trash", role: .destructive) {
                    discard()
                    dismiss()
                }.labelStyle(.iconOnly).buttonStyle(IconAction()).foregroundStyle(StatusInk.error.color)
                Spacer()
                if sending { ProgressView() }
                Button("Upload", systemImage: "laptopcomputer", action: upload)
                    .disabled(sending || !host.canInteract).buttonStyle(.bordered)
                ShareLink(item: clip.url).prominentAction()
            }.disabled(sending)
        }.padding(.horizontal, 16).padding(.bottom, 10)
            .sheetTitle("Page recording")
            .alert(
                "Preview uploaded", isPresented: Binding(get: { path != nil }, set: { if !$0 { path = nil } }),
                presenting: path
            ) { result in
                Button("Copy path") { UIPasteboard.general.string = result }
                if let terminal, !terminal.raw {
                    Button("Add to agent draft") {
                        if let reference = try? AttachmentReference(name: clip.url.lastPathComponent, path: result) {
                            terminal.agent.files.append(reference)
                            dismiss()
                        }
                    }
                }
                Button("Done", role: .cancel) {}
            } message: {
                Text(verbatim: $0)
            }
            .alert("Upload", isPresented: Binding(get: { issue != nil }, set: { if !$0 { issue = nil } })) {
                Button("OK", role: .cancel) {}
            } message: {
                Text(verbatim: issue ?? "")
            }
    }

    private func upload() {
        guard let session = host.ssh, host.canInteract else { return }
        sending = true
        Task {
            defer { sending = false }
            do {
                let attachment = try await Attachment.read(clip.url)
                guard host.ssh === session, host.canInteract else { throw BridgeFailure.disconnected }
                let saved = try await session.upload(attachment.bytes, name: attachment.name)
                guard host.ssh === session else { throw BridgeFailure.disconnected }
                path = saved
            } catch { issue = error.localizedDescription }
        }
    }
}
