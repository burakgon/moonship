import MoonshipBridge
import SwiftUI

extension Browser.Dock {
    var label: LocalizedStringKey {
        switch self {
        case .right: "Dock right"
        case .left: "Dock left"
        case .top: "Dock above"
        case .bottom: "Dock below"
        }
    }
    var symbol: String {
        switch self {
        case .right: "rectangle.righthalf.inset.filled"
        case .left: "rectangle.lefthalf.inset.filled"
        case .top: "rectangle.tophalf.inset.filled"
        case .bottom: "rectangle.bottomhalf.inset.filled"
        }
    }
}

struct BrowserRow: View {
    let page: Page
    let host: Computer
    let terminal: TerminalID
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme

    var body: some View {
        Button {
            fleet.showPage(page, in: host, terminal: terminal)
        } label: {
            HStack(spacing: 10) {
                Image(systemName: "globe").foregroundStyle(theme.tint)
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: page.label).font(.subheadline.weight(.medium)).lineLimit(1)
                    Text(verbatim: "#" + String(terminal) + " · " + (page.displayURL?.host ?? ""))
                        .lineLimit(1).font(.caption).foregroundStyle(theme.muted)
                }
                Spacer(minLength: 2)
                if page.recorder.started != nil {
                    Image(systemName: "record.circle.fill").foregroundStyle(StatusInk.error.color).accessibilityLabel(
                        "Recording")
                } else {
                    Image(systemName: "arrow.up.right").font(.caption).foregroundStyle(theme.muted)
                }
            }
            .padding(.vertical, 6).padding(.horizontal, 10)
            .frame(maxWidth: .infinity, minHeight: 44)
            .background(theme.tint.opacity(0.055), in: .rect(cornerRadius: 13))
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("browser-row-\(terminal)")
    }
}
