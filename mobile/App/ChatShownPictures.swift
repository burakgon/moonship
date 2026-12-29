import ImageIO
import MoonshipBridge
import SwiftUI
import Synchronization
import UniformTypeIdentifiers

/// The pictures that an answer names, by their numbers, and the chat that fetches them.
struct ChatOwnPictures: Equatable {
    let feed: ChatFeed
    let all: [ChatPicture]
    /// Its films and sounds.
    let media: [ChatMedia]

    @MainActor init(_ item: ChatItem, in feed: ChatFeed) {
        (self.feed, all, media) = (feed, ChatPicture.of(item), item.media)
    }

    static func == (one: Self, other: Self) -> Bool {
        one.feed === other.feed && one.all == other.all && one.media == other.media
    }

    /// Those that play under the answer, as they have no place of their own in its `blocks`.
    func playing(beside blocks: [MarkdownBlock]) -> [ChatMedia] {
        let shown = ShownPicture.playing(in: blocks)
        return media.filter { !shown.contains($0.n) }
    }

    /// Those that stand under the answer, as they have no place of their own in its `blocks`.
    func others(than blocks: [MarkdownBlock]) -> [ChatPicture] {
        guard !all.isEmpty else { return [] }
        let shown = ShownPicture.numbers(in: blocks)
        return all.filter { !shown.contains($0.n) }
    }
}

extension EnvironmentValues {
    /// Those of the answer that is drawn.
    @Entry var chatPictures: ChatOwnPictures?
}

/// The pictures that an answer shows where they are written, side by side as far as there is room, each with its
/// words under it. How large one is, is known before a byte of it is here: nothing moves as it comes.
struct ChatShownPictures: View {
    let shown: [ShownPicture]
    var said: String?
    @Environment(\.chatPictures) private var own
    @Environment(\.chatWidth) private var width
    @Environment(\.chatInset) private var inset
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure

    /// One is as large as it is, and never larger than this, or than its column is wide.
    nonisolated static let most: CGFloat = 480
    private nonisolated static let least: CGFloat = 16
    /// The words under a narrow one have at least so much room.
    private nonisolated static let words: CGFloat = 160

    nonisolated static func size(_ size: CGSize, room: CGFloat = most) -> CGSize {
        let by = min(1, min(most, room) / size.width, most / size.height)
        return CGSize(width: max(least, (size.width * by).rounded()), height: max(least, (size.height * by).rounded()))
    }

    var body: some View {
        let room = ChatType.room(width, measure: measure, inset: inset)
        ChipFlow(spacing: ChatTiles.gap) {
            ForEach(shown.indices, id: \.self) { at in one(shown[at], room: room, said: at == 0 ? said : nil) }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("chat-shown-pictures")
    }

    @ViewBuilder private func one(_ shown: ShownPicture, room: CGFloat, said: String?) -> some View {
        switch shown.is {
        case .there(let n):
            if let own, let picture = own.all.first(where: { $0.n == n }) {
                tile(picture, of: shown, room: room, feed: own.feed, said: said)
            }
        case .plays(let n):
            if let own, let media = own.media.first(where: { $0.n == n }) { ChatPlayRow(media: media, feed: own.feed) }
        case .not(let why):
            ChatNoPicture(shown: shown, why: why, said: said).frame(maxWidth: room, alignment: .leading)
        case .web(let url):
            if let own, let here = WebPictures.shared.here[url] {
                tile(ChatPicture(url, here), of: shown, room: room, feed: own.feed, said: said)
            } else {
                ChatWebPicture(shown: shown, url: url, said: said).frame(maxWidth: room, alignment: .leading)
            }
        }
    }

    private func tile(_ picture: ChatPicture, of shown: ShownPicture, room: CGFloat, feed: ChatFeed, said: String?) -> some View {
        let size = Self.size(picture.size, room: room)
        return VStack(alignment: .leading, spacing: 4) {
            ChatTileView(picture: picture, size: size, feed: feed, words: shown.words, said: said)
            if !shown.words.isEmpty {
                ChatPictureWords(words: shown.words).frame(maxWidth: max(size.width, min(room, Self.words)), alignment: .leading)
                    // The picture is called so already.
                    .accessibilityHidden(true)
            }
        }
        .fixedSize(horizontal: true, vertical: false)
    }
}

/// What a picture is called where an answer shows it.
private struct ChatPictureWords: View {
    let words: String
    @Environment(\.chatLights) private var lights

