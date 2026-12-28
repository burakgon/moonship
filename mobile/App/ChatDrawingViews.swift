import MoonshipBridge
import SwiftUI

/// Words with the formulas among them, those drawn so far by what they say.
struct ChatFormulas<Words: View>: View {
    let spans: [MarkdownSpan]
    @ViewBuilder let words: ([String: ChatDrawing]) -> Words
    @Environment(\.theme) private var theme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(ChatDrawingLook.self) private var look: ChatDrawingLook?

    var body: some View {
        let formulas = look == nil ? [] : Set(spans.compactMap(\.formula))
        if formulas.isEmpty {
            words([:])
        } else {
            let colors = ChatDrawing.Colors(theme, contrast: contrast)
            let ones = formulas.map { ChatDrawings.shared.one(.line, $0, in: colors) }
            words(Dictionary(uniqueKeysWithValues: ones.filter { $0.drawn != nil }.map { ($0.text, $0) }))
                .background(ChatDrawingMark())
                .onChange(of: colors, initial: true) { for one in ones { ChatDrawings.shared.ask(for: one, in: $1) } }
        }
    }
}

/// Under what may take another height as it is drawn: by these the list knows
/// where that begins and ends in a row.
struct ChatDrawingMark: UIViewRepresentable {
    final class Mark: UIView {}

    func makeUIView(context: Context) -> Mark {
        let mark = Mark()
        mark.isUserInteractionEnabled = false
        return mark
    }
    func updateUIView(_ mark: Mark, context: Context) {}

    /// Those in a row, from its top on.
    @MainActor static func places(in row: UIView) -> [CGRect] {
        func marks(_ view: UIView) -> [UIView] { view is Mark ? [view] : view.subviews.flatMap(marks) }
        return marks(row).map { $0.convert($0.bounds, to: row) }.sorted { ($0.minY, $0.minX) < ($1.minY, $1.minX) }
    }
}

/// A word over a drawing, or its symbol alone where there is no room.
struct ChatDrawingButton: View {
    let name: Text
    let symbol: String
    var worded = true
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Group { if worded { name } else { Image(systemName: symbol) } }
                .chatFont(size: 13.5, weight: .medium).foregroundStyle(Ink.secondary).lineLimit(1)
                .padding(.horizontal, worded ? 8 : 0)
                .frame(minWidth: 44, minHeight: 44).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .accessibilityLabel(name)
    }
}

/// Why something is not drawn, and Try Again where that may help.
struct ChatNotDrawn: View {
    let why: ChatDrawing.Why
    var one: ChatDrawing?

    var body: some View {
        HStack(spacing: 4) {
            Text(verbatim: why.words()).chatFont(size: ChatType.small).foregroundStyle(Ink.secondary)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier("chat-not-drawn")
            if why == .failed || why == .slow && one != nil {
                Button {
                    if why == .slow, let one { ChatDrawings.shared.tryAgain(one) } else { ChatDrawings.shared.tryAgain() }
                } label: {
                    Text("Try Again").chatFont(size: ChatType.small, weight: .semibold).padding(.horizontal, 6)
                        .frame(minHeight: 44).contentShape(.rect)
                }
                .buttonStyle(.plain).padding(.vertical, -14)
                .accessibilityIdentifier("chat-draw-again")
            }
        }
    }
}

/// A diagram in the colours of its chat, on the card a block of code has: at
/// most as wide, and large with a press on it. Its text stands there until
/// it is drawn, where it cannot be, and with Show Text.
struct ChatDiagram: View {
    let text: String
    var said: String?
    var path = [Int]()
    @Environment(\.theme) private var theme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(ChatDrawingLook.self) private var look: ChatDrawingLook?
    @Environment(\.chatWidth) private var width
    @Environment(\.chatInset) private var inset
    @Environment(\.drawingShare) private var share
    @ScaledMetric(relativeTo: .body) private var size = ChatType.text
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure

