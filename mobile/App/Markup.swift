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

    func summary(number: Int, size: CGSize) -> String {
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
        if mark.tool != .pen && mark.tool != .pin && mark.points.count < 2 { return }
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
                            context.fill(Path(bounds), with: .color(.black))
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

struct ShareFile: UIViewControllerRepresentable {
    let items: [Any]
    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: items, applicationActivities: nil)
    }
    func updateUIViewController(_ view: UIActivityViewController, context: Context) {}
}

struct MarkupView: View {
    @Bindable var capture: Capture
    let host: Computer
    let terminal: Terminal?
    @Environment(\.dismiss) private var dismiss
    @State private var share: Capture?
    @State private var reviewCover = false
    @State private var sending = false
    @State private var saved: String?
    @State private var issue: String?
    @FocusState private var writing: Bool

    var body: some View {
        VStack(spacing: 10) {
            MarkedImage(image: capture.image, marks: capture.preview)
                .overlay {
                    GeometryReader { proxy in
                        Color.clear.contentShape(.rect)
                            .modifier(
                                TouchDrag(
                                    enabled: !sending,
                                    changed: { value in
                                        writing = false
                                        capture.draw(value.location, in: proxy.size)
                                    },
                                    ended: { value in
                                        capture.draw(value.location, in: proxy.size)
                                        capture.finishDrawing()
                                    },
                                    cancelled: {
                                        let interruptedCover = capture.drawing?.tool == .cover
                                        capture.finishDrawing(interrupted: true)
                                        if interruptedCover { reviewCover = true }
                                    }))
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            HStack(spacing: 10) {
                Picker("Tool", selection: $capture.tool) {
                    ForEach(MarkTool.allCases) { tool in
                        Label(tool.title, systemImage: tool.icon).labelStyle(.iconOnly).tag(tool)
                    }
                }.pickerStyle(.segmented)
                ColorPicker("Ink", selection: $capture.color, supportsOpacity: false).labelsHidden().frame(
                    width: 44, height: 44
                )
                .disabled(capture.tool == .cover)
            }
            TextField("Add a note", text: $capture.note, axis: .vertical).focused($writing).lineLimit(1...3)
                .padding(12).background(.quinary, in: .rect(cornerRadius: 16))
            HStack(spacing: 10) {
                Button("Undo", systemImage: "arrow.uturn.backward", action: capture.undo).disabled(
                    capture.marks.isEmpty
                )
                .labelStyle(.iconOnly).buttonStyle(IconAction()).keyboardShortcut("z")
                Button("Redo", systemImage: "arrow.uturn.forward", action: capture.restore).disabled(
                    capture.redo.isEmpty
                )
                .labelStyle(.iconOnly).buttonStyle(IconAction()).keyboardShortcut(
                    "z", modifiers: [.command, .shift])
                Spacer()
                if sending { ProgressView() }
                Button("Upload", systemImage: "laptopcomputer") { upload() }
                    .disabled(sending || !host.canInteract).buttonStyle(.bordered)
                Button("Share", systemImage: "square.and.arrow.up") {
                    do { share = Capture(image: try capture.rendered()) } catch { issue = error.localizedDescription }
                }.labelStyle(.iconOnly).buttonStyle(IconAction())
            }.disabled(capture.drawing != nil || sending || reviewCover)
        }
        .padding(.horizontal, 14).padding(.bottom, 8)
        .sheetTitle("Mark up")
        .alert("Cover interrupted", isPresented: $reviewCover) {
            Button("OK", role: .cancel) {}
        } message: {
            Text("Check the covered area before sharing or uploading.")
        }
        .sheet(item: $share) { data in
            ShareFile(items: capture.note.isEmpty ? [data.image] : [data.image, capture.note])
        }
        .alert(
            "Preview uploaded", isPresented: Binding(get: { saved != nil }, set: { if !$0 { saved = nil } }),
            presenting: saved
        ) { path in
            Button("Copy path") { UIPasteboard.general.string = path }
            if let terminal {
                if !terminal.raw {
                    Button("Add to agent draft") {
                        if let reference = try? AttachmentReference(name: "Preview.png", path: path) {
                            terminal.agent.files.append(reference)
                            terminal.agent.appendScreen(capture.summary)
                            dismiss()
                        }
                    }
                }
                Button("Insert path") {
                    if let quoted = try? Shell.pathForPaste(path), terminal.paste(quoted + " ") { dismiss() }
                }.disabled(!terminal.canType)
            }
            Button("Done", role: .cancel) {}
        } message: { path in
            Text(verbatim: path)
        }
        .alert("Upload", isPresented: Binding(get: { issue != nil }, set: { if !$0 { issue = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: issue ?? "")
        }
    }

    private func upload() {
        guard capture.drawing == nil, !reviewCover, !sending, let session = host.ssh, host.canInteract else { return }
        sending = true
        Task {
            defer { sending = false }
            do {
                guard let bytes = try capture.rendered().pngData() else { throw CocoaError(.fileWriteUnknown) }
                let path = try await session.upload(bytes, name: "Preview.png")
                guard host.ssh === session else { throw BridgeFailure.disconnected }
                saved = path
            } catch { issue = error.localizedDescription }
        }
    }
}
