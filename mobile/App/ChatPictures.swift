import ImageIO
import MoonshipBridge
import SwiftUI
import UniformTypeIdentifiers

/// A picture of a conversation: one its agent looked at or a tool gave it, one
/// sent with a message, or one that an answer names.
struct ChatPicture: Hashable, Identifiable, Sendable {
    let item: String
    /// Its number among the item's.
    let n: Int
    /// Its file's name, else what was done with it.
    let name: String
    let size: CGSize
    let bytes: Int
    /// An answer names it: it may stand in that where it is written, larger than those in a line.
    var isAnswers = false
    /// Where on the web it was fetched from.
    var web: URL?
    var id: String { web?.absoluteString ?? "\(n) \(item)" }

    /// How large it is drawn in the chat at most.
    var drawn: CGSize { isAnswers ? ChatShownPictures.size(size) : ChatTiles.size(size, folded: false) }

    /// The pictures of an item, as far as they say how large they are: the
    /// computer gives only those.
    static func of(_ item: ChatItem) -> [ChatPicture] {
        let all = item[item.kind == "user" ? "files" : "pictures"]?.array ?? []
        return all.enumerated().compactMap { n, one in
            guard let width = one["w"]?.number, let height = one["h"]?.number, width >= 1, height >= 1,
                width.isFinite, height.isFinite
            else { return nil }
            let path =
                one["name"]?.string ?? one["file"]?.string
                ?? item["what"]?.string?.split(whereSeparator: \.isNewline).first.map(String.init)
            let last = path?.split(separator: "/").last.map(String.init) ?? ""
            return ChatPicture(
                item: item.id, n: n, name: last.isEmpty ? ChatWords.local(item["title"]?.string ?? "") : last,
                size: CGSize(width: width, height: height), bytes: one["bytes"]?.int ?? 0, isAnswers: item.kind == "text")
        }
    }

    /// One of the web, once it is here.
    init(_ url: URL, _ here: WebPictures.Here) {
        self.init(
            item: "", n: 0, name: here.file.lastPathComponent, size: here.size, bytes: here.bytes, isAnswers: true, web: url)
    }

    init(item: String, n: Int, name: String, size: CGSize, bytes: Int, isAnswers: Bool = false, web: URL? = nil) {
        (self.item, self.n, self.name, self.size, self.bytes) = (item, n, name, size, bytes)
        (self.isAnswers, self.web) = (isAnswers, web)
    }

    /// What was sent with a message and can't be shown: its name.
    static func others(_ item: ChatItem) -> [String] {
        (item["files"]?.array ?? []).filter { $0["w"] == nil || $0["h"] == nil }.compactMap { $0["name"]?.string }
    }
}

/// Pictures side by side in one line, as many as have room, as in the
/// computer's window: the first ones and how many more there are, or of what
/// is folded away the last ones, small, after how many came before.
struct ChatTiles: Equatable {
    struct Tile: Equatable, Identifiable {
        let picture: ChatPicture
        let size: CGSize
        var id: String { picture.id }
    }
    private(set) var shown: [Tile] = []
    private(set) var more = 0
    /// The first that has no room.
    private(set) var next: ChatPicture?

    static let gap: CGFloat = 8
    private static let most = CGSize(width: 240, height: 120)
    private static let least = CGSize(width: 48, height: 28)
    /// Of what is folded away: so high, and so wide.
    private static let small: CGFloat = 56
    private static let smallWide: ClosedRange<CGFloat> = 40...112

    /// What is read aloud of those that have no room.
    static func said(_ more: Int) -> LocalizedStringResource {
        more == 1 ? "1 more picture" : "\(more) more pictures"
    }

    /// How high the line is.
    var height: CGFloat { shown.map(\.size.height).max() ?? 0 }
    /// How wide "+3" is.
    static func rest(folded: Bool) -> CGFloat { folded ? 44 : 64 }

