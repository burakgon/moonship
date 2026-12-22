import SwiftUI

/// The kinds of keys that the row over the keyboard can show.
enum KeyGroup: String, Hashable, CaseIterable, Identifiable {
    case common, navigation, control, characters, functions
    var id: Self { self }

    var title: LocalizedStringKey {
        switch self {
        case .common: "Essentials"
        case .navigation: "Navigation"
        case .control: "Control Keys"
        case .characters: "Characters"
        case .functions: "Function Keys"
        }
    }

    var keys: [StripKey] {
        switch self {
        case .common: StripKey.common
        case .navigation: StripKey.navigation
        case .control: StripKey.controls
        case .characters: StripKey.characters
        case .functions: StripKey.functions
        }
    }
}

extension KeyBarLayout {
    /// A line of the row's page: a key, or the hinge of a Duo, which parts the
    /// keys at its left from those at its right.
    enum Line: Hashable, Identifiable {
        case key(StripKey)
        case hinge

        var key: StripKey? { if case .key(let key) = self { key } else { nil } }
        var id: String { key?.id ?? "hinge" }
    }

    /// The row as its page lists it. A row that nothing parts has no hinge in it.
    func lines(parted: Bool) -> [Line] {
        keys(leftSide: true).map(Line.key) + (parted ? [.hinge] : []) + keys(leftSide: false).map(Line.key)
    }

    /// Every key of the row, in order.
    var keys: [StripKey] { lines(parted: false).compactMap(\.key) }
    /// There are always two, one for either side of a hinge.
    var canLose: Bool { keys.count > 2 }

    /// Moves lines of its page, as a list says it. Drawn past the hinge a key
    /// changes its side; in a row that nothing parts each side keeps as many
    /// as it had.
    mutating func move(_ places: IndexSet, to place: Int, parted: Bool) {
        var lines = lines(parted: parted)
        lines.move(fromOffsets: places, toOffset: place)
        let hinge = lines.firstIndex(of: .hinge) ?? keys(leftSide: true).count
        arrange(left: lines[..<hinge].compactMap(\.key), right: lines[hinge...].compactMap(\.key))
    }

    /// Takes a key out of the row.
    mutating func remove(_ key: StripKey) {
        guard canLose else { return }
        arrange(
            left: keys(leftSide: true).filter { $0 != key }, right: keys(leftSide: false).filter { $0 != key })
    }

    /// Puts a key into the row, at its end, or takes it out.
    mutating func turn(_ key: StripKey) {
        if keys.contains(key) { remove(key) } else { toggle(key, leftSide: false) }
    }
}

/// The row of keys over the keyboard: the row itself, which keys are in it
/// and in what order, those that can be added, and how it answers a finger.
struct KeyBarPage: View {
    @Environment(Preferences.self) private var preferences
    @Environment(\.morePages) private var pages
    /// The system's own column stands at the side of a Duo, whose hinge parts the row.
    @Environment(\.toolbarVerticalEdge) private var column
    @State private var resets = false

    var body: some View {
        @Bindable var prefs = preferences
        List {
            Section {
                KeyBarSample().listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
            }
            Section {
                lines
            } header: {
                CardTitle(column != nil ? "Left of the hinge" : "On the bar")
            }
            Section {
                ForEach(KeyGroup.allCases) { group($0) }
            } header: {
                CardTitle("Add keys")
            }
            Section {
                Toggle("Symbols Instead of Names", isOn: $prefs.keyBar.symbols)
                    .accessibilityIdentifier("bar-symbols")
                Toggle("Keep Keyboard Between Terminals", isOn: $prefs.keyBar.keepKeyboard)
                    .accessibilityIdentifier("bar-keep-keyboard")
                Toggle("Open Keyboard by Hand", isOn: $prefs.keyBar.manual)
                    .accessibilityIdentifier("bar-manual")
                Toggle("Haptic Keys", isOn: $prefs.haptics).accessibilityIdentifier("bar-haptics")
            }
            .toggleStyle(GreenSwitch())
            Section {
                time("Delay Before Repeating", $prefs.keyBar.delay, in: 150...800, step: 50, id: "bar-delay")
                time("Left and Right", $prefs.keyBar.horizontal, in: 30...220, step: 10, id: "bar-across")
                time("Up and Down", $prefs.keyBar.vertical, in: 30...220, step: 10, id: "bar-along")
            } header: {
                CardTitle("Arrow key and held keys")
            }
            Section { reset }
        }
        .environment(\.editMode, .constant(.active))
        .accessibilityIdentifier("key-bar-page")
        .navigationTitle("Key Bar").navigationBarTitleDisplayMode(.inline)
    }

