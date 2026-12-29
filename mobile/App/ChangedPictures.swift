import ImageIO
import MoonshipBridge
import SwiftUI

/// A picture among a file's changes, and how each of its sides is read from the computer.
struct ChangedPicture: Sendable {
    let path: String
    /// Nothing was there before, or nothing is there any more.
    let isNew, isGone: Bool
    /// Its bytes as it is after the change, or was before it; nil where that side has none.
    let read: @MainActor @Sendable (_ after: Bool) async throws -> Data?

    /// Which sides it has: before, after.
    var sides: [Bool] { [false, true].filter { $0 ? !isGone : !isNew } }
}

/// As it was and as it is: beside each other where there is room, else under one another, each with its
/// size in pixels and in bytes. A press looks at one large.
struct ChangedPictures: View {
    let picture: ChangedPicture
    @State private var sides = [Bool: Side]()
    @State private var tries = 0
    @State private var width: CGFloat = 0
    @State private var large: Side.Shown?

    /// What came of one of them.
    enum Side {
        case shown(Shown)
        /// Why there is none to see.
        case unseen(String)

        struct Shown: Identifiable {
            let id = UUID()
            let image: UIImage
            /// The file's own.
            let size: CGSize
            let bytes: Data
            let name: String
        }
    }

    var body: some View {
        let beside = picture.sides.count > 1 && width >= 560
        let layout =
            beside
            ? AnyLayout(HStackLayout(alignment: .top, spacing: 16)) : AnyLayout(VStackLayout(alignment: .leading, spacing: 20))
        layout {
            ForEach(picture.sides, id: \.self) { after in
                VStack(alignment: .leading, spacing: 8) {
                    title(after)
                    side(after)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .padding(.horizontal, Measure.margin).padding(.vertical, 10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
        .task(id: tries) {
            for after in picture.sides where sides[after]?.isShown != true {
                do {
                    let bytes = try await picture.read(after)
                    let side = await Side.of(bytes, name: (picture.path as NSString).lastPathComponent)
                    guard !Task.isCancelled else { return }
                    sides[after] = side
                } catch {
                    guard !Task.isCancelled else { return }
                    sides[after] = .unseen(ChatWords.sentences(error.localizedDescription))
                }
            }
        }
        .fullScreenCover(item: $large) { ChangedPictureLarge(shown: $0) }
    }

    private func title(_ after: Bool) -> some View {
        let words: LocalizedStringKey = picture.isNew ? "Added" : picture.isGone ? "Deleted" : after ? "After" : "Before"
        return HStack(alignment: .firstTextBaseline, spacing: 8) {
            HeadingWords(words)
            if case .shown(let shown) = sides[after] {
                Text(verbatim: shown.measures).font(.footnote).foregroundStyle(Ink.secondary).monospacedDigit()
            }
        }
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder private func side(_ after: Bool) -> some View {
        switch sides[after] {
        case .shown(let shown):
            Button {
                large = shown
            } label: {
                Image(uiImage: shown.image).resizable().scaledToFit()
                    // One of a few points is not blown up.
                    .frame(maxWidth: max(48, shown.size.width), maxHeight: min(420, max(48, shown.size.height)), alignment: .leading)
                    .background { PictureGround() }
                    .clipShape(.rect(cornerRadius: 8))
                    .overlay { RoundedRectangle(cornerRadius: 8).strokeBorder(.primary.opacity(0.14)) }
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text("Picture, \(shown.name)"))
            .accessibilityIdentifier(after ? "changed-picture-after" : "changed-picture-before")
        case .unseen(let why):
            VStack(alignment: .leading, spacing: 4) {
                Text(verbatim: why).font(.subheadline).foregroundStyle(Ink.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                Button("Try Again") {
                    sides[after] = nil
                    tries += 1
                }
                .buttonStyle(.plain).font(.subheadline.weight(.semibold)).foregroundStyle(Brand.blue)
                .frame(minHeight: Measure.target)
            }
        case nil:
            ProgressView().frame(maxWidth: .infinity, minHeight: 120)
        }
    }
}

extension ChangedPictures.Side {
    var isShown: Bool { if case .shown = self { true } else { false } }

    /// Read and made small enough for a phone, off the main thread.
    @concurrent static func of(_ bytes: Data?, name: String) async -> Self {
        guard let bytes else { return .unseen(String(localized: "There is no picture on this side.")) }
        guard let source = CGImageSourceCreateWithData(bytes as CFData, [kCGImageSourceShouldCache: false] as CFDictionary),
            let facts = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
            let wide = facts[kCGImagePropertyPixelWidth] as? CGFloat, let high = facts[kCGImagePropertyPixelHeight] as? CGFloat,
            wide > 0, high > 0, wide * high <= 200_000_000,
            let image = CGImageSourceCreateThumbnailAtIndex(
                source, 0,
                [
                    kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
                    kCGImageSourceShouldCacheImmediately: true, kCGImageSourceThumbnailMaxPixelSize: 3072,
                ] as CFDictionary)
        else { return .unseen(String(localized: "This picture can’t be shown.")) }
        // One that was taken with the phone on its side is turned.
        let turned = ((facts[kCGImagePropertyOrientation] as? Int) ?? 1) > 4
        return .shown(
            Shown(
                image: UIImage(cgImage: image), size: turned ? CGSize(width: high, height: wide) : CGSize(width: wide, height: high),
                bytes: bytes, name: name))
    }
}

extension ChangedPictures.Side.Shown {
    /// 1024 × 768 · 212 KB
    var measures: String {
        "\(Int(size.width)) × \(Int(size.height)) · " + Int64(bytes.count).formatted(.byteCount(style: .file))
    }
}

/// What one sees through a picture that is clear in places: a grey between that of a light and of a dark
/// page, so that neither black nor white lines are lost on it.
private struct PictureGround: View {
    var body: some View {
        Canvas { context, size in
            context.fill(Path(CGRect(origin: .zero, size: size)), with: .color(Color(white: 0.62)))
            var light = Path()
            for row in 0...Int(size.height / 8) {
                for column in stride(from: row % 2, through: Int(size.width / 8), by: 2) {
                    light.addRect(CGRect(x: CGFloat(column) * 8, y: CGFloat(row) * 8, width: 8, height: 8))
                }
            }
            context.fill(light, with: .color(Color(white: 0.7)))
        }
        .accessibilityHidden(true)
    }
}

/// One of them large, over the app.
private struct ChangedPictureLarge: View {
    let shown: ChangedPictures.Side.Shown
    @State private var file: URL?
    @State private var bars = true
    @State private var close = false

    var body: some View {
        LookFrame(name: shown.name, file: file, close: close, bars: bars) { _ in
            ZStack {
                Color.clear.contentShape(.rect).onTapGesture(perform: tapped)
                ChatZoom(image: shown.image, file: file, close: $close, tapped: tapped)
                    .accessibilityElement().accessibilityLabel(Text("Picture, \(shown.name)"))
                    .accessibilityAddTraits(.isImage).accessibilityIdentifier("look-picture")
            }
        }
        .task { file = await Self.file(shown.bytes, name: shown.name) }
        .onDisappear { if let file { try? FileManager.default.removeItem(at: file.deletingLastPathComponent()) } }
    }

    private func tapped() { withAnimation(.easeOut(duration: 0.15)) { bars.toggle() } }

    /// The file as it is there, to be copied and shared.
    @concurrent private static func file(_ bytes: Data, name: String) async -> URL? {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("changed-pictures", isDirectory: true)
            .appendingPathComponent(UUID().uuidString, isDirectory: true)
        let url = folder.appendingPathComponent(name.replacing("/", with: "-"))
        do {
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try bytes.write(to: url)
            return url
        } catch { return nil }
    }
}