    var body: some View {
        let words = ChatVisible.text(words)
        Text(AttributedString(words).lit(lights)).chatFont(size: ChatType.small).foregroundStyle(Ink.secondary)
            .multilineTextAlignment(.leading).fixedSize(horizontal: false, vertical: true)
            .background { if words.has(lights) { ChatStepMark(step: ChatStepMark.words) } }
    }
}

extension ShownPicture {
    /// What it is called: by its words, else by its file.
    var name: String {
        let name = words.isEmpty ? target.split(separator: "/").last.map(String.init) ?? target : words
        return ChatVisible.text(name)
    }
}

/// What stands where an answer shows a picture and there is none to see: what it is called and why. A press opens the
/// file, where one is there.
private struct ChatNoPicture: View {
    let shown: ShownPicture
    let why: ShownPicture.Why
    var said: String?
    @Environment(\.openURL) private var openURL

    static func words(_ why: ShownPicture.Why) -> String {
        switch why {
        case .gone: String(localized: "There is no picture at this path.")
        case .large: String(localized: "This picture is too large to show.")
        case .late: String(localized: "This picture could not be read in time.")
        case .kind: String(localized: "This picture cannot be shown here.")
        }
    }

    var body: some View {
        let words = Self.words(why)
        let url = why == .gone ? nil : ChatLink(shown.target)?.url
        Button {
            if let url { openURL(url) }
        } label: {
            ChatPicturePlate(name: shown.name, under: words)
        }
        .buttonStyle(.plain).disabled(url == nil)
        .accessibilityElement(children: .ignore).accessibilityAddTraits(url == nil ? [] : .isButton)
        .accessibilityLabel(Text("Picture, \(shown.name)")).accessibilityValue(Text(verbatim: words))
        .modifier(SaidBy(name: said, words: shown.name + ", " + words))
        .accessibilityIdentifier("chat-no-picture")
    }
}

/// A picture of the web that nobody asked for yet: what it is called, where it is, and Show Picture.
private struct ChatWebPicture: View {
    let shown: ShownPicture
    let url: URL
    var said: String?
    @Environment(\.openURL) private var openURL

    var body: some View {
        let web = WebPictures.shared
        let host = ShownPicture.host(of: url) ?? ""
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 4) {
                plate(host, web.lost[url])
                show(web.loads.contains(url))
            }
            VStack(alignment: .leading, spacing: 0) {
                plate(host, web.lost[url])
                show(web.loads.contains(url))
            }
        }
        .background(Plane.raised, in: .rect(cornerRadius: 12))
        .contentShape(.contextMenuPreview, .rect(cornerRadius: 12))
        .contextMenu {
            Button("Open in Browser", systemImage: "safari") { openURL(url) }
            Button("Copy Link", systemImage: "link") { UIPasteboard.general.string = url.absoluteString }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("chat-web-picture")
    }

    private func plate(_ host: String, _ lost: String?) -> some View {
        ChatPicturePlate(name: shown.name, under: [host, lost].compactMap(\.self).joined(separator: "\n"), filled: false)
            .accessibilityElement(children: .combine)
            .modifier(SaidBy(name: said, words: String(localized: "Picture, \(shown.name)") + ", " + host))
    }

    private func show(_ loads: Bool) -> some View {
        Button {
            WebPictures.shared.load(url)
        } label: {
            Text("Show Picture").chatFont(size: ChatType.line, weight: .medium).opacity(loads ? 0 : 1)
                .overlay { if loads { ProgressView() } }
                .padding(.horizontal, 12).frame(minHeight: Measure.target).contentShape(.rect)
        }
        .buttonStyle(.plain).foregroundStyle(.tint).disabled(loads)
        .accessibilityIdentifier("chat-show-picture")
    }
}

/// The sign of a picture with what it is called and what is to be said of it, where it is not to be seen.
private struct ChatPicturePlate: View {
    let name: String
    let under: String
    var filled = true

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: "photo").chatFont(size: ChatType.small).foregroundStyle(Ink.secondary)
            VStack(alignment: .leading, spacing: 2) {
                Text(verbatim: name).chatFont(size: ChatType.line).lineLimit(3)
                Text(verbatim: under).chatFont(size: ChatType.small).foregroundStyle(Ink.secondary)
            }
            .multilineTextAlignment(.leading).fixedSize(horizontal: false, vertical: true)
        }
        .padding(12)
        .background(filled ? AnyShapeStyle(Plane.raised) : AnyShapeStyle(.clear), in: .rect(cornerRadius: 12))
        .contentShape(.rect)
    }
}

/// The pictures of the web that were asked for: each is there in every chat until the app is closed, and none is
/// fetched by itself, as its server would learn that somebody reads the answer it is in.
@MainActor @Observable final class WebPictures {
    struct Here: Equatable, Sendable {
        let file: URL
        let size: CGSize
        let bytes: Int
    }

    static let shared = WebPictures()
    private(set) var here: [URL: Here] = [:]
    private(set) var loads = Set<URL>()
    /// Why one did not come, in words.
    private(set) var lost: [URL: String] = [:]
    @ObservationIgnored private let fetch: @Sendable (URL) async throws -> Data

