import MoonshipBridge
import SwiftUI

struct DesktopReportView: View {
    let report: ChromiumDetail
    let server: String
    let choose: (ChromiumAction) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var target: ChromiumNode?
    @State private var editing: ChromiumNode?
    @State private var query = ""

    private var filtered: [ChromiumNode] {
        if query.isEmpty { return report.nodes }
        return report.nodes.filter {
            $0.name.localizedCaseInsensitiveContains(query) || $0.role.localizedCaseInsensitiveContains(query)
        }
    }

    var body: some View {
        Group {
            if !report.nodes.isEmpty {
                let nodes = filtered
                List {
                    if nodes.isEmpty {
                        EmptySearch("No matching page elements", text: $query, id: "desktop-elements")
                            .listRowBackground(Color.clear)
                    }
                    ForEach(nodes) { node in
                        if node.actionable || node.field != nil {
                            Button {
                                if node.field != nil { editing = node } else { target = node }
                            } label: {
                                HStack {
                                    label(node)
                                    Spacer()
                                    Image(systemName: node.field == nil ? "hand.tap" : "square.and.pencil")
                                        .foregroundStyle(Color.accentColor).accessibilityHidden(true)
                                }.contentShape(.rect)
                            }.buttonStyle(.plain)
                                .accessibilityHint(
                                    node.field == nil ? Text("Click or hover") : Text("Edit on computer")
                                )
                                .accessibilityIdentifier("desktop-node-" + node.id)
                        } else {
                            label(node)
                        }
                    }
                }
                .listFilter("Search page elements", text: $query, id: "desktop-elements")
                .scrollDismissesKeyboard(.immediately)
            } else if !report.text.isEmpty {
                ScrollView {
                    Text(verbatim: report.text)
                        .font(.system(.footnote, design: .monospaced)).textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading).padding()
                }
            } else {
                ContentUnavailableView("No results", systemImage: "magnifyingglass")
            }
        }
        .sheetTitle(LocalizedStringKey(report.title))
        .navigationDestination(item: $editing) { node in
            DesktopFieldEditor(node: node, server: server) { action in
                dismiss()
                choose(action)
            }
        }
        .alert(
            "Control this element on the computer?",
            isPresented: Binding(
                get: { target != nil },
                set: { if !$0 { target = nil } }), presenting: target
        ) { node in
            Button("Click") {
                dismiss()
                choose(.click(node))
            }
            Button("Hover") {
                dismiss()
                choose(.hover(node))
            }
            Button("Cancel", role: .cancel) {}
        } message: { node in
            Text(
                verbatim: [server, node.name.isEmpty ? node.role : node.name, node.status].compactMap { $0 }.joined(
                    separator: "\n"))
        }
    }

    private func label(_ node: ChromiumNode) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(verbatim: node.role + "  ·  " + node.id)
                .font(.system(.caption, design: .monospaced)).foregroundStyle(.secondary)
            if !node.name.isEmpty { Text(verbatim: node.name).lineLimit(5) }
            if let status = node.status {
                Text(verbatim: status).font(.footnote.weight(.medium)).foregroundStyle(.secondary)
            }
        }.padding(.vertical, 3)
    }
}

extension ChromiumNode {
    fileprivate var status: String? {
        if disabled == .on { return String(localized: "Disabled") }
        if readonly == .on { return String(localized: "Read only") }
        if let state = checked ?? pressed {
            switch state {
            case .on: return String(localized: "On")
            case .off: return String(localized: "Off")
            case .mixed: return String(localized: "Partially selected")
            }
        }
        if selected == .on { return String(localized: "Selected") }
        if let expanded { return expanded == .on ? String(localized: "Expanded") : String(localized: "Collapsed") }
        return nil
    }
}

private struct DesktopFieldEditor: View {
    let node: ChromiumNode
    let server: String
    let send: (ChromiumAction) -> Void
    @State private var value = ""
    @State private var confirm = false
    @FocusState private var focused: Bool
    private var menu: Bool { node.field == .option }
    private var action: LocalizedStringKey {
        menu ? "Choose option" : (value.isEmpty ? "Clear field" : "Replace text")
    }

    var body: some View {
        Form {
            Section {
                Label {
                    VStack(alignment: .leading, spacing: 5) {
                        Text(verbatim: node.name).fontWeight(.medium)
                        Text(verbatim: server + "  ·  " + node.id)
                            .font(.caption.monospaced()).foregroundStyle(.secondary)
                    }
                } icon: {
                    Image(systemName: menu ? "list.bullet" : "text.cursor")
                }
            }
            Section {
                TextField(menu ? "Option value" : "New text", text: $value)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .focused($focused)
                    .submitLabel(.done)
                    .onSubmit { focused = false }
                    .accessibilityIdentifier("desktop-field-value")
            } footer: {
                VStack(alignment: .leading, spacing: 9) {
                    if menu { Text("Use the option’s HTML value, which can differ from its label.") }
                    if !value.isEmpty && !node.accepts(value) {
                        Text("Enter one line up to 2,048 bytes without control characters.")
                            .foregroundStyle(StatusInk.error.color)
                    }
                    Text("The site can read changes immediately. Keep passwords and private keys out of this field.")
                }
            }
            Button {
                focused = false
                confirm = true
            } label: {
                Text(action).bold().frame(maxWidth: .infinity)
            }
            .prominentAction().controlSize(.large)
            .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
            .disabled(!node.accepts(value))
            .accessibilityIdentifier("desktop-field-review")
        }
        .navigationTitle("Edit on computer")
        .navigationBarTitleDisplayMode(.inline)
        .privacySensitive()
        .onAppear { focused = true }
        .alert("Update the field on the computer?", isPresented: $confirm) {
            Button(action, role: value.isEmpty ? .destructive : nil) {
                guard node.accepts(value) else { return }
                send(.replace(node, value))
                value = ""
            }
            .accessibilityIdentifier("desktop-field-confirm")
            Button("Cancel", role: .cancel) {}
        } message: {
            Text(verbatim: [server, node.name, value].filter { !$0.isEmpty }.joined(separator: "\n"))
        }
    }
}

