import SwiftUI

private struct StrokeSymbol: View {
    let points: [CGPoint]
    @Environment(\.theme) private var theme
    var body: some View {
        Canvas { context, size in
            let length = min(size.width, size.height) * 0.74
            let line = points.map { CGPoint(x: size.width / 2 + $0.x * length, y: size.height / 2 + $0.y * length) }
            guard let first = line.first else { return }
            var path = Path()
            path.addLines(line)
            context.stroke(
                path, with: .color(theme.tint), style: StrokeStyle(lineWidth: 2.4, lineCap: .round, lineJoin: .round))
            context.fill(
                Path(ellipseIn: CGRect(x: first.x - 3, y: first.y - 3, width: 6, height: 6)), with: .color(.orange))
        }.accessibilityHidden(true)
    }
}

private struct StrokePad: View {
    let finished: ([CGPoint]) -> Void
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var points = [CGPoint]()
    var body: some View {
        Canvas { context, _ in
            guard let first = points.first else { return }
            var line = Path()
            line.addLines(points)
            if !reduceMotion {
                context.drawLayer { layer in
                    layer.addFilter(.blur(radius: 7))
                    layer.stroke(line, with: .color(theme.tint.opacity(0.72)), lineWidth: 10)
                }
            }
            context.stroke(
                line, with: .color(theme.tint), style: .init(lineWidth: 5, lineCap: .round, lineJoin: .round))
            context.fill(
                Path(ellipseIn: CGRect(x: first.x - 5, y: first.y - 5, width: 10, height: 10)), with: .color(.orange))
        }
        .contentShape(Rectangle())
        .modifier(
            TouchDrag(
                changed: { value in
                    if let last = points.last, hypot(value.location.x - last.x, value.location.y - last.y) < 1.4 {
                        return
                    }
                    if points.count < 4096 { points.append(value.location) }
                },
                ended: { event in
                    let path = points + [event.location]
                    points = []
                    finished(path)
                }, cancelled: { points = [] })
        )
        .accessibilityElement().accessibilityLabel("Draw a shape")
        .accessibilityIdentifier("drawing-pad")
    }
}

/// When there is space, keep the examples beside the drawing surface.
/// On a divided display the pen never needs to cross the fold.
struct StrokeArea: Equatable {
    let pad: CGRect
    let guide: CGRect?
    static let minimum = CGSize(width: 204, height: 166)

    init(size: CGSize, division: DisplayDivision?) {
        let w = max(0, size.width)
        let h = max(0, size.height)
        if let division {
            if division.horizontal {
                guide = CGRect(x: 0, y: 0, width: division.firstEnd, height: h)
                pad = CGRect(x: division.secondStart, y: 0, width: division.length(first: false), height: h)
            } else {
                guide = CGRect(x: 0, y: 0, width: w, height: division.firstEnd)
                pad = CGRect(x: 0, y: division.secondStart, width: w, height: division.length(first: false))
            }
        } else if w >= 690 && h >= 242 {
            let width = min(345, (w * 0.36).rounded())
            guide = CGRect(x: 0, y: 0, width: width, height: h)
            pad = CGRect(x: width + 6, y: 0, width: w - width - 6, height: h)
        } else {
            guide = nil
            pad = CGRect(x: 0, y: 0, width: w, height: h)
        }
    }
}

struct GestureOverlay: View {
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet
    @Environment(Preferences.self) private var preferences
    @Environment(\.theme) private var theme
    @Environment(\.scenePhase) private var phase
    @State private var rejected = false
    @State private var showingGuide = false
    @Environment(\.dynamicTypeSize) private var type