    init(_ pictures: [ChatPicture], room: CGFloat, folded: Bool) {
        let rest = Self.rest(folded: folded)
        // On a narrow screen the first leaves room for how many more there are.
        let widest = max(Self.least.width, pictures.count > 1 ? room - rest - Self.gap : room)
        let order = folded ? pictures.reversed() : pictures
        var wide: CGFloat = 0
        for (k, picture) in order.enumerated() {
            let size = Self.size(picture.size, widest: widest, folded: folded)
            let after = k + 1 < order.count ? rest + Self.gap : 0
            if k > 0, wide + size.width + after > room { break }
            wide += size.width + Self.gap
            shown.append(Tile(picture: picture, size: size))
        }
        more = order.count - shown.count
        next = more > 0 ? order[shown.count] : nil
        if folded { shown.reverse() }
    }

    static func size(_ size: CGSize, widest: CGFloat = most.width, folded: Bool) -> CGSize {
        if folded {
            let wide = min((size.width * small / size.height).rounded(), smallWide.upperBound, widest)
            return CGSize(width: max(wide, smallWide.lowerBound), height: small)
        }
        let by = min(min(most.width, widest) / size.width, most.height / size.height, 1)
        return CGSize(
            width: max((size.width * by).rounded(), least.width), height: max((size.height * by).rounded(), least.height))
    }
}

/// A chat's pictures on this phone. Each comes whole from its computer, part
/// after part, a few at once and only while it is in sight; it is kept as a
/// file until the chat goes, and read small for its tile.
@MainActor @Observable
final class ChatShelf {
    /// One over this comes only once it is pressed.
    static let heavy = 8 << 20
    private static let atOnce = 3
    /// What is held of the tiles in memory, but for the last of them, and of what came in files.
    private static let kept = (tiles: 96 << 20, least: 8, bytes: 256 << 20)

    /// The tiles that were read, by picture.
    private(set) var tiles: [String: UIImage] = [:]
    /// Why one can't be shown, in words.
    private(set) var lost: [String: String] = [:]
    /// Another conversation is shown: what was held went, and what is in
    /// sight asks anew.
    private(set) var age = 0
    /// Those that are here, whole.
    private(set) var files: [String: URL] = [:]

    typealias Part = (data: Data, bytes: Int, type: String)
    @ObservationIgnored private let ask: (ChatPicture, Int) async throws -> Part
    /// Those in sight or looked at, the last one asked for first.
    @ObservationIgnored private var wanted: [ChatPicture] = []
    @ObservationIgnored private var large: String?
    @ObservationIgnored private var under = Set<String>()
    /// What came of one that went out of sight.
    @ObservationIgnored private var parts: [String: Data] = [:]
    @ObservationIgnored private var tileOrder: [String] = []
    @ObservationIgnored private var fileOrder: [(id: String, bytes: Int)] = []
    @ObservationIgnored private let folder: URL
    /// The conversation they are of, with whose words they are kept on this device.
    @ObservationIgnored var kept: (chat: String, home: UUID)?

    init(ask: @escaping (ChatPicture, Int) async throws -> Part) {
        self.ask = ask
        folder = Self.root.appendingPathComponent(UUID().uuidString, isDirectory: true)
    }

    deinit { try? FileManager.default.removeItem(at: folder) }

    /// What the app before this one left goes first.
    private static let root: URL = {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("chat-pictures", isDirectory: true)
        try? FileManager.default.removeItem(at: root)
        return root
    }()

    func waitsForPress(_ picture: ChatPicture) -> Bool {
        picture.bytes > Self.heavy && tiles[picture.id] == nil && large != picture.id
    }

    /// A picture came in sight, or is looked at `large`.
    func want(_ picture: ChatPicture, large looked: Bool = false) {
        let id = picture.id
        if looked { large = id }
        // One that is seen again goes after those that are not.
        if tiles[id] != nil, tileOrder.last != id {
            tileOrder.removeAll { $0 == id }
            tileOrder.append(id)
        }
        guard lost[id] == nil, tiles[id] == nil || looked && files[id] == nil else { return }
        guard looked || !waitsForPress(picture) else { return }
        wanted.removeAll { $0.id == id }
        wanted.append(picture)
        go()
    }

    /// It went out of sight: what is under way stops at its next part.
    func leave(_ picture: ChatPicture) {
        if large != picture.id { wanted.removeAll { $0.id == picture.id } }
    }

