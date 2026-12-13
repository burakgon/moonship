import MoonshipBridge
import SwiftUI

struct FloatingPicker: View {
    let host: Computer
    @Environment(\.dismiss) private var dismiss
    @Environment(\.theme) private var theme
    @State private var filter = ""
    private var others: [Terminal] {
        host.layout.ordered.compactMap { id in
            guard let item = host.terminals[id], host.selected != id else { return nil }
            let facts = item.facts
            guard
                filter.isEmpty
                    || [facts.displayName, facts.app, facts.folder, "#" + String(id)]
                        .contains(where: { $0.localizedStandardContains(filter) })
            else { return nil }
            return item
        }
    }
    var body: some View {
        let options = others
        List {
            if host.floating != nil {
                Button("Stop floating", systemImage: "pip.exit") {
                    host.stopFloating()
                    dismiss()
                }.accessibilityIdentifier("remove-floating")
            }
            Section {
                if options.isEmpty {
                    if filter.isEmpty {
                        ContentUnavailableView(
                            "Open another terminal", systemImage: "rectangle.stack",
                            description: Text("Choose a second terminal on this computer to keep it in view."))
                    } else {
                        EmptySearch("No matching terminals", text: $filter, id: "floating")
                    }
                }
                ForEach(options, id: \.id) { item in
                    let f = item.facts
                    Button {
                        guard host.terminals[item.id] === item else { return }
                        host.floatTerminal(item)
                        dismiss()
                    } label: {
                        HStack(spacing: 12) {
                            Image(systemName: f.glyph).foregroundStyle(f.status.isEmpty ? theme.tint : f.accent)
                                .frame(width: 36, height: 36).background(
                                    .primary.opacity(0.06), in: .rect(cornerRadius: 10))
                            VStack(alignment: .leading, spacing: 2) {
                                Text(verbatim: f.displayName).font(.headline).lineLimit(2)
                                Text(verbatim: f.statusLine(includeApp: true)).font(.caption).foregroundStyle(
                                    .secondary
                                ).lineLimit(2)
                            }
                            Spacer()
                            Image(systemName: host.floating === item ? "checkmark" : "pip.enter")
                                .foregroundStyle(theme.tint)
                        }.frame(minHeight: 46).contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .disabled(!host.canInteract)
                    .accessibilityIdentifier("float-\(item.id)")
                }
            } header: {
                Text(verbatim: host.profile.name)
            } footer: {
                Text(
                    "Drag the title to move the preview. Tap its contents to swap terminals. The preview sends no keystrokes or size changes."
                )
            }
        }.sheetTitle("Floating terminal")
            .listFilter("Name, agent or folder", text: $filter, id: "floating")
            .scrollDismissesKeyboard(.immediately)
    }
}

struct FloatingOverlay: View {
    let host: Computer
    let item: Terminal
    @Environment(Preferences.self) private var preferences
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @GestureState private var drag = CGSize.zero

