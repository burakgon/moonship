import ImageIO
import SwiftUI
import UniformTypeIdentifiers

// A picture that goes with words is seen for what it is: large enough to be told from another one, and whole at a
// press, before it is sent.

extension Attachment {
    /// How large a picture is as it was held, by its first letters; nil for what this device cannot draw.
    static func pixels(_ bytes: Data) -> CGSize? {
        guard
            let source = CGImageSourceCreateWithData(
                bytes as CFData, [kCGImageSourceShouldCache: false] as CFDictionary),
            let type = CGImageSourceGetType(source), UTType(type as String)?.conforms(to: .image) == true,
            let said = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
            let wide = said[kCGImagePropertyPixelWidth] as? CGFloat, wide >= 1,
            let high = said[kCGImagePropertyPixelHeight] as? CGFloat, high >= 1
        else { return nil }
        let lies = (said[kCGImagePropertyOrientation] as? Int ?? 1) > 4
        return lies ? CGSize(width: high, height: wide) : CGSize(width: wide, height: high)
    }

    /// It read small, or whole to be looked at, off the main thread.
    @concurrent fileprivate nonisolated func drawn(longest: Int) async -> UIImage? {
        guard
            let source = CGImageSourceCreateWithData(
                bytes as CFData, [kCGImageSourceShouldCache: false] as CFDictionary)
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

/// One of them over the words, with its way out in its corner.
struct AttachedPicture: View {
    let file: Attachment
    let size: CGSize
    let open: () -> Void
    let remove: () -> Void
    @State private var picture: UIImage?
    @State private var isRead = false

    static let high: CGFloat = 64

    /// So wide as it is, between a tall one that is cut and one that lies.
    static func wide(_ size: CGSize) -> CGFloat { min(max(high * size.width / size.height, high * 0.75), high * 1.5) }

    var body: some View {
        Button(action: open) {
            ZStack {
                Rectangle().fill(Plane.field)
                if let picture {
                    Image(uiImage: picture).resizable().interpolation(.high).scaledToFill()
                } else if isRead {
                    Image(systemName: "photo").font(.callout).foregroundStyle(Ink.tertiary)
                }
            }
            .frame(width: Self.wide(size), height: Self.high)
            .clipShape(.rect(cornerRadius: 12))
            .overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(.primary.opacity(0.12)) }
            .contentShape(.rect(cornerRadius: 12))
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text("Picture, \(file.name)")).accessibilityHint("Shows it large")
        .accessibilityIdentifier("attached-picture")
        .overlay(alignment: .topTrailing) {
            // Small to the eye, over the picture's corner, and a finger wide.
            Button(action: remove) {
                Image(systemName: "xmark").font(.system(size: 9, weight: .bold)).foregroundStyle(.white)
                    .frame(width: 20, height: 20).background(.black.opacity(0.62), in: .circle).padding(4)
                    .frame(width: 36, height: 36, alignment: .topTrailing).contentShape(.rect)
            }
            .buttonStyle(.plain).accessibilityLabel(Text("Remove \(file.name)"))
        }
        .task(id: file.id) {
            // As sharp as its place is on the sharpest screen.
            let share = max(Self.wide(size) / size.width, Self.high / size.height)
            picture = await file.drawn(longest: max(1, Int(max(size.width, size.height) * share * 3)))
            isRead = true
        }
    }
}

/// What is looked at large of what goes with a field's words: one of these pictures first.
struct AttachedLooked: Identifiable {
    let files: [Attachment]
    let first: UUID
    var id: UUID { first }

    init?(_ files: [Attachment], first: UUID) {
        self.files = files.filter { $0.size != nil }
        guard self.files.contains(where: { $0.id == first }) else { return nil }
        self.first = first
    }
}

/// The pictures that go with a field's words, large: a swipe leads to the next one.
struct AttachedLook: View {
    let files: [Attachment]
    @State private var at: UUID?
    @State private var bars = true
    @State private var close = false

    /// Those there were when it was pressed: one that goes meanwhile moves none of the others.
    init(_ looked: AttachedLooked) {
        files = looked.files
        _at = State(initialValue: looked.first)
    }

    private var index: Int { files.firstIndex { $0.id == at } ?? 0 }

    var body: some View {
        LookFrame(
            name: files[index].name, place: files.count > 1 ? Text("\(index + 1) of \(files.count)") : nil,
            file: nil, close: close, bars: bars
        ) { still in
            ScrollView(.horizontal) {
                LazyHStack(spacing: 0) {
                    ForEach(files) { file in
                        AttachedPage(file: file, close: $close) {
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
        .onChange(of: at) { close = false }
    }

    private func turn(_ by: Int) {
        guard files.indices.contains(index + by) else { return }
        withAnimation { at = files[index + by].id }
    }
}

private struct AttachedPage: View {
    let file: Attachment
    /// It is seen closer than whole.
    @Binding var close: Bool
    let tapped: () -> Void
    @State private var image: UIImage?
    /// It is nothing this device can draw.
    @State private var broken = false

    var body: some View {
        ZStack {
            Color.clear.contentShape(.rect).onTapGesture(perform: tapped)
            if let image {
                ChatZoom(image: image, file: nil, close: $close, tapped: tapped)
                    .accessibilityElement().accessibilityLabel(Text("Picture, \(file.name)"))
                    .accessibilityAddTraits(.isImage).accessibilityIdentifier("look-attached")
            } else if broken {
                Text("This picture can’t be shown.").foregroundStyle(.white.opacity(0.75)).padding(24)
            } else {
                ProgressView().tint(.white)
            }
        }
        .task(id: file.id) {
            let read = await file.drawn(longest: 4096)
            guard !Task.isCancelled else { return }
            image = read
            broken = read == nil
        }
        // Whole ones are large: only those beside the one that is seen stay.
        .onDisappear { image = nil }
    }
}
