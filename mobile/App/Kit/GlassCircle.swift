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
    @ViewBuilder let items: Items

    init(_ name: Text, systemImage symbol: String, @ViewBuilder items: () -> Items) {
        self.name = name
        self.symbol = symbol
        self.items = items()
    }

    init(_ name: LocalizedStringKey, systemImage symbol: String, @ViewBuilder items: () -> Items) {
        self.init(Text(name), systemImage: symbol, items: items)
    }

    var body: some View {
        Menu { items } label: { GlassCircleFace(symbol: symbol) }
            .buttonStyle(.plain)
            .accessibilityLabel(name)
    }
}

/// What both circles draw: the symbol at the body's size on interactive glass.
private struct GlassCircleFace: View {
    let symbol: String

    var body: some View {
        Image(systemName: symbol).font(.body).imageScale(.large)
            // The circle keeps its size: past xxxLarge the sign would stand out of it.
            .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
            .frame(width: Measure.target, height: Measure.target)
            .contentShape(.circle)
            .glassEffect(.regular.interactive(), in: .circle)
    }
}
