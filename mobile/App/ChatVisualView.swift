import MoonshipBridge
import SwiftUI

extension EnvironmentValues {
    /// The computer that an answer was said on, by the name it has here.
    @Entry var chatComputer = ""
    /// It is laid out to know how high it is, and nobody sees it.
    @Entry var isMeasured = false
}

/// A page that an agent drew, in the place of the line that shows it: its name, a press on which shows it
/// large, and under that the page itself, as high as it is. Where it cannot be drawn, or only once the person
/// says so, a card says that.
struct ChatVisualBlock: View {
    let page: DrawnPage
    var said: String?
    @Environment(VisualPages.self) private var visuals: VisualPages?
    @Environment(\.chatComputer) private var computer
    @Environment(\.theme) private var theme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.chatWidth) private var width
    @Environment(\.chatInset) private var inset
    @Environment(\.isMeasured) private var isMeasured
    @ScaledMetric(relativeTo: .body) private var text = ChatType.text
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure

    var body: some View {
        if let visuals {
            let one = visuals.page(page.file), stand = visuals.stand(one)
            let _ = ChatDrawings.shared.note(one)
            Group {
                switch stand {
                case .drawn, .coming: drawn(one, stand, in: visuals)
                default: ChatVisualCard(page: page, stand: stand, computer: computer, said: said) { visuals.goesOn(one) }
                }
            }
            .background(ChatDrawingMark())
        } else {
            ChatVisualCard(page: page, stand: nil, computer: computer, said: said) {}
        }
    }

    private func drawn(_ one: VisualPage, _ stand: VisualPages.Stand, in visuals: VisualPages) -> some View {
        let look = VisualLook.of(theme, contrast: contrast, letters: text / ChatType.text)
        let room = ChatType.room(width, measure: measure, inset: inset)
        let title = ChatVisible.text(page.title)
        return VStack(alignment: .leading, spacing: 4) {
            Button {
                visuals.opens(page)
            } label: {
                HStack(spacing: 8) {
                    Text(verbatim: title).font(.caption.weight(.medium)).lineLimit(1).truncationMode(.middle)
                    Spacer(minLength: 0)
                    Image(systemName: "arrow.up.left.and.arrow.down.right").chatFont(size: 13.5, weight: .medium)
                        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                }
                .foregroundStyle(Ink.secondary).frame(minHeight: 44).contentShape(.rect)
            }
            .buttonStyle(.plain).padding(.vertical, -10)
            .modifier(SaidBy(name: said, words: title))
            .accessibilityHint("Open Large")
            .accessibilityIdentifier("chat-page")
            ZStack {
                if !isMeasured {
                    RoundedRectangle(cornerRadius: 10).fill(Plane.raised)
                    if stand == .coming { ChatVisualLate() } else {
                        VisualSlot(page: one, stand: stand, look: look, visuals: visuals)
                    }
                }
            }
            .frame(width: room, height: one.height(room, look))
            .clipShape(.rect(cornerRadius: 10))
            .task(id: page.file) { if !isMeasured { visuals.shows(one) } }
        }
    }
}

/// A page that an answer has as code, in the place of that: as high as it is, and sealed.
struct ChatCodePage: View {
    let text: String
    let visuals: VisualPages
    @Environment(\.theme) private var theme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.chatWidth) private var width
    @Environment(\.chatInset) private var inset
    @Environment(\.isMeasured) private var isMeasured
    @ScaledMetric(relativeTo: .body) private var letters = ChatType.text
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure

    var body: some View {
        let one = visuals.preview(text), stand = visuals.stand(one)
        let _ = ChatDrawings.shared.note(one)
        if case .why = stand {
            ChatVisualCard(page: .init(file: one.file, title: "HTML"), stand: stand, computer: "") { visuals.tryAgain(one) }
        } else {
            let look = VisualLook.of(theme, contrast: contrast, letters: letters / ChatType.text)
            let room = ChatType.room(width, measure: measure, inset: inset + 24)
            ZStack {
                if !isMeasured { VisualSlot(page: one, stand: stand, look: look, visuals: visuals) }
            }
            .frame(width: room, height: one.height(room, look))
            .clipShape(.rect(cornerRadius: 8))
            .accessibilityElement(children: .contain).accessibilityIdentifier("chat-code-page")
        }
    }
}

/// A page is on its way: that is said only where it takes more than a moment.
private struct ChatVisualLate: View {
    @State private var isLate = false

    var body: some View {
        ProgressView().controlSize(.small).opacity(isLate ? 1 : 0)
            .task {
                try? await Task.sleep(for: .milliseconds(600))
                if !Task.isCancelled { isLate = true }
            }
    }
}

/// A page that is not drawn, by its name: why that is, and what a person can do about it.
struct ChatVisualCard: View {
    let page: DrawnPage
    /// None in what shows no pages.
    let stand: VisualPages.Stand?
    let computer: String
    var said: String?
    let act: () -> Void

    var body: some View {
        let title = ChatVisible.text(page.title), words = words
        VStack(alignment: .leading, spacing: 4) {
            VStack(alignment: .leading, spacing: 4) {
                Text(verbatim: title).chatFont(size: ChatType.line, weight: .medium)
                if let words {
                    Text(verbatim: words).chatFont(size: ChatType.small).foregroundStyle(Ink.secondary)
                }
            }
            .fixedSize(horizontal: false, vertical: true)
            .accessibilityElement(children: .combine)
            .modifier(SaidBy(name: said, words: [title, words].compactMap(\.self).joined(separator: ", ")))
            .accessibilityIdentifier("chat-page")
            if let action {
                Button(action: act) {
                    Text(verbatim: action).chatFont(size: ChatType.small, weight: .semibold)
                        .frame(minHeight: 44).contentShape(.rect)
                }
                .buttonStyle(.plain).padding(.vertical, -8)
                .accessibilityIdentifier("chat-page-act")
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(12)
        .background(Plane.raised, in: .rect(cornerRadius: 12))
    }

    private var words: String? {
        switch stand {
        case .why(let why): why.words()
        case .older where !computer.isEmpty: String(localized: "Update Moonship on \(computer) to see this page.")
        case .away where !computer.isEmpty: String(localized: "This page comes once \(computer) is reached.")
        case nil where !computer.isEmpty: String(localized: "See this page on \(computer).")
        default: nil
        }
    }

    private var action: String? {
        switch stand {
        case .asks: String(localized: "Show Page")
        case .why: String(localized: "Try Again")
        default: nil
        }
    }
}