    /// None is looked at large any more.
    func done() {
        if let id = large { wanted.removeAll { $0.id == id } }
        large = nil
    }

    /// Another conversation.
    func clear() {
        let old = place
        age += 1
        (tiles, lost, files, wanted, parts) = ([:], [:], [:], [], [:])
        (tileOrder, fileOrder, under, large) = ([], [], [], nil)
        Task.detached { try? FileManager.default.removeItem(at: old) }
    }

    /// Where those of the conversation shown now are kept.
    private var place: URL { folder.appendingPathComponent(String(age), isDirectory: true) }

    private func go() {
        while under.count < Self.atOnce, let next = wanted.last(where: { !under.contains($0.id) }) {
            under.insert(next.id)
            let age = age
            Task { [weak self] in await self?.load(next, age: age) }
        }
    }

    private func load(_ picture: ChatPicture, age: Int) async {
        let id = picture.id
        var found: (url: URL, bytes: Int, tile: UIImage?)?
        var words: String?
        let kept = kept
        var isKept = false
        do {
            if let url = files[id] {
                found = (url, 0, await Darkroom.shared.tile(url, of: picture))
            } else if let web = picture.web {
                guard let file = WebPictures.shared.here[web]?.file else { throw ChatFailure.refused("The picture is no longer there.") }
                (found, isKept) = ((file, 0, await Darkroom.shared.tile(file, of: picture)), true)
            } else if let own = await keeps(picture) {
                (found, isKept) = ((own.url, 0, own.tile), true)
            } else {
                var data = parts.removeValue(forKey: id) ?? Data()
                var type = ""
                while true {
                    let part = try await ask(picture, data.count)
                    guard age == self.age else { return }
                    data.append(part.data)
                    type = part.type
                    if part.data.isEmpty || data.count >= part.bytes { break }
                    guard wanted.contains(where: { $0.id == id }) else {
                        parts[id] = data
                        under.remove(id)
                        return go()
                    }
                }
                let own = place.appendingPathComponent(UUID().uuidString, isDirectory: true)
                found = try await Darkroom.shared.keep(data, as: picture, type: type, in: own)
                if let kept, let file = found?.url, found?.tile != nil, data.count <= Self.heavy {
                    await KeptChats.shared.keep(file, of: id, in: kept.chat, on: kept.home)
                }
            }
        } catch ChatFailure.refused(let why) {
            words = why
        } catch {
            words = "The picture is no longer there."
        }
        guard age == self.age else { return }
        under.remove(id)
        wanted.removeAll { $0.id == id }
        if let found {
            // What is kept goes by the rules of that, and not with these.
            if files.updateValue(found.url, forKey: id) == nil, !isKept { fileOrder.append((id, found.bytes)) }
            if let tile = found.tile {
                tiles[id] = tile
                tileOrder.removeAll { $0 == id }
                tileOrder.append(id)
            }
            letGo()
        } else {
            lost[id] = words
        }
        go()
    }

    /// One that this device keeps with the conversation, where it can still be read.
    private func keeps(_ picture: ChatPicture) async -> (url: URL, tile: UIImage)? {
        guard let kept, let url = KeptChats.shared.file(of: picture.id, in: kept.chat, on: kept.home),
            let tile = await Darkroom.shared.tile(url, of: picture)
        else { return nil }
        return (url, tile)
    }

    /// What a tile takes of memory.
    private func weight(_ id: String) -> Int { tiles[id]?.cgImage.map { $0.bytesPerRow * $0.height } ?? 0 }

    /// The oldest go once there are too many: they come again when seen.
    private func letGo() {
        var held = tileOrder.reduce(0) { $0 + weight($1) }
        while held > Self.kept.tiles, tileOrder.count > Self.kept.least {
            let old = tileOrder.removeFirst()
            held -= weight(old)
            tiles[old] = nil
        }
        var bytes = fileOrder.reduce(0) { $0 + $1.bytes }
        while bytes > Self.kept.bytes, fileOrder.count > 1, fileOrder[0].id != large {
            let old = fileOrder.removeFirst()
            bytes -= old.bytes
            if let url = files.removeValue(forKey: old.id) { try? FileManager.default.removeItem(at: url) }
        }
    }
}

