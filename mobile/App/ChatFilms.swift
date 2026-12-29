import AVFoundation
import AVKit
import MoonshipBridge
import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

// Videos: one from the library goes with a message as a file, and one that a chat has plays where it stands.

/// A video as the library hands it over: a file of ours, which goes once it was read.
struct PickedFilm: Transferable {
    let file: URL
    /// Agents take single pictures of it: longer ones help nobody.
    static let most = 50 << 20

    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(importedContentType: .movie) { received in
            let size = (try? received.file.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0
            guard size <= most else { throw TooLarge() }
            let own = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString + "-" + received.file.lastPathComponent)
            try FileManager.default.copyItem(at: received.file, to: own)
            return PickedFilm(file: own)
        }
    }

    struct TooLarge: LocalizedError {
        var errorDescription: String? { String(localized: "This video is larger than 50 MB. Shorten it, or send a part.") }
    }
}

extension Attachment {
    static func isFilm(_ name: String) -> Bool {
        UTType(filenameExtension: (name as NSString).pathExtension)?.conforms(to: .movie) == true
            // TypeScript has the ending of a film.
            && !["ts", "mts"].contains((name as NSString).pathExtension.lowercased())
    }

    /// A photo or a video of the library, as what it is.
    static func picked(_ item: PhotosPickerItem) async throws -> Attachment {
        guard !item.supportedContentTypes.contains(where: { $0.conforms(to: .movie) }) else {
            guard let film = try await item.loadTransferable(type: PickedFilm.self) else { throw CocoaError(.fileReadUnknown) }
            defer { try? FileManager.default.removeItem(at: film.file) }
            let long = try? await AVURLAsset(url: film.file).load(.duration).seconds
            let ending = film.file.pathExtension.isEmpty ? "mov" : film.file.pathExtension.lowercased()
            let name = String(localized: "Video") + (long.map { " " + ChatFilm.time($0).replacing(":", with: ".") } ?? "") + "." + ending
            return Attachment(bytes: try Data(contentsOf: film.file, options: .mappedIfSafe), name: name)
        }
        return try await photo(item)
    }
}

/// A video of a message: a press brings it here, and it plays in its place.
struct ChatFilm: View {
    let file: ChatSentFile
    let feed: ChatFeed
    let widest: CGFloat?
    @State private var screen: AVPlayerViewController?
    @ScaledMetric(relativeTo: .body) private var width: CGFloat = 280

    /// "0:12".
    nonisolated static func time(_ seconds: Double) -> String {
        guard seconds.isFinite, seconds >= 0 else { return "" }
        let whole = Int(seconds.rounded())
        return "\(whole / 60):" + String(format: "%02d", whole % 60)
    }

    var body: some View {
        let wide = min(width, widest ?? width)
        Group {
            if let screen {
                ChatFilmScreen(screen: screen).frame(width: wide, height: wide * 9 / 16)
                    .clipShape(.rect(cornerRadius: 12)).accessibilityIdentifier("chat-film-plays")
            } else {
                let transfer = file.path.flatMap { feed.fetched.coming[$0] }
                VStack(alignment: .trailing, spacing: 4) {
                    Button { feed.fetched.bring(file) { screen = play($0) } } label: {
                        ZStack {
                            Rectangle().fill(Plane.field)
                            if transfer == nil {
                                Image(systemName: "play.circle.fill").font(.system(size: 44)).foregroundStyle(Ink.secondary)
                            } else {
                                ProgressView()
                            }
                        }
                        .frame(width: wide, height: wide * 9 / 16).clipShape(.rect(cornerRadius: 12)).contentShape(.rect)
                    }
                    .buttonStyle(.plain).disabled(file.path == nil || transfer != nil)
                    .accessibilityLabel(Text("Play \(file.name)")).accessibilityIdentifier("chat-film")
                    let lost = file.path.flatMap { feed.fetched.lost[$0] }
                    Text(verbatim: lost ?? ChatVisible.text(file.name) + " · " + file.about).chatFont(size: ChatType.small)
                        .foregroundStyle(Ink.secondary).lineLimit(2)
                }
                .frame(width: wide, alignment: .trailing)
            }
        }
        .contextMenu {
            if let path = file.path {
                Button("Share…", systemImage: "square.and.arrow.up") { feed.fetched.press(file, .share) }
                Button("Copy Path", systemImage: "doc.on.doc") { UIPasteboard.general.string = path }
            }
        }
        .onDisappear { screen?.player?.pause() }
    }

    private func play(_ file: URL) -> AVPlayerViewController {
        let screen = AVPlayerViewController()
        screen.player = AVPlayer(url: file)
        screen.view.backgroundColor = .black
        screen.player?.play()
        return screen
    }
}
