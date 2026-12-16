import MoonshipBridge
import SwiftUI

struct DeskButton: View {
    let title: LocalizedStringKey
    let symbol: String
    let id: String
    var selected = false
    var action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: 16, weight: .medium))
                .foregroundStyle(selected ? .primary : .secondary)
                .frame(width: 33, height: 33)
                .background(selected ? Color.primary.opacity(0.1) : .clear, in: .rect(cornerRadius: 8))
                .frame(width: 44, height: 44).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title)
        .accessibilityIdentifier(id)
        .accessibilityAddTraits(selected ? .isSelected : [])
        .accessibilityShowsLargeContentViewer { Label(title, systemImage: symbol) }
        .help(title)
        .hoverEffect(.highlight)
    }
}