/// Writes pictures down and reads them small, one at a time and off the main
/// thread.
private actor Darkroom {
    static let shared = Darkroom()
    /// Larger ones have no tile: they are read only to be looked at.
    private static let pixels: CGFloat = 50_000_000

    func keep(_ data: Data, as picture: ChatPicture, type: String, in folder: URL) throws -> (url: URL, bytes: Int, tile: UIImage?) {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let url = folder.appendingPathComponent(ChatPicture.file(picture.name, type: type))
        try data.write(to: url)
        return (url, data.count, tile(url, of: picture))
    }

    func tile(_ url: URL, of picture: ChatPicture) -> UIImage? {
        let (size, tile) = (picture.size, picture.drawn)
        guard size.width * size.height <= Self.pixels else { return nil }
        // As many pixels as its tile has on the sharpest screen.
        let by = min(1, max(tile.width * 3 / size.width, tile.height * 3 / size.height))
        return read(url, longest: max(1, Int(max(size.width, size.height) * by)))
    }

    /// To be looked at: whole, but no larger than memory bears.
    func large(_ url: URL) -> UIImage? { read(url, longest: 4096) }

    private func read(_ url: URL, longest: Int) -> UIImage? {
        guard let source = CGImageSourceCreateWithURL(url as CFURL, [kCGImageSourceShouldCache: false] as CFDictionary)
        else { return nil }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceShouldCacheImmediately: true,
            kCGImageSourceThumbnailMaxPixelSize: longest,
        ]
        return CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary).map { UIImage(cgImage: $0) }
    }
}

extension ChatPicture {
    /// A file's name whose ending says what it is, as the system looks for it.
    static func file(_ name: String, type: String) -> String {
        let endings =
            switch type {
            case "image/jpeg": ["jpg", "jpeg"]
            case "image/gif": ["gif"]
            case "image/webp": ["webp"]
            default: ["png"]
            }
        let name = String(name.replacing("/", with: "-").replacing(":", with: "-").drop { $0 == "." }.suffix(100))
        guard !name.isEmpty else { return "picture." + endings[0] }
        return endings.contains((name as NSString).pathExtension.lowercased()) ? name : name + "." + endings[0]
    }
}

/// The line of an item's pictures, or of what is folded away.
struct ChatStrip: View {
    let pictures: [ChatPicture]
    let feed: ChatFeed
    /// How much of the column stands before it.
    var inset: CGFloat = 0
    /// How much of the column it may take.
    var share: CGFloat = 1
    /// Opens what they are folded away in.
    var unfold: (() -> Void)?
    @Environment(\.chatWidth) private var width
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure

    var body: some View {
        let room = (min(measure, width > 0 ? width : 375) - 2 * Measure.edge) * share - inset
        let tiles = ChatTiles(pictures, room: room, folded: unfold != nil)
        HStack(alignment: .top, spacing: ChatTiles.gap) {
            if tiles.more > 0, let unfold { more(tiles, action: unfold) }
            ForEach(tiles.shown) { ChatTileView(picture: $0.picture, size: $0.size, feed: feed) }
            if unfold == nil, let next = tiles.next { more(tiles) { feed.look(at: next) } }
        }
    }

    private func more(_ tiles: ChatTiles, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(verbatim: "+\(tiles.more)").chatFont(size: ChatType.line, weight: .medium, digits: true)
                .foregroundStyle(Ink.secondary).minimumScaleFactor(0.6).lineLimit(1).padding(.horizontal, 4)
                .frame(width: ChatTiles.rest(folded: unfold != nil), height: tiles.height)
                .background(Plane.raised, in: .rect(cornerRadius: 8))
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(ChatTiles.said(tiles.more)))
        .accessibilityIdentifier(unfold == nil ? "chat-pictures-more" : "chat-pictures-fold")
    }
}

struct ChatTileView: View {
    let picture: ChatPicture
    let size: CGSize
    let feed: ChatFeed
    /// What it is called where an answer shows it, in place of its file's name.
    var words = ""
    /// Who said it, for VoiceOver at the first of what was said.
    var said: String?
    @Environment(\.theme) private var theme