    /// The keys, each drawn by its grip to its place. One list holds both
    /// sides, so that a key can be drawn past the hinge; it looks like two.
    private var lines: some View {
        let layout = preferences.keyBar
        let parted = column != nil
        let lines = layout.lines(parted: parted)
        let hinge = lines.firstIndex(of: .hinge)
        return ForEach(Array(lines.enumerated()), id: \.element.id) { at, line in
            if let key = line.key {
                KeyLine(key: key, symbols: layout.symbols)
                    .accessibilityIdentifier("bar-key-" + key.id)
                    .modifier(CardEnd(before: at + 1 == hinge, after: at - 1 == hinge))
                    .deleteDisabled(!layout.canLose)
            } else {
                CardTitle("Right of the hinge").font(.headline)
                    .accessibilityAddTraits(.isHeader)
                    .listRowInsets(EdgeInsets(top: 28, leading: 20, bottom: 10, trailing: 20))
                    .listRowBackground(Color.clear).listRowSeparator(.hidden)
                    .moveDisabled(true).deleteDisabled(true)
            }
        }
        .onMove { preferences.keyBar.move($0, to: $1, parted: parted) }
        .onDelete { places in for key in places.compactMap({ lines[$0].key }) { preferences.keyBar.remove(key) } }
    }

    private func group(_ group: KeyGroup) -> some View {
        let all = group.keys
        let used = Set(preferences.keyBar.keys).intersection(all).count
        return Button {
            pages?.open(.keyGroup(group))
        } label: {
            WayRow(name: group.title) {
                Text(verbatim: "\(used) / \(all.count)").foregroundStyle(Ink.secondary).monospacedDigit()
            }
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("bar-group-" + group.rawValue)
    }

    private func time(
        _ name: LocalizedStringKey, _ value: Binding<Int>, in range: ClosedRange<Int>, step: Int, id: String
    ) -> some View {
        Stepper(value: value, in: range, step: step) {
            LabeledContent(name) {
                Text("\(value.wrappedValue) ms").monospacedDigit().foregroundStyle(Ink.secondary)
            }
        }
        .labeledContentStyle(.automatic)
        .accessibilityIdentifier(id)
    }

    private var reset: some View {
        let (now, first) = (preferences.keyBar, KeyBarLayout.standard)
        return Button("Reset Keys…", role: .destructive) { resets = true }
            .disabled(now.lines(parted: true) == first.lines(parted: true))
            .accessibilityIdentifier("bar-reset")
            .askBeside(Text("Put the keys back in their first order?"), isPresented: $resets) {
                Button("Reset Keys", role: .destructive) { preferences.keyBar.restoreKeys() }
                    .accessibilityIdentifier("bar-reset-now")
            }
    }
}

/// One kind of key: each is in the row or not, by its mark.
struct KeyGroupPage: View {
    let group: KeyGroup
    @Environment(Preferences.self) private var preferences