/// Zoom and pan the received image locally. No gesture on this surface
/// is forwarded to Chromium. Actions target explicit elements instead.
struct ZoomPicture: UIViewRepresentable {
    let image: UIImage
    var continuous = false
    var tapped: (() -> Void)?
    func makeUIView(context: Context) -> ZoomView { ZoomView() }
    func updateUIView(_ view: ZoomView, context: Context) {
        view.tapped = tapped
        if view.photo.image !== image {
            if !continuous || view.photo.image?.size != image.size { view.displaySize = .zero }
            view.photo.image = image
            view.setNeedsLayout()
        }
    }
    final class ZoomView: UIScrollView, UIScrollViewDelegate {
        let photo = UIImageView()
        var displaySize = CGSize.zero
        private var centerInPhoto = CGPoint.zero
        var tapped: (() -> Void)?

        init() {
            super.init(frame: .zero)
            isAccessibilityElement = true
            accessibilityTraits = .image
            delegate = self
            showsVerticalScrollIndicator = false
            showsHorizontalScrollIndicator = false
            contentInsetAdjustmentBehavior = .never
            addSubview(photo)
            let tap = UITapGestureRecognizer(target: self, action: #selector(toggle(_:)))
            tap.numberOfTapsRequired = 2
            addGestureRecognizer(tap)
            let single = UITapGestureRecognizer(target: self, action: #selector(tappedPhoto(_:)))
            single.require(toFail: tap)
            addGestureRecognizer(single)
        }
        required init?(coder: NSCoder) { nil }

        override func layoutSubviews() {
            super.layoutSubviews()
            guard let size = photo.image?.size, bounds.width > 0, bounds.height > 0, size.width > 0, size.height > 0
            else { return }
            if displaySize != bounds.size {
                let restore = displaySize != .zero && zoomScale > minimumZoomScale + 0.01
                let focus = centerInPhoto
                let scale = restore ? zoomScale / minimumZoomScale : 1
                displaySize = bounds.size
                minimumZoomScale = 1
                maximumZoomScale = 1
                zoomScale = 1
                photo.frame = .init(origin: .zero, size: size)
                contentSize = size
                let fit = min(bounds.width / size.width, bounds.height / size.height)
                maximumZoomScale = max(4, fit * 4)
                minimumZoomScale = fit
                zoomScale = min(maximumZoomScale, fit * scale)
                if restore {
                    centerPhoto()
                    let target = photo.convert(focus, to: self)
                    contentOffset = CGPoint(
                        x: max(0, min(contentSize.width - bounds.width, target.x - bounds.width / 2)),
                        y: max(0, min(contentSize.height - bounds.height, target.y - bounds.height / 2)))
                } else {
                    contentOffset = .zero
                }
            }
            centerPhoto()
            centerInPhoto = photo.convert(CGPoint(x: bounds.midX, y: bounds.midY), from: self)
        }

        override var accessibilityFrame: CGRect {
            get { previewAccessibilityFrame(of: photo) ?? super.accessibilityFrame }
            set { super.accessibilityFrame = newValue }
        }

        override func accessibilityActivate() -> Bool {
            guard let tapped else { return super.accessibilityActivate() }
            tapped()
            return true
        }

        private func centerPhoto() {
            photo.center = CGPoint(
                x: max(bounds.width, contentSize.width) / 2,
                y: max(bounds.height, contentSize.height) / 2)
        }
        func viewForZooming(in scrollView: UIScrollView) -> UIView? { photo }
        func scrollViewDidZoom(_ scrollView: UIScrollView) { centerPhoto() }
        @objc private func tappedPhoto(_ sender: UITapGestureRecognizer) {
            guard photo.bounds.contains(sender.location(in: photo)) else { return }
            tapped?()
        }

        @objc private func toggle(_ sender: UITapGestureRecognizer) {
            if zoomScale > minimumZoomScale + 0.01 {
                setZoomScale(minimumZoomScale, animated: true)
            } else {
                let point = sender.location(in: photo)
                let factor = min(maximumZoomScale, 2.25 * minimumZoomScale)
                let w = bounds.width / factor
                let h = bounds.height / factor
                zoom(to: CGRect(x: point.x - w / 2, y: point.y - h / 2, width: w, height: h), animated: true)
            }
        }
    }
}
