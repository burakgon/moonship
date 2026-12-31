import SwiftUI

/// A round control of the system's glass, one touch target wide: the
/// Chat/Terminal switch left of the field on an iPhone, Exit Full Screen.
/// It shows only a symbol, so it always carries the name VoiceOver says.
struct GlassCircle: View {
    let name: Text
    let symbol: String
    let action: () -> Void

    init(_ name: Text, systemImage symbol: String, action: @escaping () -> Void) {
        self.name = name
        self.symbol = symbol
        self.action = action
    }

    init(_ name: LocalizedStringKey, systemImage symbol: String, action: @escaping () -> Void) {
        self.init(Text(name), systemImage: symbol, action: action)
    }

    var body: some View {
        Button(action: action) { GlassCircleFace(symbol: symbol) }
            .buttonStyle(.plain)
            .accessibilityLabel(name)
    }
}

/// The same circle opening a menu, as the Add control does.
struct GlassCircleMenu<Items: View>: View {
    let name: Text
    let symbol: String
    /// What was chosen from it is under way: its sign turns meanwhile.
    var busy = false
    @ViewBuilder let items: Items

    init(_ name: Text, systemImage symbol: String, busy: Bool = false, @ViewBuilder items: () -> Items) {
        self.name = name
        self.symbol = symbol
        self.busy = busy
        self.items = items()
    }

    init(
        _ name: LocalizedStringKey, systemImage symbol: String, busy: Bool = false,
        @ViewBuilder items: () -> Items
    ) {
        self.init(Text(name), systemImage: symbol, busy: busy, items: items)
    }

    var body: some View {
        Menu { items } label: { GlassCircleFace(symbol: symbol, busy: busy) }
            .buttonStyle(.plain)
            .accessibilityLabel(name)
    }
}

/// What both circles draw: the symbol at the body's size on interactive glass.
private struct GlassCircleFace: View {
    let symbol: String
    var busy = false
    @Environment(\.overPicture) private var over

    var body: some View {
        Image(systemName: symbol).font(.body).imageScale(.large)
            .opacity(busy ? 0 : 1)
            .overlay { if busy { ProgressView().controlSize(.small) } }
            // The circle keeps its size: past xxxLarge the sign would stand out of it.
            .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
            .frame(width: Measure.target, height: Measure.target)
            .contentShape(.circle)
            .glassEffect((over ? Glass.regular.tint(.black.opacity(0.55)) : .regular).interactive(), in: .circle)
    }
}