    var body: some View {
        let colors = ChatDrawing.Colors(theme, contrast: contrast)
        let one = ChatDrawings.shared.one(.diagram, text, in: colors)
        // One place for both, so that its mark stays as they change.
        VStack(alignment: .leading, spacing: 0) {
            if let drawn = one.drawn, !one.asText {
                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: 0) {
                        Text(verbatim: one.name).font(.caption.weight(.medium)).foregroundStyle(Ink.secondary)
                            .lineLimit(1).fixedSize().accessibilityHidden(true)
                        Spacer(minLength: 0)
                        ViewThatFits(in: .horizontal) {
                            tools(one, worded: true)
                            tools(one, worded: false)
                        }
                        .padding(.vertical, -14).padding(.trailing, -14)
                    }
                    picture(one, drawn)
                }
                .padding(12)
                .background(Plane.raised, in: .rect(cornerRadius: 12))
            } else {
                ChatCode(lang: "mermaid", text: text, said: said, drawing: one, path: path)
            }
        }
        .background(ChatDrawingMark())
        .onChange(of: colors, initial: true) { ChatDrawings.shared.ask(for: one, in: $1) }
    }

    private func tools(_ one: ChatDrawing, worded: Bool) -> some View {
        HStack(spacing: 0) {
            ChatDrawingButton(name: Text("Show Text"), symbol: "text.alignleft", worded: worded) { one.asText = true }
                .accessibilityIdentifier("chat-diagram-text")
            ChatDrawingButton(
                name: Text("Open Large"), symbol: "arrow.up.left.and.arrow.down.right", worded: worded
            ) { look?.at = one }
            .accessibilityIdentifier("chat-diagram-large")
            ChatCopyButton(words: text)
        }
        .fixedSize()
    }

    private func picture(_ one: ChatDrawing, _ drawn: Drawing) -> some View {
        // It is as wide as the card at most: that is what a share is of.
        let room = share < 1 ? ChatType.room(width, measure: measure, inset: inset + 24) : .infinity
        let by = drawn.fit(size, room: room) * share
        return Button {
            look?.at = one
        } label: {
            ChatCanvas(drawing: drawn).frame(maxWidth: drawn.size.width * by).frame(maxWidth: .infinity)
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: one.name + ", " + text))
        .modifier(SaidBy(name: said, words: one.name + ", " + text))
        .accessibilityAddTraits(.isImage)
        .accessibilityIdentifier("chat-diagram")
    }
}

/// A drawing, as large as its place.
private struct ChatCanvas: View {
    let drawing: Drawing

    var body: some View {
        // One of very many parts is painted beside the main thread.
        Canvas(rendersAsynchronously: drawing.weight > 3000) { context, size in
            context.withCGContext { context in
                context.scaleBy(x: size.width / drawing.size.width, y: size.height / drawing.size.height)
                drawing.paint(in: context)
            }
        }
        .aspectRatio(drawing.size.width / drawing.size.height, contentMode: .fit)
    }
}