    var body: some View {
        let shelf = feed.shelf
        let name = words.isEmpty ? picture.name : ChatVisible.text(words)
        let lost = shelf.lost[picture.id].map(ChatWords.local)
        Button {
            feed.look(at: picture)
        } label: {
            ZStack {
                Color(rgb: theme.foreground).opacity(0.06)
                if let tile = shelf.tiles[picture.id] {
                    Image(uiImage: tile).resizable().interpolation(.high).scaledToFill()
                } else {
                    VStack(spacing: 4) {
                        Image(systemName: "photo").chatFont(size: 17)
                        if let lost, size.height > 60, size.width > 140 {
                            Text(verbatim: lost).chatFont(size: ChatType.small).multilineTextAlignment(.center)
                                .padding(.horizontal, 8)
                        } else if lost == nil, shelf.waitsForPress(picture), size.height > 60 {
                            Text(verbatim: Int64(picture.bytes).formatted(.byteCount(style: .file))).font(.caption2)
                        }
                    }
                    .foregroundStyle(lost == nil ? Ink.tertiary : Ink.secondary)
                    // Its place is as large at every size of the text.
                    .dynamicTypeSize(...DynamicTypeSize.xLarge)
                }
            }
            .frame(width: size.width, height: size.height)
            .clipShape(.rect(cornerRadius: 8))
            .overlay { RoundedRectangle(cornerRadius: 8).strokeBorder(Color(rgb: theme.foreground).opacity(0.14)) }
            .contentShape(.rect(cornerRadius: 8))
        }
        .buttonStyle(.plain)
        .contentShape(.contextMenuPreview, .rect(cornerRadius: 8))
        .contextMenu {
            if let file = shelf.files[picture.id] {
                Button("Copy", systemImage: "doc.on.doc") { PictureCopy.copy(file) }
                ShareLink(item: file) { Label("Share…", systemImage: "square.and.arrow.up") }
            }
        }
        .accessibilityLabel(Text("Picture, \(name)"))
        .modifier(SaidBy(name: said, words: String(localized: "Picture, \(name)")))
        .accessibilityValue(lost.map { Text(verbatim: $0) } ?? (shelf.tiles[picture.id] == nil ? Text("") : Text("Loaded")))
        .accessibilityIdentifier("chat-picture")
        .onAppear { shelf.want(picture) }
        .onDisappear { shelf.leave(picture) }
        .onChange(of: shelf.age) { shelf.want(picture) }
    }
}

/// A file sent with a message that is no picture: its name.
struct ChatFileChip: View {
    let name: String

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: "doc").chatFont(size: 13).foregroundStyle(Ink.secondary)
            Text(verbatim: name).chatFont(size: ChatType.line).lineLimit(1).truncationMode(.middle)
        }
        .padding(.horizontal, 12).frame(minHeight: 36)
        .background(Plane.field, in: .rect(cornerRadius: 10))
        .accessibilityElement(children: .combine)
    }
}

/// Puts a picture on the pasteboard as the file it is, so that it is pasted as
/// sharp as it came. One of a kind that other apps may not read goes as a PNG.
enum PictureCopy {
    @MainActor static func copy(_ file: URL) {
        Task {
            guard let kinds = await kinds(of: file) else { return }
            UIPasteboard.general.setItems([kinds])
        }
    }

    /// What is put there, by its type.
    @concurrent static func kinds(of file: URL) async -> [String: Data]? {
        guard let data = try? Data(contentsOf: file), let source = CGImageSourceCreateWithData(data as CFData, nil),
            let type = CGImageSourceGetType(source) as String?
        else { return nil }
        if type == UTType.png.identifier || type == UTType.jpeg.identifier { return [type: data] }
        guard let image = CGImageSourceCreateImageAtIndex(source, 0, nil), let png = UIImage(cgImage: image).pngData()
        else { return nil }
        // Where what moves can be pasted, it goes on moving.
        return type == UTType.gif.identifier ? [type: data, UTType.png.identifier: png] : [UTType.png.identifier: png]
    }
}