    init(fetch: @escaping @Sendable (URL) async throws -> Data = { try await WebPictureLine().data(of: $0) }) { self.fetch = fetch }

    /// A person asks for it.
    func load(_ url: URL) {
        guard here[url] == nil, loads.insert(url).inserted else { return }
        lost[url] = nil
        let fetch = fetch
        Task {
            do {
                here[url] = try await Self.keep(try await fetch(url), from: url)
            } catch WebPictureLine.Failure.large {
                lost[url] = String(localized: "This picture is too large to show.")
            } catch WebPictureLine.Failure.kind {
                lost[url] = String(localized: "This picture cannot be shown here.")
            } catch {
                lost[url] = String(localized: "This picture did not load.")
            }
            loads.remove(url)
        }
    }

    /// Those of the app before this one go first.
    nonisolated private static let folder: URL = {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("web-pictures", isDirectory: true)
        try? FileManager.default.removeItem(at: folder)
        return folder
    }()

    /// What it is, is what its bytes say, and not its name or its server: one of the kinds that a chat shows of files, too.
    @concurrent nonisolated static func keep(_ data: Data, from url: URL) async throws -> Here {
        let kinds: [UTType] = [.png, .jpeg, .gif, .webP]
        guard let source = CGImageSourceCreateWithData(data as CFData, [kCGImageSourceShouldCache: false] as CFDictionary),
            let type = (CGImageSourceGetType(source) as String?).flatMap({ UTType($0) }), kinds.contains(type),
            let told = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
            let wide = told[kCGImagePropertyPixelWidth] as? Double, let high = told[kCGImagePropertyPixelHeight] as? Double, wide >= 1, high >= 1
        else { throw WebPictureLine.Failure.kind }
        guard wide * high <= 50_000_000 else { throw WebPictureLine.Failure.large }
        // One that was taken with the camera on its side is seen upright.
        let turned = (told[kCGImagePropertyOrientation] as? Int).map { $0 > 4 } ?? false
        let place = folder.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try FileManager.default.createDirectory(at: place, withIntermediateDirectories: true)
        let file = place.appendingPathComponent(ChatPicture.file(url.lastPathComponent, type: type.preferredMIMEType ?? ""))
        try data.write(to: file)
        return Here(file: file, size: turned ? CGSize(width: high, height: wide) : CGSize(width: wide, height: high), bytes: data.count)
    }
}

/// One line to a server for one picture: over https alone, wherever it is sent on to, with nothing that says who
/// reads, and no more than a chat shows.
final class WebPictureLine: NSObject, URLSessionDataDelegate {
    enum Failure: Error { case large, kind, refused }
    nonisolated static let most = 20 << 20

    private struct Told {
        var data = Data()
        var why: Failure?
        var done: CheckedContinuation<Data, any Error>?
    }
    private let told = Mutex(Told())

    func data(of url: URL) async throws -> Data {
        let ways = ReleasePreview.configuration()
        ways.timeoutIntervalForResource = 60
        let session = URLSession(configuration: ways, delegate: self, delegateQueue: nil)
        defer { session.finishTasksAndInvalidate() }
        return try await withCheckedThrowingContinuation { done in
            told.withLock { $0.done = done }
            session.dataTask(with: URLRequest(url: url)).resume()
        }
    }

    /// Where it may go on to: another place that is asked the same way.
    static func next(_ url: URL?) -> URLRequest? {
        url.flatMap { ShownPicture.web($0.absoluteString) }.map { URLRequest(url: $0) }
    }

    /// Whether what a server answers is taken.
    static func takes(_ response: URLResponse) -> Failure? {
        guard (response as? HTTPURLResponse)?.statusCode == 200 else { return .refused }
        return response.expectedContentLength > most ? .large : nil
    }

    func urlSession(
        _ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest
    ) async -> URLRequest? { Self.next(request.url) }

    func urlSession(
        _ session: URLSession, dataTask: URLSessionDataTask, didReceive response: URLResponse
    ) async -> URLSession.ResponseDisposition {
        let why = Self.takes(response)
        told.withLock { $0.why = why }
        return why == nil ? .allow : .cancel
    }

    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
        let over = told.withLock { told in
            if told.data.count + data.count > Self.most { told.why = .large } else { told.data.append(data) }
            return told.why != nil
        }
        if over { dataTask.cancel() }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: (any Error)?) {
        let (done, came) = told.withLock { told -> (CheckedContinuation<Data, any Error>?, Result<Data, any Error>) in
            defer { told.done = nil }
            if let why = told.why { return (told.done, .failure(why)) }
            return (told.done, error.map { .failure($0) } ?? .success(told.data))
        }
        done?.resume(with: came)
    }
}
