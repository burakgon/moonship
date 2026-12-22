import MoonshipBridge
import SwiftUI

enum MarkTool: String, CaseIterable, Identifiable {
    case pen, box, arrow, pin, cover
    var id: Self { self }
    var title: LocalizedStringKey {
        switch self {
        case .pen: "Pen"
        case .box: "Box"
        case .arrow: "Arrow"
        case .pin: "Numbered pin"
        case .cover: "Cover"
        }
    }
    var icon: String {
        switch self {
        case .pen: "pencil.tip"
        case .box: "rectangle"
        case .arrow: "arrow.up.right"
        case .pin: "1.circle"
        case .cover: "rectangle.fill"
        }
    }
}

struct Mark {
    let tool: MarkTool
    let color: Color
    private(set) var points: [CGPoint] = []

    mutating func add(_ point: CGPoint, size: CGSize) {
        let p = CGPoint(
            x: max(0, min(1, point.x / max(size.width, 1))), y: max(0, min(1, point.y / max(size.height, 1))))
        if tool == .pin {
            points = [p]
        } else if tool != .pen && points.count > 1 {
            points[1] = p
        } else if points.count < 4096 && points.last != p {
            points.append(p)
        }
    }

    func coordinates(in size: CGSize) -> [CGPoint] {
        points.map { CGPoint(x: $0.x * size.width, y: $0.y * size.height) }
    }

    // Round out at the source resolution so a scaled preview, exported
    // pixels and the coordinates sent to an agent all describe one box.
    // A click or a horizontal drag still leaves a visible opaque mark.
    func cover(in pixels: CGSize) -> CGRect {
        guard let a = points.first, let b = points.last else { return .zero }
        let minimum = max(4, (min(pixels.width, pixels.height) * 0.025).rounded())
        func span(_ start: CGFloat, _ end: CGFloat, _ limit: CGFloat) -> (CGFloat, CGFloat) {
            let lower = floor(min(start, end) * limit)
            let upper = ceil(max(start, end) * limit)
            let length = max(min(minimum, limit), upper - lower)
            let origin = floor((lower + upper - length) / 2)
            return (max(0, min(origin, limit - length)), length)
        }
        let (x, width) = span(a.x, b.x, pixels.width)
        let (y, height) = span(a.y, b.y, pixels.height)
        return CGRect(x: x, y: y, width: width, height: height)
    }

    func summary(number: Int, size: CGSize) -> String {
        if tool == .cover {
            let box = cover(in: size)
            return "cover (\(Int(box.minX)), \(Int(box.minY))) → (\(Int(box.maxX)), \(Int(box.maxY)))"
        }
        let xy = coordinates(in: size)
        func point(_ value: CGPoint) -> String {
            let x = max(0, min(Int(size.width) - 1, Int(value.x.rounded())))
            let y = max(0, min(Int(size.height) - 1, Int(value.y.rounded())))
            return "(\(x), \(y))"
        }
        guard let first = xy.first, let last = xy.last else { return "" }
        if tool == .pin { return "#\(number) " + point(first) }
        return tool.rawValue + " " + point(first) + " → " + point(last)
    }
}

@MainActor @Observable
final class Capture: Identifiable {
    let id = UUID()
    let image: UIImage
    var note = ""
    // A text-size or posture change can rebuild the entire presentation.
    // Keep the editor and any in-flight actions with this particular draft.
    var editingNote = false
    var noteSelection: TextSelection?
    var reviewCover = false
    var sending = false
    var tool = MarkTool.pen
    var color = Color.red
    var marks = [Mark]()
    var redo = [Mark]()

    private(set) var drawing: Mark?
    var preview: [Mark] { marks + (drawing.map { [$0] } ?? []) }

    func draw(_ point: CGPoint, in size: CGSize) {
        if drawing == nil { drawing = Mark(tool: tool, color: color) }
        drawing?.add(point, size: size)
    }

    /// Retain the last visible cover even if the system interrupts the drag.
    /// Incomplete ink or shape strokes can be discarded safely.
    func finishDrawing(interrupted: Bool = false) {
        guard let mark = drawing else { return }
        drawing = nil
        if !interrupted || mark.tool == .cover { append(mark) }
    }