    var body: some View {
        let layout = preferences.keyBar
        let used = Set(layout.keys)
        List {
            ForEach(group.keys) { key in
                let on = used.contains(key)
                Button {
                    preferences.keyBar.turn(key)
                } label: {
                    HStack(spacing: 12) {
                        KeyLine(key: key, symbols: layout.symbols)
                        Spacer(minLength: Measure.gap)
                        if on { Image(systemName: "checkmark").fontWeight(.semibold).foregroundStyle(Brand.blue) }
                    }
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .disabled(on && !layout.canLose)
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(Text(verbatim: key.name))
                .accessibilityAddTraits(on ? [.isButton, .isSelected] : .isButton)
                .accessibilityIdentifier("bar-add-" + key.id)
            }
        }
        .accessibilityIdentifier("key-group-page")
        .navigationTitle(group.title).navigationBarTitleDisplayMode(.inline)
    }
}

/// The ground of a key's row that stands next to the hinge: there one card
/// of the list ends and the next begins.
private struct CardEnd: ViewModifier {
    let before: Bool
    let after: Bool
    /// The corner of the system's own cards.
    private static let corner: CGFloat = 26

    func body(content: Content) -> some View {
        if before || after {
            let (top, bottom) = (after ? Self.corner : 0, before ? Self.corner : 0)
            content
                .listRowBackground(
                    UnevenRoundedRectangle(
                        topLeadingRadius: top, bottomLeadingRadius: bottom, bottomTrailingRadius: bottom,
                        topTrailingRadius: top, style: .circular
                    )
                    .fill(Color(uiColor: .secondarySystemGroupedBackground))
                )
                .listRowSeparator(.hidden, edges: before && after ? .all : before ? .bottom : .top)
        } else {
            content
        }
    }
}

/// A key as the row shows it, and its name where that is another word.
private struct KeyLine: View {
    let key: StripKey
    let symbols: Bool
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        let named = key.icon(symbols: symbols) == nil && key.cap(symbols: symbols) == key.name
        // At the largest sizes the name has the row's whole width, under the key.
        let layout =
            type.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2)) : AnyLayout(HStackLayout(spacing: 12))
        layout {
            StripKeyLabel(key: key, symbols: symbols)
                .frame(minWidth: type.isAccessibilitySize ? nil : 52, alignment: .leading)
            if !named { Text(verbatim: key.name).foregroundStyle(Ink.secondary) }
        }
        // A line begins under the key, be that a word or a sign.
        .alignmentGuide(.listRowSeparatorLeading) { $0[.leading] }
        .accessibilityElement(children: .ignore).accessibilityLabel(Text(verbatim: key.name))
    }
}

/// The row as the Terminal has it now, made of the row's own parts: Add, the
/// keys, which scroll, and the two that never leave it.
private struct KeyBarSample: View {
    @Environment(Preferences.self) private var preferences

    var body: some View {
        let layout = preferences.keyBar
        let keys = layout.keys
        HStack(spacing: Measure.gap) {
            sign("plus").frame(width: Measure.target).glassEffect(.regular, in: .circle)
            ScrollViewReader { scroll in
                KeyCapsule { width in
                    ForEach(keys) { key in
                        Button {
                        } label: {
                            StripKeyLabel(key: key, symbols: layout.symbols)
                        }
                        .buttonStyle(StripKeyStyle(width: width)).id(key.id)
                    }
                }
                .onChange(of: layout) { before, now in
                    if let key = now.reveal(after: before) { withAnimation { scroll.scrollTo(key) } }
                }
            }
            HStack(spacing: 0) {
                sign("dpad").frame(width: Measure.target + 4)
                sign("keyboard").frame(width: Measure.target + 4)
            }
            .padding(.horizontal, 4)
            .glassEffect(.regular, in: .capsule)
        }
        .frame(height: Measure.target)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Key order")
        .accessibilityValue(Text(verbatim: keys.map(\.name).joined(separator: ", ")))
        .accessibilityIdentifier("bar-sample")
    }

    private func sign(_ symbol: String) -> some View {
        Image(systemName: symbol).font(.body).imageScale(.large).dynamicTypeSize(...DynamicTypeSize.xxxLarge)
            .frame(height: Measure.target)
    }
}