    var body: some View {
        GeometryReader { proxy in
            let size = proxy.size
            let fold = DisplayDivision.active(in: proxy, minimum: CGSize(width: 1, height: 1))
            let layout = FloatingFrame(
                position: host.floatingPosition, minimized: host.minimized, size: size, division: fold)
            let frame = layout.frame
            let small = host.minimized || layout.compact
            let radius: CGFloat = small ? 24 : 18
            VStack(spacing: 0) {
                HStack(spacing: 0) {
                    title(narrow: frame.width < 166)
                        .gesture(move(frame: frame, size: size, fold: fold))
                    if !layout.compact {
                        Button {
                            host.minimized.toggle()
                            host.reconcile()
                        } label: {
                            Image(systemName: small ? "arrow.up.backward.and.arrow.down.forward" : "minus")
                                .frame(width: 44, height: 44).contentShape(.rect)
                        }.accessibilityLabel(small ? "Expand preview" : "Minimize preview")
                            .accessibilityIdentifier("minimize-floating")
                    }
                    Button {
                        host.stopFloating()
                    } label: {
                        Image(systemName: "xmark").frame(width: 44, height: 44).contentShape(.rect)
                    }.accessibilityLabel("Stop floating")
                        .accessibilityIdentifier("stop-floating")
                }
                .font(.subheadline.weight(.semibold))
                .frame(height: small ? frame.height : 44)
                .background(.primary.opacity(0.046))
                if !small {
                    Button {
                        host.exchangeFloating(item)
                    } label: {
                        liveGrid
                            .padding(.horizontal, 10).padding(.vertical, 6)
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                            .contentShape(.rect)
                            .overlay(alignment: .bottomTrailing) {
                                Image(systemName: "arrow.left.arrow.right").font(.caption.weight(.medium))
                                    .foregroundStyle(theme.tint)
                                    .padding(7).background(.regularMaterial, in: .circle).padding(7)
                            }
                    }
                    .disabled(!host.canInteract)
                    .accessibilityLabel("Swap terminals")
                    .accessibilityValue(Text(verbatim: item.facts.displayName))
                    .accessibilityIdentifier("swap-floating")
                }
            }
            .buttonStyle(.plain)
            .frame(width: frame.width, height: frame.height)
            .background(theme.sheet)
            .clipShape(.rect(cornerRadius: radius))
            .overlay {
                RoundedRectangle(cornerRadius: radius).strokeBorder(theme.tint.opacity(0.44)).allowsHitTesting(false)
            }
            .shadow(color: .black.opacity(0.32), radius: 15, y: 6)
            .offset(x: frame.minX + drag.width, y: frame.minY + drag.height)
            .animation(reduceMotion ? nil : .snappy(duration: 0.22), value: host.floatingPosition)
            .opacity(frame.width < 90 || frame.height < 40 ? 0 : 1)
            .onChange(of: layout.compact, initial: true) { _, compact in
                guard host.floating === item, host.previewTooSmall != compact else { return }
                host.previewTooSmall = compact
                host.reconcile()
            }
        }
    }

    private func title(narrow: Bool) -> some View {
        HStack(spacing: 7) {
            StatusDot(color: host.canInteract && !item.facts.status.isEmpty ? item.facts.accent : host.statusColor)
            if !narrow {
                Text(verbatim: item.facts.displayName).lineLimit(1).truncationMode(.middle)
                    .font(.footnote.weight(.semibold))
            } else {
                Image(systemName: "pip")
            }
        }
        .padding(.leading, narrow ? 5 : 12)
        .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
        .contentShape(.rect)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: item.facts.displayName))
        .accessibilityIdentifier("floating-title")
        .accessibilityHint("Drag the title to move the preview")
        .accessibilityAction(named: "Move left") { host.floatingPosition.left = true }
        .accessibilityAction(named: "Move right") { host.floatingPosition.left = false }
        .accessibilityAction(named: "Move up") { host.floatingPosition.top = true }
        .accessibilityAction(named: "Move down") { host.floatingPosition.top = false }
        .accessibilityAction(named: "Swap terminals") { host.exchangeFloating(item) }
        .onTapGesture {
            if host.previewTooSmall {
                host.exchangeFloating(item)
            } else if host.minimized {
                host.minimized = false
                host.reconcile()
            }
        }
    }

    @ViewBuilder private var liveGrid: some View {
        // Observe readiness before consulting the unobserved frame cache.
        if item.ready || !host.online || item.facts.exitStatus != nil, let live = item.live {
            if Int(live.columns) * Int(live.rows) <= 24_000 {
                TerminalMiniature(terminal: item, theme: theme, type: preferences.type, followsLive: true)
                    .allowsHitTesting(false)
            } else {
                Text("Open to view this large terminal").font(.footnote)
            }
        } else if !host.online || item.shellIssue != nil || item.facts.exitStatus != nil {
            Text(verbatim: item.facts.statusLine(includeApp: true)).font(.footnote)
        } else {
            ProgressView()
        }
    }

    private func move(frame: CGRect, size: CGSize, fold: DisplayDivision?) -> some Gesture {
        DragGesture(minimumDistance: 5, coordinateSpace: .global)
            .updating($drag) { value, state, _ in
                state = CGSize(
                    width: min(size.width - frame.maxX, max(-frame.minX, value.translation.width)),
                    height: min(size.height - frame.maxY, max(-frame.minY, value.translation.height)))
            }
            .onEnded { value in
                let center = CGPoint(x: frame.midX + value.translation.width, y: frame.midY + value.translation.height)
                host.floatingPosition = host.floatingPosition.moved(to: center, in: size, division: fold)
            }
    }
}