    private func pad(inline: Bool) -> some View {
        ZStack {
            theme.sheet.opacity(0.96)
            StrokePad { path in
                guard phase == .active, terminal.drawing, terminal.canType else {
                    terminal.drawing = false
                    return
                }
                guard let match = StrokeMatcher.match(path, against: preferences.gestures) else {
                    rejected = true
                    if preferences.haptics { UINotificationFeedbackGenerator().notificationOccurred(.warning) }
                    return
                }
                terminal.drawing = false
                if preferences.haptics { UIImpactFeedbackGenerator(style: .light).impactOccurred() }
                match.binding.action.run(terminal, fleet: fleet)
            }
            VStack {
                HStack(spacing: 8) {
                    Button("Drawn shortcuts", systemImage: "questionmark.circle") { showingGuide = true }
                        .buttonStyle(IconAction()).labelStyle(.iconOnly)
                        .accessibilityIdentifier("drawing-guide")
                    Text(rejected ? "No match. Try again." : "Draw a shortcut")
                        .font(.headline).multilineTextAlignment(.center).dynamicTypeSize(...DynamicTypeSize.xxLarge)
                        .frame(maxWidth: .infinity)
                    Button("Cancel", systemImage: "xmark") { terminal.drawing = false }
                        .buttonStyle(IconAction()).labelStyle(.iconOnly)
                        .accessibilityIdentifier("drawing-cancel")
                }
                Spacer(minLength: 0)
                if inline && !type.isAccessibilitySize {
                    ScrollView(.horizontal) {
                        HStack(alignment: .top, spacing: 10) {
                            ForEach(preferences.gestures) { item in
                                VStack(spacing: 4) {
                                    StrokeSymbol(points: item.points).frame(width: 32, height: 32)
                                    Text(verbatim: item.action.label).font(.caption)
                                        .multilineTextAlignment(.center).lineLimit(2)
                                }.frame(minWidth: 62, maxWidth: 106)
                            }
                        }.padding(.horizontal, 5).padding(.bottom, 5)
                    }
                    .scrollBounceBehavior(.basedOnSize)
                    .defaultScrollAnchor(.center, for: .alignment)
                    .frame(maxHeight: 92, alignment: .bottom)
                }
            }.padding(12)
            RoundedRectangle(cornerRadius: 20).strokeBorder(theme.tint.opacity(0.72), lineWidth: 2)
                .padding(4).allowsHitTesting(false)
        }
    }

    private var guide: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                Text("Start at the orange dot. Draw in one stroke.")
                    .font(.subheadline).foregroundStyle(theme.muted)
                    .fixedSize(horizontal: false, vertical: true)
                ForEach(preferences.gestures) { item in
                    HStack(spacing: 14) {
                        StrokeSymbol(points: item.points)
                            .frame(width: 46, height: 46)
                            .background(theme.tint.opacity(0.09), in: .rect(cornerRadius: 14))
                        Text(verbatim: item.action.label)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            .padding(18)
        }
        .scrollBounceBehavior(.basedOnSize)
        .accessibilityIdentifier("drawing-reference")
    }

    var body: some View {
        GeometryReader { space in
            let division = DisplayDivision.active(in: space, minimum: StrokeArea.minimum)
            let area = StrokeArea(size: space.size, division: division)
            ZStack(alignment: .topLeading) {
                theme.sheet.opacity(0.96)
                if let side = area.guide {
                    guide.frame(width: side.width, height: side.height)
                        .offset(x: side.minX, y: side.minY)
                }
                pad(inline: area.guide == nil)
                    .frame(width: area.pad.width, height: area.pad.height)
                    .offset(x: area.pad.minX, y: area.pad.minY)
            }
        }
        .accessibilityAddTraits(.isModal)
        .onAppear { terminal.keyboard = false }
        .sheet(isPresented: $showingGuide) {
            NavigationStack { guide.sheetTitle("Drawn shortcuts") }
        }
        .onChange(of: phase) { _, value in if value != .active { terminal.drawing = false } }
        .onChange(of: terminal.canType) { _, ready in if !ready { terminal.drawing = false } }
        .onDisappear { terminal.drawing = false }
        .accessibilityAction(.escape) { terminal.drawing = false }
    }
}

struct GestureSettings: View {
    @Environment(Preferences.self) private var prefs
    @Environment(\.theme) private var theme
    @State private var editing: GestureBinding?
    @State private var example = ""
    @State private var reset = false