    init(image: UIImage) { self.image = image }
    var pixels: CGSize {
        CGSize(width: (image.size.width * image.scale).rounded(), height: (image.size.height * image.scale).rounded())
    }
    var summary: String {
        var lines = [String]()
        if !note.isEmpty { lines.append(note) }
        let size = pixels
        lines.append("\(Int(size.width)) × \(Int(size.height)) px • origin (0, 0) top left")
        var pin = 0
        for mark in marks {
            if mark.tool == .pin { pin += 1 }
            lines.append(mark.summary(number: pin, size: size))
        }
        return lines.joined(separator: "\n")
    }

    func append(_ mark: Mark) {
        guard !mark.points.isEmpty else { return }
        if (mark.tool == .box || mark.tool == .arrow) && mark.points.count < 2 { return }
        marks.append(mark)
        redo = []
    }
    func undo() { if let mark = marks.popLast() { redo.append(mark) } }
    func restore() { if let mark = redo.popLast() { marks.append(mark) } }

    func rendered() throws -> UIImage {
        guard drawing == nil else { throw CocoaError(.fileWriteUnknown) }
        guard !marks.isEmpty else { return image }
        let render = ImageRenderer(
            content: MarkedImage(image: image, marks: marks)
                .frame(width: image.size.width, height: image.size.height).dynamicTypeSize(.medium))
        render.scale = image.scale
        // Do not silently return the original when a cover failed to render.
        guard let result = render.uiImage else { throw CocoaError(.fileWriteUnknown) }
        return result
    }
}

private struct MarkedImage: View {
    let image: UIImage
    let marks: [Mark]

    var body: some View {
        Image(uiImage: image).resizable().aspectRatio(contentMode: .fit)
            .overlay {
                Canvas { context, size in
                    let resolution = CGSize(
                        width: image.size.width * image.scale, height: image.size.height * image.scale)
                    let unit = min(size.width, size.height)
                    let line = max(1.5, unit * 0.008)
                    var pin = 0
                    for mark in marks {
                        let points = mark.coordinates(in: size)
                        guard let first = points.first, let last = points.last else { continue }
                        let bounds = CGRect(
                            x: min(first.x, last.x), y: min(first.y, last.y),
                            width: abs(last.x - first.x), height: abs(last.y - first.y))
                        var path = Path()
                        switch mark.tool {
                        case .pin:
                            pin += 1
                            let r = unit * 0.037
                            let point = CGPoint(
                                x: min(size.width - r, max(r, first.x)), y: min(size.height - r, max(r, first.y)))
                            let circle = Path(
                                ellipseIn: CGRect(x: point.x - r, y: point.y - r, width: r * 2, height: r * 2))
                            context.fill(circle, with: .color(.black))
                            context.stroke(circle, with: .color(mark.color), lineWidth: line)
                            context.draw(
                                Text(verbatim: String(pin)).font(
                                    .system(size: r * 1.17, weight: .bold, design: .rounded)
                                )
                                .foregroundStyle(.white), at: point)
                            continue
                        case .cover:
                            let pixels = mark.cover(in: resolution)
                            let scale = CGAffineTransform(
                                scaleX: size.width / max(1, resolution.width),
                                y: size.height / max(1, resolution.height))
                            context.fill(
                                Path(pixels.applying(scale)), with: .color(.black), style: FillStyle(antialiased: false)
                            )
                            continue
                        case .box:
                            path.addRoundedRect(in: bounds, cornerSize: CGSize(width: line * 1.7, height: line * 1.7))
                        case .pen:
                            if points.count == 1 {
                                context.fill(
                                    Path(
                                        ellipseIn: CGRect(
                                            x: first.x - line / 2, y: first.y - line / 2, width: line, height: line)),
                                    with: .color(mark.color))
                            } else {
                                path.addLines(points)
                            }
                        case .arrow:
                            let angle = atan2(last.y - first.y, last.x - first.x)
                            let length = min(7 * line, hypot(last.x - first.x, last.y - first.y) * 0.44)
                            path.move(to: first)
                            path.addLine(to: last)
                            for offset in [-0.49, 0.49] {
                                path.move(to: last)
                                path.addLine(
                                    to: CGPoint(
                                        x: last.x - length * cos(angle + offset),
                                        y: last.y - length * sin(angle + offset)))
                            }
                        }
                        context.stroke(
                            path, with: .color(mark.color),
                            style: StrokeStyle(lineWidth: line, lineCap: .round, lineJoin: .round))
                    }
                }
            }.clipped()
    }
}

