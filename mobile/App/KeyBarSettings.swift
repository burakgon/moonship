import SwiftUI

struct KeyBarSettings: View {
    @Environment(Preferences.self) private var preferences
    @Environment(\.theme) private var theme
    @State private var left = true
    @State private var group: Group = .common
    @State private var restore = false
    @ScaledMetric(relativeTo: .body) private var width: CGFloat = 52
    private enum Group: Int, CaseIterable {
        case common, navigation, control, characters, functions
        var title: String {
            switch self {
            case .common: String(localized: "Essentials")
            case .navigation: String(localized: "Navigation")
            case .control: String(localized: "Control")
            case .characters: String(localized: "Characters")
            case .functions: String(localized: "Function keys")
            }
        }
        var items: [StripKey] {
            switch self {
            case .common: StripKey.common
            case .navigation: StripKey.navigation
            case .control: StripKey.controls
            case .characters: StripKey.characters
            case .functions: StripKey.functions
            }
        }
    }

    var body: some View {
        @Bindable var settings = preferences
        Form {
            Section {
                Picker("Key position", selection: $left) {
                    Text("Left").tag(true)
                    Text("Right").tag(false)
                }.pickerStyle(.segmented).accessibilityIdentifier("bar-side")
                preview
                NavigationLink {
                    KeyBarOrder(left: left)
                } label: {
                    Label("Reorder keys", systemImage: "arrow.up.arrow.down")
                }.accessibilityIdentifier("bar-reorder")
            } footer: {
                Text(
                    "On a folded display the two sets stay on either side of the hinge. On a single display they scroll together."
                )
            }
            Section {
                Picker("Add or remove keys", selection: $group) {
                    ForEach(Group.allCases, id: \.self) { item in
                        Text(verbatim: item.title).tag(item)
                    }
                }.accessibilityIdentifier("bar-group")
                LazyVGrid(columns: [GridItem(.adaptive(minimum: min(108, width)), spacing: 6)], spacing: 7) {
                    ForEach(group.items) { key in choice(key) }
                }
                .padding(.vertical, 8)
            } footer: {
                Text(
                    "Tap a key to add it, remove it or move it here from the other side. Keep at least one key on each side."
                )
            }
            Section {
                Toggle("Use symbols", isOn: $settings.keyBar.symbols)
                    .accessibilityIdentifier("bar-symbols")
                Toggle("Keep keyboard when switching panes", isOn: $settings.keyBar.keepKeyboard)
                Toggle("Open keyboard manually", isOn: $settings.keyBar.manual)
                Toggle("Haptic keys", isOn: $settings.haptics)
            }
            Section {
                time("Delay before repeating", value: $settings.keyBar.delay, range: 150...800)
                time("Left and right", value: $settings.keyBar.horizontal, range: 30...220)
                time("Up and down", value: $settings.keyBar.vertical, range: 30...220)
            } header: {
                Text("Arrow pad")
            } footer: {
                Text("Drag the arrow pad to repeat a direction. Shorter intervals move the cursor faster.")
            }
        }
        .sheetTitle("Key bar")
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button("Reset key layout", systemImage: "arrow.counterclockwise") { restore = true }
                    .accessibilityIdentifier("bar-reset")
                    .confirmationDialog(
                        "Reset both sides to the original keys?", isPresented: $restore, titleVisibility: .visible
                    ) {
                        Button("Reset keys", role: .destructive) { settings.keyBar.restoreKeys() }
                    }
            }
        }
    }

    private var preview: some View {
        let keys = preferences.keyBar.keys(leftSide: left)
        return ScrollViewReader { scroll in
            ScrollView(.horizontal) {
                HStack(spacing: 5) {
                    ForEach(keys) { item in
                        Text(verbatim: item.cap(symbols: preferences.keyBar.symbols))
                            .font(.system(.subheadline, design: .monospaced, weight: .medium))
                            .frame(minWidth: 44, minHeight: 41)
                            .background(.primary.opacity(0.09), in: .rect(cornerRadius: 11))
                            .id(item.id)
                    }
                }.padding(.vertical, 8)
            }.scrollIndicators(.hidden)
                .onChange(of: keys) { old, new in
                    let id = new.count > old.count && new.starts(with: old) ? new.last?.id : new.first?.id
                    if let id { scroll.scrollTo(id) }
                }
        }.accessibilityElement(children: .ignore)
            .accessibilityLabel("Key order")
            .accessibilityValue(Text(verbatim: keys.map(\.name).joined(separator: ", ")))
    }

    private func choice(_ key: StripKey) -> some View {
        let layout = preferences.keyBar
        let here = left ? layout.left : layout.right
        let there = left ? layout.right : layout.left
        let included = here.contains(key.id)
        let other = there.contains(key.id)
        return Button {
            preferences.keyBar.toggle(key, leftSide: left)
        } label: {
            Text(verbatim: key.cap(symbols: layout.symbols))
                .font(.system(.subheadline, design: .monospaced, weight: .semibold))
                .foregroundStyle(included ? theme.tint : .primary)
                .frame(maxWidth: .infinity, minHeight: 48)
                .background(
                    included ? theme.tint.opacity(0.14) : Color.primary.opacity(0.06), in: .rect(cornerRadius: 12)
                )
                .overlay(alignment: .topTrailing) {
                    if included || other {
                        Image(systemName: included ? "checkmark" : left ? "arrow.right" : "arrow.left")
                            .font(.system(size: 9, weight: .bold))
                            .foregroundStyle(included ? theme.tint : theme.muted)
                            .padding(4)
                    }
                }
                .contentShape(.rect)
        }.buttonStyle(.plain)
            .disabled(here == [key.id] || there == [key.id])
            .accessibilityIdentifier("bar-add-" + key.id)
            .accessibilityLabel(Text(verbatim: key.name))
            .accessibilityValue(included ? "On this side" : other ? "On the other side" : "Hidden")
            .accessibilityAddTraits(included ? .isSelected : [])
    }

    private func time(_ name: LocalizedStringKey, value: Binding<Int>, range: ClosedRange<Int>) -> some View {
        Stepper(value: value, in: range, step: 10) {
            LabeledContent(name, value: String(localized: "\(value.wrappedValue) ms"))
        }
    }
}

private struct KeyBarOrder: View {
    let left: Bool
    @Environment(Preferences.self) private var preferences
    var body: some View {
        List {
            ForEach(preferences.keyBar.keys(leftSide: left)) { item in
                HStack(spacing: 14) {
                    Text(verbatim: item.cap(symbols: preferences.keyBar.symbols))
                        .font(.system(.subheadline, design: .monospaced, weight: .semibold))
                        .frame(minWidth: 49, minHeight: 37)
                        .background(.primary.opacity(0.08), in: .rect(cornerRadius: 10))
                        .accessibilityHidden(true)
                    Text(verbatim: item.name)
                }
            }.onMove { source, target in
                preferences.keyBar.move(source, to: target, leftSide: left)
            }
        }.environment(\.editMode, .constant(.active))
            .navigationTitle("Reorder keys")
    }
}