/// What is looked at large, over the app: two fingers or two taps to come
/// closer, down to close, and over it a bar with its name, Copy and Share. It
/// is dark in every theme: a picture is seen best so, and its bar stays
/// readable whatever lies under it.
struct LookFrame<Pages: View>: View {
    let name: String
    /// Which of how many it is.
    var place: Text?
    /// Its file, once it is there to be copied and shared.
    let file: URL?
    /// It is seen closer than whole.
    let close: Bool
    let bars: Bool
    /// What is looked at, and whether it is held still.
    @ViewBuilder let pages: (_ still: Bool) -> Pages
    /// How far it was drawn down.
    @State private var pull: CGFloat = 0
    /// How often one was copied, which its button says for a moment.
    @State private var copies = 0
    @State private var copied = false
    @Environment(\.dismiss) private var dismiss

    // Reckoned each time: a generic type keeps no static of its own.
    private var glass: Glass { Glass.regular.tint(.black.opacity(0.45)).interactive() }

    var body: some View {
        pages(close || pull > 0)
            .offset(y: pull)
            .ignoresSafeArea()
            .simultaneousGesture(drawnDown)
            .background { Color.black.opacity(1 - min(0.7, pull / 500)).ignoresSafeArea() }
            .overlay(alignment: .top) { if bars && pull == 0 { bar } }
            .background {
                // A keyboard copies it, with the bar out of sight too.
                Button("Copy", action: copy).keyboardShortcut("c").disabled(file == nil).hidden()
            }
            .sensoryFeedback(.success, trigger: copies)
            .onChange(of: file) { copied = false }
            .task(id: copies) {
                guard copied else { return }
                try? await Task.sleep(for: .seconds(1.6))
                if !Task.isCancelled { copied = false }
            }
            .presentationBackground(.clear)
            .preferredColorScheme(.dark)
            .statusBarHidden(!bars)
    }

    private func copy() {
        guard let file else { return }
        PictureCopy.copy(file)
        copied = true
        copies += 1
    }

    private var bar: some View {
        HStack(spacing: 12) {
            Button {
                dismiss()
            } label: {
                Image(systemName: "xmark").chatFont(size: 16, weight: .semibold)
                    .dynamicTypeSize(...DynamicTypeSize.xxxLarge).frame(width: 44, height: 44)
            }
            .buttonStyle(.plain).glassEffect(glass, in: .circle)
            .keyboardShortcut(.cancelAction)
            .accessibilityLabel("Close").accessibilityIdentifier("look-close")
            VStack(spacing: 1) {
                Text(verbatim: name).chatFont(size: 15, weight: .semibold).lineLimit(1).truncationMode(.middle)
                    .accessibilityIdentifier("look-name")
                if let place {
                    place.chatFont(size: 12.5, digits: true).foregroundStyle(.white.opacity(0.75))
                        .accessibilityIdentifier("look-place")
                }
            }
            // Readable over whatever the picture has there.
            .padding(.horizontal, 18).frame(minHeight: 44).glassEffect(glass, in: .capsule)
            .frame(maxWidth: .infinity)
            if let file {
                Button(action: copy) {
                    Image(systemName: copied ? "checkmark" : "doc.on.doc").contentTransition(.symbolEffect(.replace))
                        .chatFont(size: 16, weight: .medium)
                        .dynamicTypeSize(...DynamicTypeSize.xxxLarge).frame(width: 44, height: 44)
                }
                .buttonStyle(.plain).glassEffect(glass, in: .circle)
                .accessibilityLabel(copied ? Text("Copied") : Text("Copy")).accessibilityIdentifier("look-copy")
                ShareLink(item: file) {
                    Image(systemName: "square.and.arrow.up").chatFont(size: 16, weight: .medium)
                        .dynamicTypeSize(...DynamicTypeSize.xxxLarge).frame(width: 44, height: 44)
                }
                .buttonStyle(.plain).glassEffect(glass, in: .circle)
                .accessibilityLabel("Share").accessibilityIdentifier("look-share")
            } else {
                // The room of both, so that the name stays where it is.
                Color.clear.frame(width: 100, height: 44)
            }
        }
        .foregroundStyle(.white)
        .padding(.horizontal, 14).padding(.vertical, 6)
    }

