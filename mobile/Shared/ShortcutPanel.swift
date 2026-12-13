import SwiftUI

/// A launcher needs no app group, credentials, network or refresh timer.
struct ShortcutPanel: View {
    let wide: Bool
    let fullColor: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: wide ? 10 : 7) {
            HStack(spacing: 5) {
                if fullColor { MoonMark().frame(width: wide ? 36 : 27) } else { Image(systemName: "moon.stars.fill") }
                Text("Moonship").font(.system(.headline, design: .rounded, weight: .bold))
                    .lineLimit(1).minimumScaleFactor(0.75)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if wide {
                HStack(spacing: 8) {
                    ForEach(LaunchScreen.allCases, id: \.rawValue) { item in
                        shortcut(item, iconOnly: false)
                    }
                }
            } else {
                shortcut(.terminals, iconOnly: false)
                HStack(spacing: 7) {
                    shortcut(.activity, iconOnly: true)
                    shortcut(.commands, iconOnly: true)
                }
            }
        }
        .foregroundStyle(fullColor ? Color.white : .primary)
        .dynamicTypeSize(...DynamicTypeSize.xxLarge)
    }

    @ViewBuilder private func shortcut(_ item: LaunchScreen, iconOnly: Bool) -> some View {
        if let url = item.link {
            Link(destination: url) {
                let layout = wide ? AnyLayout(VStackLayout(spacing: 5)) : AnyLayout(HStackLayout(spacing: 6))
                layout {
                    Image(systemName: item.symbol)
                        .font(.system(wide ? .title3 : .body, weight: .semibold))
                        .foregroundStyle(fullColor ? accent(item) : .primary)
                    if !iconOnly {
                        Text(item.label).font(.system(.caption, design: .rounded, weight: .semibold))
                            .lineLimit(1).minimumScaleFactor(0.7)
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(.primary.opacity(item == .terminals ? 0.16 : 0.09), in: .rect(cornerRadius: wide ? 18 : 14))
                .contentShape(.rect)
            }.buttonStyle(.plain).accessibilityLabel(item.label)
        }
    }

    private func accent(_ item: LaunchScreen) -> Color {
        switch item {
        case .terminals: Color(rgb: 0xd6dcff)
        case .activity: Color(rgb: 0x74efd0)
        case .commands: Color(rgb: 0xffcf89)
        }
    }

    static var backdrop: some View {
        LinearGradient(
            colors: [Color(rgb: 0x272f63), Color(rgb: 0x15192e), Color(rgb: 0x0e1020)],
            startPoint: .topLeading, endPoint: .bottomTrailing)
    }
}