/// A formula on lines of its own, in the middle of them. One wider than the
/// chat moves sideways, as code does.
struct ChatFormula: View {
    let text: String
    /// All of it as it was written; nil for one in a fence.
    let written: String?
    var said: String?
    var path = [Int]()
    @Environment(\.theme) private var theme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.displayScale) private var scale
    @Environment(\.drawingShare) private var share
    @Environment(ChatDrawingLook.self) private var look: ChatDrawingLook?
    @ScaledMetric(relativeTo: .body) private var size = ChatType.text

    var body: some View {
        if look == nil {
            words
        } else {
            let colors = ChatDrawing.Colors(theme, contrast: contrast)
            let one = ChatDrawings.shared.one(.block, text, in: colors)
            VStack(alignment: .leading, spacing: 0) {
                if let drawn = one.drawn, let picture = one.picture(by: drawn.fit(size) * share, scale: scale) {
                    formula(Image(uiImage: picture))
                } else if written == nil {
                    ChatCode(lang: "math", text: text, said: said, drawing: one, path: path)
                } else {
                    VStack(alignment: .leading, spacing: 4) {
                        words
                        if let why = one.why { ChatNotDrawn(why: why, one: one) }
                    }
                }
            }
            .background(ChatDrawingMark())
            .onChange(of: colors, initial: true) { ChatDrawings.shared.ask(for: one, in: $1) }
        }
    }

    private var words: some View {
        Text(verbatim: written ?? text).chatFont(size: ChatType.text).lineSpacing(ChatType.leading)
            .modifier(ChatMarkable(path: path, words: written ?? text)).fixedSize(horizontal: false, vertical: true)
            .modifier(SaidBy(name: said, words: text))
    }

    private func formula(_ picture: Image) -> some View {
        ViewThatFits(in: .horizontal) {
            picture.padding(.horizontal, 36).frame(maxWidth: .infinity)
            picture.padding(.trailing, 36).frame(maxWidth: .infinity)
            ScrollView(.horizontal, showsIndicators: false) { picture }.padding(.trailing, 36)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: text))
        .modifier(SaidBy(name: said, words: text))
        .accessibilityAddTraits(.isImage)
        .accessibilityIdentifier("chat-formula")
        .overlay(alignment: .trailing) {
            ChatCopyButton(words: text, ink: Ink.tertiary).padding(.trailing, -14)
        }
        .padding(.vertical, 4)
    }
}

/// Has what a chat's words hold drawn, and shows one of them large.
struct ChatDraws: ViewModifier {
    @Bindable var look: ChatDrawingLook

    func body(content: Content) -> some View {
        content.environment(look).fullScreenCover(item: $look.at) { ChatDrawingPage(one: $0) }
    }
}

/// A diagram large, on a card in the colours it has in its chat.
private struct ChatDrawingPage: View {
    let one: ChatDrawing
    @State private var picture: UIImage?
    @State private var file: URL?
    @State private var bars = true
    @State private var close = false

    var body: some View {
        LookFrame(name: one.name, file: file, close: close, bars: bars) { _ in
            ZStack {
                Color.clear.contentShape(.rect).onTapGesture(perform: tapped)
                if let picture {
                    ChatZoom(image: picture, file: file, close: $close, tapped: tapped).id(ObjectIdentifier(picture))
                        .accessibilityElement().accessibilityLabel(Text(verbatim: one.name + ", " + one.text))
                        .accessibilityAddTraits(.isImage).accessibilityIdentifier("look-diagram")
                }
            }
        }
        .task(id: one.drawn?.id) {
            guard let drawn = one.drawn, drawn.weight > 0, let ground = one.colors?.paper else { return }
            let made = await Self.large(drawn, on: ground)
            guard !Task.isCancelled else { return }
            picture = made
            file = await Self.file(made, name: one.name)
        }
        .onDisappear { if let file { try? FileManager.default.removeItem(at: file.deletingLastPathComponent()) } }
    }

    private func tapped() { withAnimation(.easeOut(duration: 0.15)) { bars.toggle() } }

    /// Three pixels for each point of it, but no more than memory bears, and
    /// some of its ground around it.
    @concurrent private static func large(_ drawn: Drawing, on ground: UInt32) async -> UIImage {
        let around: CGFloat = 16
        let (width, height) = (drawn.size.width + 2 * around, drawn.size.height + 2 * around)
        let by = min(3, Drawing.finest(CGSize(width: width, height: height)))
        return drawn.picture(by: by, scale: 1, ground: ground, around: around)
    }

    /// The same as a file to be shared.
    @concurrent private static func file(_ picture: UIImage, name: String) async -> URL? {
        let files = FileManager.default
        let folder = files.temporaryDirectory.appendingPathComponent("chat-diagrams", isDirectory: true)
            .appendingPathComponent(UUID().uuidString, isDirectory: true)
        let url = folder.appendingPathComponent(name + ".png")
        do {
            try files.createDirectory(at: folder, withIntermediateDirectories: true)
            try picture.pngData()?.write(to: url)
            return url
        } catch { return nil }
    }
}