    /// Down, while none is seen closer.
    private var drawnDown: some Gesture {
        DragGesture(minimumDistance: 14)
            .onChanged { drag in
                guard !close, pull > 0 || drag.translation.height > 2 * abs(drag.translation.width) else { return }
                pull = max(0, drag.translation.height)
            }
            .onEnded { drag in
                guard pull > 0 else { return }
                if pull > 120 || drag.predictedEndTranslation.height > 420 {
                    dismiss()
                } else {
                    withAnimation(.spring(duration: 0.25)) { pull = 0 }
                }
            }
    }
}

/// A picture large, and from there every other of the conversation: a swipe
/// leads to the next one.
struct ChatLook: View {
    let feed: ChatFeed
    /// Those there were when it was pressed: none comes in between.
    @State private var pictures: [ChatPicture]
    @State private var at: String?
    @State private var bars = true
    @State private var close = false

    init(feed: ChatFeed, picture: ChatPicture) {
        self.feed = feed
        // One of the web is seen by itself.
        _pictures = State(initialValue: picture.web == nil ? feed.items.flatMap(ChatPicture.of) : [picture])
        _at = State(initialValue: picture.id)
    }

    private var index: Int { pictures.firstIndex { $0.id == at } ?? 0 }

    var body: some View {
        let picture = pictures.indices.contains(index) ? pictures[index] : nil
        LookFrame(
            name: picture?.name ?? "", place: Text("\(index + 1) of \(pictures.count)"),
            file: picture.flatMap { feed.shelf.files[$0.id] }, close: close, bars: bars
        ) { still in
            ScrollView(.horizontal) {
                LazyHStack(spacing: 0) {
                    ForEach(pictures) { picture in
                        ChatLookPage(picture: picture, shelf: feed.shelf, close: $close) {
                            withAnimation(.easeOut(duration: 0.15)) { bars.toggle() }
                        }
                        .containerRelativeFrame([.horizontal, .vertical])
                    }
                }
                .scrollTargetLayout()
            }
            .scrollTargetBehavior(.paging).scrollPosition(id: $at).scrollIndicators(.hidden)
            .scrollDisabled(still)
        }
        .background {
            // A keyboard turns the pages, too.
            Button("Previous") { turn(-1) }.keyboardShortcut(.leftArrow, modifiers: []).hidden()
            Button("Next") { turn(1) }.keyboardShortcut(.rightArrow, modifiers: []).hidden()
        }
        .onChange(of: at, initial: true) {
            close = false
            guard pictures.indices.contains(index) else { return }
            feed.shelf.want(pictures[index], large: true)
            for beside in [index + 1, index - 1] where pictures.indices.contains(beside) { feed.shelf.want(pictures[beside]) }
        }
        .onDisappear { feed.shelf.done() }
    }

    private func turn(_ by: Int) {
        guard pictures.indices.contains(index + by) else { return }
        withAnimation { at = pictures[index + by].id }
    }
}

private struct ChatLookPage: View {
    let picture: ChatPicture
    let shelf: ChatShelf
    /// It is seen closer than whole.
    @Binding var close: Bool
    let tapped: () -> Void
    @State private var image: UIImage?
    /// It is here, but it is nothing this phone can draw.
    @State private var broken = false

    var body: some View {
        ZStack {
            Color.clear.contentShape(.rect).onTapGesture(perform: tapped)
            if let image {
                ChatZoom(image: image, file: shelf.files[picture.id], close: $close, tapped: tapped)
                    .accessibilityElement().accessibilityLabel(Text("Picture, \(picture.name)"))
                    .accessibilityAddTraits(.isImage).accessibilityIdentifier("look-picture")
            } else if let why = shelf.lost[picture.id].map(ChatWords.local)
                ?? (broken ? String(localized: "This picture can’t be shown.") : nil)
            {
                Text(verbatim: why).foregroundStyle(.white.opacity(0.75)).padding(24)
            } else {
                ProgressView().tint(.white)
            }
        }
        .task(id: shelf.files[picture.id]) {
            guard let url = shelf.files[picture.id] else { return }
            let read = await Darkroom.shared.large(url)
            guard !Task.isCancelled else { return }
            image = read
            broken = read == nil
        }
        // Whole ones are large: only those beside the one that is seen stay.
        .onDisappear { image = nil }
    }
}