/// Anchor the system share controller to its button on the same screen.
/// Present it directly so a refresh of the canvas cannot rebuild the sheet.
private struct SharePicture: UIViewControllerRepresentable {
    let items: () -> [Any]?
    @Environment(\.isEnabled) private var enabled

    final class Controller: UIViewController {
        var items: (() -> [Any]?)?
        let button = UIButton(type: .system)

        override func loadView() {
            button.setImage(UIImage(systemName: "square.and.arrow.up"), for: .normal)
            button.accessibilityIdentifier = "markup-share"
            button.accessibilityLabel = String(localized: "Share")
            button.addTarget(self, action: #selector(shareImage), for: .touchUpInside)
            view = button
        }

        @objc private func shareImage() {
            guard presentedViewController == nil, view.window != nil, let items = items?() else { return }
            let share = UIActivityViewController(activityItems: items, applicationActivities: nil)
            share.popoverPresentationController?.sourceView = button
            share.popoverPresentationController?.sourceRect = button.bounds
            present(share, animated: true)
        }
    }

    func makeUIViewController(context: Context) -> Controller { Controller() }
    func updateUIViewController(_ controller: Controller, context: Context) {
        controller.items = items
        controller.button.isEnabled = enabled
    }
}

/// Lay out the controls around the picture. A folded display gets one
/// unobstructed surface for drawing and the other for tools and notes.
struct MarkupLayout {
    let canvas: CGRect
    let actions: CGRect
    let tools: CGRect
    let vertical: Bool

    init(size: CGSize, image: CGSize, division: DisplayDivision?) {
        let width = max(0, size.width)
        let height = max(0, size.height)
        let bar: CGFloat = 56
        if let division {
            let frames = LiveDeckLayout(size: size, division: division, enabled: false, preference: nil)
            if let panel = frames.inspector {
                canvas = frames.picture
                actions = CGRect(x: panel.minX, y: panel.minY, width: panel.width, height: bar)
                tools = CGRect(x: panel.minX, y: panel.maxY - bar, width: panel.width, height: bar)
                vertical = false
                return
            }
        }
        let top = min(height, bar)
        let remaining = height - top
        actions = CGRect(x: 0, y: 0, width: width, height: top)
        // Only move the palette to the side when it makes the image larger.
        func scale(_ w: CGFloat, _ h: CGFloat) -> CGFloat {
            min(w / max(1, image.width), h / max(1, image.height))
        }
        vertical =
            remaining >= 324 && width >= 300
            && scale(width - bar, remaining) > scale(width, remaining - bar)
        if vertical {
            canvas = CGRect(x: 0, y: top, width: width - bar, height: remaining)
            tools = CGRect(x: width - bar, y: top, width: bar, height: remaining)
        } else {
            let bottom = min(bar, remaining)
            canvas = CGRect(x: 0, y: top, width: width, height: remaining - bottom)
            tools = CGRect(x: 0, y: height - bottom, width: width, height: bottom)
        }
    }
}

struct MarkupView: View {
    @Bindable var capture: Capture
    let host: Computer
    let terminal: Terminal?
    var resumable = false
    @Environment(\.dismiss) private var dismiss
    @Environment(\.theme) private var theme
    @Environment(\.scenePhase) private var phase
    @Environment(\.dynamicTypeSize) private var type
    @Environment(Preferences.self) private var preferences
    @State private var issue: String?
    @State private var discard = false
    @FocusState private var writing: Bool

    private var busy: Bool { capture.drawing != nil || capture.sending || capture.reviewCover }