    var body: some View {
        List {
            Section {
                ZStack {
                    RoundedRectangle(cornerRadius: 20).fill(theme.tint.opacity(0.065))
                    if example.isEmpty {
                        Text("Try a shape").foregroundStyle(.secondary)
                    } else {
                        Text(verbatim: example).multilineTextAlignment(.center)
                    }
                    StrokePad { raw in
                        if let result = StrokeMatcher.match(raw, against: prefs.gestures) {
                            example =
                                result.binding.action.label + " · "
                                + result.score.formatted(.percent.precision(.fractionLength(0)))
                        } else {
                            example = String(localized: "No match. Try again.")
                        }
                    }
                }.frame(height: 182).listRowInsets(EdgeInsets())
            } header: {
                Text("Practice")
            } footer: {
                Text(
                    "Hold the terminal with two fingers, then draw with one. The dot marks where to start. Practice here without sending any keys."
                )
            }
            Section {
                ForEach(prefs.gestures) { binding in
                    Button {
                        editing = binding
                    } label: {
                        HStack {
                            StrokeSymbol(points: binding.points).frame(width: 44, height: 44)
                            Text(verbatim: binding.action.label)
                            Spacer()
                            Image(systemName: "chevron.right").font(.caption).foregroundStyle(.secondary)
                        }.contentShape(.rect)
                    }.buttonStyle(.plain)
                }.onDelete { prefs.gestures.remove(atOffsets: $0) }
                    .onMove { source, destination in prefs.gestures.move(fromOffsets: source, toOffset: destination) }
                Button("Add shape", systemImage: "plus") { editing = GestureBinding(action: .overview, points: []) }
                Button("Restore original shapes", role: .destructive) { reset = true }
            }
        }
        .sheetTitle("Drawn shortcuts")
        .confirmationDialog("Replace all shapes?", isPresented: $reset, titleVisibility: .visible) {
            Button("Restore original shapes", role: .destructive) { prefs.gestures = GestureBinding.defaults }
        }
        .sheet(item: $editing) { item in NavigationStack { GestureEditor(value: item) } }
    }
}

private struct GestureEditor: View {
    @State var value: GestureBinding
    @Environment(Preferences.self) private var prefs
    @Environment(\.theme) private var theme
    @Environment(\.dismiss) private var dismiss
    @State private var warning: String?
    var body: some View {
        Form {
            Section {
                Picker("Action", selection: $value.action) {
                    ForEach(StrokeAction.standard, id: \.self) { action in
                        Text(verbatim: action.label).tag(action)
                    }
                    ForEach(prefs.shortcuts) { action in
                        Text(verbatim: action.label).tag(StrokeAction.custom(action.id))
                    }
                }
            } footer: {
                Text("A matching shape performs the action immediately.")
            }
            Section {
                ZStack {
                    RoundedRectangle(cornerRadius: 20).fill(theme.tint.opacity(0.065))
                    if value.points.isEmpty {
                        Text("Draw a shape").foregroundStyle(.secondary)
                    } else {
                        StrokeSymbol(points: value.points).padding(12)
                    }
                    StrokePad { path in
                        guard let points = StrokeMatcher.normalize(path) else {
                            warning = String(localized: "Draw a larger shape in one stroke.")
                            return
                        }
                        let others = prefs.gestures.filter { $0.id != value.id }
                        if let match = StrokeMatcher.match(path, against: others), match.score > 0.91 {
                            warning = String(localized: "Too close to \(match.binding.action.label).")
                            value.points = []
                        } else {
                            warning = nil
                            value.points = points
                        }
                    }
                }.frame(height: 242).listRowInsets(EdgeInsets())
            } footer: {
                if let warning { Text(verbatim: warning).foregroundStyle(StatusInk.waiting.color) }
            }
        }
        .navigationTitle("Drawn shortcuts").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
            ToolbarItem(placement: .confirmationAction) {
                Button("Save") {
                    if let index = prefs.gestures.firstIndex(where: { $0.id == value.id }) {
                        prefs.gestures[index] = value
                    } else {
                        prefs.gestures.append(value)
                    }
                    dismiss()
                }.disabled(value.points.isEmpty || warning != nil)
            }
        }
    }
}