/// A picture as large as its place, and closer. A finger held on it copies it.
struct ChatZoom: UIViewRepresentable {
    let image: UIImage
    /// Its file, once it is there to be copied.
    let file: URL?
    @Binding var close: Bool
    let tapped: () -> Void

    func makeUIView(context: Context) -> Lens {
        let lens = Lens(image: image)
        lens.tapped = tapped
        lens.file = file
        lens.seen = { [$close] closer in if $close.wrappedValue != closer { $close.wrappedValue = closer } }
        return lens
    }
    func updateUIView(_ lens: Lens, context: Context) {
        lens.tapped = tapped
        lens.file = file
    }

    final class Lens: UIScrollView, UIScrollViewDelegate, @MainActor UIEditMenuInteractionDelegate {
        var tapped: () -> Void = {}
        var seen: (Bool) -> Void = { _ in }
        var file: URL?
        private lazy var held = UIEditMenuInteraction(delegate: self)
        private let picture: UIImageView
        private var room = CGSize.zero

        init(image: UIImage) {
            picture = UIImageView(image: image)
            super.init(frame: .zero)
            picture.isUserInteractionEnabled = true
            addSubview(picture)
            delegate = self
            contentInsetAdjustmentBehavior = .never
            showsHorizontalScrollIndicator = false
            showsVerticalScrollIndicator = false
            decelerationRate = .fast
            let twice = UITapGestureRecognizer(target: self, action: #selector(closer))
            twice.numberOfTapsRequired = 2
            let once = UITapGestureRecognizer(target: self, action: #selector(tap))
            once.require(toFail: twice)
            addGestureRecognizer(twice)
            addGestureRecognizer(once)
            addGestureRecognizer(UILongPressGestureRecognizer(target: self, action: #selector(hold)))
            addInteraction(held)
        }

        @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

        override func layoutSubviews() {
            super.layoutSubviews()
            if bounds.size != room, bounds.width > 0, let size = picture.image?.size, size.width > 0, size.height > 0 {
                room = bounds.size
                zoomScale = 1
                let by = min(room.width / size.width, room.height / size.height)
                picture.frame = CGRect(x: 0, y: 0, width: size.width * by, height: size.height * by)
                contentSize = picture.frame.size
                // As close as twice its own pixels, or three times as large as whole.
                maximumZoomScale = max(3, 2 / (by * max(1, traitCollection.displayScale)))
                bounces = false
                bouncesZoom = true
            }
            middle()
        }

        /// What is smaller than its place stands in its middle.
        private func middle() {
            let size = contentSize
            contentInset = UIEdgeInsets(
                top: max(0, (bounds.height - size.height) / 2), left: max(0, (bounds.width - size.width) / 2), bottom: 0, right: 0)
        }

        func viewForZooming(in scrollView: UIScrollView) -> UIView? { picture }
        func scrollViewDidZoom(_ scrollView: UIScrollView) {
            middle()
            seen(zoomScale > 1.01)
        }

        @objc private func hold(_ press: UILongPressGestureRecognizer) {
            guard press.state == .began, file != nil else { return }
            held.presentEditMenu(with: UIEditMenuConfiguration(identifier: nil, sourcePoint: press.location(in: self)))
        }
        func editMenuInteraction(
            _ interaction: UIEditMenuInteraction, menuFor configuration: UIEditMenuConfiguration, suggestedActions: [UIMenuElement]
        ) -> UIMenu? {
            guard let file else { return nil }
            return UIMenu(children: [
                UIAction(title: String(localized: "Copy"), image: UIImage(systemName: "doc.on.doc")) { _ in PictureCopy.copy(file) }
            ])
        }

        @objc private func tap() { tapped() }
        @objc private func closer(_ tap: UITapGestureRecognizer) {
            if zoomScale > 1.01 { return setZoomScale(1, animated: true) }
            let to = min(maximumZoomScale, 3)
            let spot = tap.location(in: picture)
            let size = CGSize(width: bounds.width / to, height: bounds.height / to)
            zoom(to: CGRect(x: spot.x - size.width / 2, y: spot.y - size.height / 2, width: size.width, height: size.height), animated: true)
        }
    }
}
