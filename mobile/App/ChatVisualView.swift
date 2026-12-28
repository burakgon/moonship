import MoonshipBridge
import SwiftUI

extension EnvironmentValues {
    /// The computer that an answer was said on, by the name it has here.
    @Entry var chatComputer = ""
}

/// A page that an agent drew, in the place of the line that shows it: its name, and where it is seen.
struct ChatVisualBlock: View {
    let page: DrawnPage
    var said: String?
    @Environment(\.chatComputer) private var computer

    var body: some View {
        let title = ChatVisible.text(page.title)
        let place = String(localized: "See this page on \(computer).")
        VStack(alignment: .leading, spacing: 4) {
            Text(verbatim: title).chatFont(size: ChatType.line, weight: .medium)
            if !computer.isEmpty {
                Text(verbatim: place).chatFont(size: ChatType.small).foregroundStyle(Ink.secondary)
            }
        }
        .fixedSize(horizontal: false, vertical: true)
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(12)
        .background(Plane.raised, in: .rect(cornerRadius: 12))
        .accessibilityElement(children: .combine)
        .modifier(SaidBy(name: said, words: computer.isEmpty ? title : title + ", " + place))
        .accessibilityIdentifier("chat-page")
    }
}