    private var picture: some View {
        MarkedImage(image: capture.image, marks: capture.preview)
            .overlay {
                GeometryReader { proxy in
                    Color.clear.contentShape(.rect)
                        .modifier(
                            TouchDrag(
                                enabled: !capture.sending && !capture.editingNote && !capture.reviewCover,
                                changed: { value in capture.draw(value.location, in: proxy.size) },
                                ended: { value in
                                    capture.draw(value.location, in: proxy.size)
                                    capture.finishDrawing()
                                },
                                cancelled: {
                                    let interruptedCover = capture.drawing?.tool == .cover
                                    capture.finishDrawing(interrupted: true)
                                    if interruptedCover { capture.reviewCover = true }
                                }))
                }
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Screenshot")
            .accessibilityAddTraits(.isImage)
            .accessibilityIdentifier("markup-picture")
    }

    private func close() {
        if resumable || capture.marks.isEmpty && capture.note.isEmpty {
            dismiss()
        } else {
            discard = true
        }
    }

    private func actions(width: CGFloat) -> some View {
        HStack(spacing: 0) {
            Button("Close", systemImage: "xmark", action: close)
                .keyboardShortcut(.cancelAction)
                .background(.quinary, in: .circle)
                .accessibilityIdentifier("markup-close")
            Spacer(minLength: 4).frame(maxWidth: 18)
            Button("Undo", systemImage: "arrow.uturn.backward", action: capture.undo)
                .disabled(capture.marks.isEmpty).keyboardShortcut("z")
            Button("Redo", systemImage: "arrow.uturn.forward", action: capture.restore)
                .disabled(capture.redo.isEmpty).keyboardShortcut("z", modifiers: [.command, .shift])
            Spacer(minLength: 0)
            PreviewUploadButton(source: .picture(capture), host: host, terminal: terminal, sending: $capture.sending)
                .accessibilityIdentifier("markup-upload")
            SharePicture {
                guard !busy else { return nil }
                do {
                    let image = try capture.rendered()
                    return capture.note.isEmpty ? [image] : [image, capture.note]
                } catch {
                    issue = error.localizedDescription
                    return nil
                }
            }.frame(width: 44, height: 44)
        }
        .padding(.horizontal, width > 264 ? 14 : 6)
        .overlay {
            if width >= 530 && !type.isAccessibilitySize {
                Text("Mark Up").font(.headline).foregroundStyle(.primary)
                    .accessibilityAddTraits(.isHeader)
            }
        }
        .labelStyle(.iconOnly).buttonStyle(IconAction()).disabled(busy)
    }

    private var noteButton: some View {
        Button {
            capture.editingNote = true
        } label: {
            if capture.note.isEmpty {
                Label("Add a Note", systemImage: "note.text")
            } else {
                Label("Edit Note", systemImage: "note.text").foregroundStyle(theme.tint)
            }
        }
        .buttonStyle(IconAction()).labelStyle(.iconOnly)
        .accessibilityIdentifier("markup-note")
        .accessibilityValue(Text(verbatim: capture.note))
    }

    private func palette(vertical: Bool, length: CGFloat, folded: Bool) -> some View {
        let layout = vertical ? AnyLayout(VStackLayout(spacing: 0)) : AnyLayout(HStackLayout(spacing: 0))
        let compact = length < (folded ? 272 : 316)
        return layout {
            if compact {
                Menu {
                    Picker("Tool", selection: $capture.tool) {
                        ForEach(MarkTool.allCases) { tool in
                            Label(tool.title, systemImage: tool.icon).tag(tool)
                        }
                    }
                } label: {
                    Label(capture.tool.title, systemImage: capture.tool.icon).labelStyle(.iconOnly).frame(
                        width: 44, height: 44)
                }
            } else {
                layout {
                    ForEach(MarkTool.allCases) { tool in
                        let selected = tool == capture.tool
                        Button(tool.title, systemImage: tool.icon) { capture.tool = tool }
                            .labelStyle(.iconOnly).buttonStyle(IconAction())
                            .foregroundStyle(selected ? theme.tint : Color.primary)
                            .background(selected ? theme.tint.opacity(0.16) : Color.clear, in: .circle)
                            .accessibilityAddTraits(selected ? .isSelected : [])
                            .accessibilityIdentifier("markup-" + tool.rawValue)
                    }
                }.padding(2).background(.quinary, in: .capsule)
            }
            ColorPicker("Ink", selection: $capture.color, supportsOpacity: false)
                .labelsHidden().frame(width: 44, height: 44)
                .disabled(capture.tool == .cover)
            if !folded { noteButton }
        }
        .disabled(busy)
    }

    private func finishNote() {
        writing = false
        capture.editingNote = false
        capture.noteSelection = nil
    }

    private func note(in proxy: GeometryProxy) -> some View {
        let fold = DisplayDivision.active(in: proxy, minimum: CGSize(width: 230, height: 86))
        let layout = LiveDeckLayout(size: proxy.size, division: fold, enabled: true, preference: nil, typing: true)
        let height = min(proxy.size.height, max(96, min(216, (proxy.size.height * 0.32).rounded())))
        let field =
            layout.input
            ?? CGRect(
                x: 0, y: proxy.size.height - height, width: proxy.size.width, height: height)
        let canvas =
            layout.input == nil
            ? CGRect(x: 0, y: 0, width: proxy.size.width, height: field.minY) : layout.picture
        return ZStack(alignment: .topLeading) {
            MarkedImage(image: capture.image, marks: capture.marks)
                .frame(width: canvas.width, height: canvas.height)
                .contentShape(.rect)
                .onTapGesture(perform: finishNote)
                .accessibilityHidden(true)
                .position(x: canvas.midX, y: canvas.midY)
            HStack(alignment: .top, spacing: 8) {
                TextEditor(text: $capture.note, selection: $capture.noteSelection)
                    .font(.body).focused($writing)
                    .accessibilityIdentifier("markup-note-text")
                    .accessibilityLabel("Add a note")
                    .scrollContentBackground(.hidden)
                    .padding(.horizontal, 8)
                    .padding(.vertical, 4)
                    .background(.quinary, in: .rect(cornerRadius: 16))
                    .overlay(alignment: .topLeading) {
                        if capture.note.isEmpty {
                            Text("Add a note").foregroundStyle(Ink.secondary)
                                .lineLimit(1).padding(.leading, 13).padding(.top, 12)
                                .allowsHitTesting(false).accessibilityHidden(true)
                        }
                    }
                    .onAppear { writing = true }
                Button("Done", systemImage: "checkmark", action: finishNote)
                    .labelStyle(.iconOnly).buttonStyle(IconAction())
                    .keyboardShortcut(.return, modifiers: .command)
                    .foregroundStyle(theme.interfaceTint)
                    .background(theme.interfaceTint.opacity(0.15), in: .circle)
                    .accessibilityIdentifier("markup-note-done")
            }
            .padding(12)
            .frame(width: field.width, height: field.height)
            .position(x: field.midX, y: field.midY)
        }
    }

    var body: some View {
        GeometryReader { proxy in
            if capture.editingNote {
                note(in: proxy)
            } else {
                let fold = DisplayDivision.active(in: proxy, minimum: CGSize(width: 250, height: 174))
                let layout = MarkupLayout(size: proxy.size, image: capture.image.size, division: fold)
                picture.frame(width: layout.canvas.width, height: layout.canvas.height)
                    .position(x: layout.canvas.midX, y: layout.canvas.midY)
                actions(width: layout.actions.width)
                    .frame(width: layout.actions.width, height: layout.actions.height)
                    .position(x: layout.actions.midX, y: layout.actions.midY)
                if fold != nil {
                    Button {
                        capture.editingNote = true
                    } label: {
                        VStack(alignment: .leading, spacing: 8) {
                            Label {
                                if capture.note.isEmpty { Text("Add a Note") } else { Text("Edit Note") }
                            } icon: {
                                Image(systemName: "note.text")
                            }.font(.headline).foregroundStyle(theme.tint)
                            if !capture.note.isEmpty {
                                Text(verbatim: capture.note).lineLimit(5).multilineTextAlignment(.leading)
                            }
                        }.frame(maxWidth: .infinity, minHeight: 44, alignment: .leading).padding(.horizontal)
                    }
                    .buttonStyle(.plain).disabled(busy).accessibilityIdentifier("markup-note")
                    .frame(width: layout.actions.width, height: layout.tools.minY - layout.actions.maxY)
                    .clipped()
                    .position(x: layout.actions.midX, y: (layout.actions.maxY + layout.tools.minY) / 2)
                }
                palette(
                    vertical: layout.vertical, length: layout.vertical ? layout.tools.height : layout.tools.width,
                    folded: fold != nil
                )
                .frame(width: layout.tools.width, height: layout.tools.height)
                .position(x: layout.tools.midX, y: layout.tools.midY)
            }
        }
        .background(theme.backdrop.ignoresSafeArea())
        .preferredColorScheme(theme.isDark ? .dark : .light)
        .tint(theme.interfaceTint)
        .privacySensitive()
        .overlay { if phase != .active && preferences.lock { theme.backdrop.ignoresSafeArea() } }
        .interactiveDismissDisabled()
        .alert("Discard your edits?", isPresented: $discard) {
            Button("Discard Changes", role: .destructive) { dismiss() }
            Button("Cancel", role: .cancel) {}
        }
        .alert("Cover interrupted", isPresented: $capture.reviewCover) {
            Button("OK", role: .cancel) {}
        } message: {
            Text("Check the covered area before sharing or uploading.")
        }
        .alert("That did not work", isPresented: Binding(get: { issue != nil }, set: { if !$0 { issue = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: issue ?? "")
        }
    }
}
