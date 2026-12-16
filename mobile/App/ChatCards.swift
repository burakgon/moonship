import MoonshipBridge
import SwiftUI

/// What a card asks, shown whole: control characters, line breaks and
/// bidirectional marks as what they are, never hidden.
enum ChatVisible {
    static func text(_ text: String) -> String {
        var shown = ""
        for scalar in text.unicodeScalars {
            switch scalar.value {
            case 0x0A: shown += "␊\n"
            case 0x0D: shown += "␍"
            case 0x09: shown += "␉"
            case 0x00..<0x20: shown.unicodeScalars.append(Unicode.Scalar(0x2400 + scalar.value)!)
            case 0x7F: shown += "␡"
            case 0x200B...0x200F, 0x202A...0x202E, 0x2060...0x2069, 0xFEFF, 0x061C:
                shown += String(format: "‹U+%04X›", scalar.value)
            default: shown.unicodeScalars.append(scalar)
            }
        }
        return shown
    }
}

/// Who answered: "you, on the iPhone" or the other device's name.
@MainActor enum ChatWho {
    static func name(_ by: String?) -> String? {
        guard let by else { return nil }
        let device = UIDevice.current.userInterfaceIdiom == .pad ? "iPad" : "iPhone"
        return by == UIDevice.current.name ? String(localized: "you, on the \(device)") : by
    }
}

/// An approval, over the composer: what is asked whole, Allow, the agent's
/// standing answers, Don't Allow. What is written in the composer goes
/// along as "don't, do this instead".
struct ChatApprovalCard: View {
    let item: ChatItem
    let feed: ChatFeed
    /// Taller than this, the card scrolls in itself.
    let room: CGFloat
    /// Someone was typing when it came: no press counts for 1.5 seconds.
    let typing: Bool
    @Environment(\.theme) private var theme
    @State private var position = ScrollPosition(edge: .top)
    @State private var hidden: CGFloat = 0
    @State private var seenEnd = false
    @State private var ready = false
    @State private var sending = false
    @State private var actionsHeight: CGFloat = 110
    @Environment(\.dynamicTypeSize) private var type
    @ScaledMetric(relativeTo: .body) private var line: CGFloat = 18

    private var choices: [ChatValue] { item["choices"]?.array ?? [] }

    private func send(_ choice: String, words: Bool) {
        guard ready, !sending else { return }
        sending = true
        var line: [String: Any] = ["do": "answer", "ask": item.id, "choice": choice]
        let draft = feed.draft.trimmingCharacters(in: .whitespacesAndNewlines)
        if words, !draft.isEmpty { line["words"] = draft }
        Task {
            defer { sending = false }
            do {
                try await feed.session.request(line)
                if words { feed.draft = "" }
            } catch ChatFailure.refused(let words) {
                feed.said[item.id] = words
            } catch {}
        }
    }

    private func allow(_ choice: String) {
        // Allow only once the end has been in view: a press first shows it.
        guard seenEnd || hidden <= 1 else {
            withAnimation { position.scrollTo(id: "ask-end", anchor: .bottom) }
            return
        }
        send(choice, words: false)
    }

    /// What is asked: the title, the command or file, where and why.
    private var content: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Image(systemName: "questionmark.circle.fill").foregroundStyle(Ink.waiting)
                Text(verbatim: ChatVisible.text(item["title"]?.string ?? ""))
                    .chatFont(size: 16, weight: .semibold).fixedSize(horizontal: false, vertical: true)
            }
            if let code = item["code"]?.string {
                Text(verbatim: ChatVisible.text(code)).chatFont(size: 14, design: .monospaced)
                    .fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(12)
                    .background(Color(rgb: theme.foreground).opacity(0.06), in: .rect(cornerRadius: 10))
                    .accessibilityIdentifier("ask-code")
            }
            ForEach(["what", "why"], id: \.self) { member in
                if let words = item[member]?.string, !words.isEmpty {
                    Text(verbatim: ChatVisible.text(words)).chatFont(size: 14.5)
                        .foregroundStyle(Ink.secondary).fixedSize(horizontal: false, vertical: true)
                }
            }
            // The end of what is asked: Allow brings it into view first.
            Color.clear.frame(height: 1).id("ask-end")
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// A button's words wrap; they never end in an ellipsis.
    private func label(_ words: String, height: CGFloat) -> some View {
        Text(verbatim: words).multilineTextAlignment(.center).lineLimit(nil)
            .frame(maxWidth: .infinity).padding(.vertical, 8).frame(minHeight: height)
    }

    @ViewBuilder private func deny(_ choice: ChatValue?) -> some View {
        if let choice, let id = choice["id"]?.string {
            Button {
                send(id, words: true)
            } label: {
                label(choice["name"]?.string ?? "", height: 48)
            }
            .buttonStyle(.plain).chatFont(size: 16, weight: .medium)
            .background(Color(rgb: theme.foreground).opacity(0.08), in: .rect(cornerRadius: 14))
            .fixedSize(horizontal: false, vertical: true)
            .accessibilityIdentifier("ask-deny")
        }
    }

    @ViewBuilder private func allowButton(_ choice: ChatValue?) -> some View {
        if let choice, let id = choice["id"]?.string {
            // ⌘Return, never Return alone.
            Button {
                allow(id)
            } label: {
                label(choice["name"]?.string ?? "", height: 48)
            }
            .buttonStyle(.plain).chatFont(size: 16, weight: .semibold)
            .foregroundStyle(Color(rgb: theme.background))
            .background(Color.primary, in: .rect(cornerRadius: 14))
            .fixedSize(horizontal: false, vertical: true)
            .keyboardShortcut(.return, modifiers: .command)
            .accessibilityIdentifier("ask-allow")
        }
    }

    /// Don't Allow and Allow, side by side while their words fit, then the
    /// agent's standing answers.
    private var actions: some View {
        let main = choices.first { $0["main"]?.bool == true } ?? choices.first { $0["no"]?.bool != true }
        let no = choices.first { $0["no"]?.bool == true }
        return VStack(spacing: 10) {
            // At the accessibility sizes they stand one over the other.
            if type.isAccessibilitySize {
                VStack(spacing: 10) {
                    allowButton(main)
                    deny(no)
                }
            } else {
                HStack(spacing: 10) {
                    deny(no)
                    allowButton(main)
                }
            }
            ForEach(Array(choices.enumerated()), id: \.offset) { _, choice in
                if choice["standing"]?.bool == true, let id = choice["id"]?.string {
                    Button {
                        allow(id)
                    } label: {
                        label(choice["name"]?.string ?? "", height: 46)
                    }
                    .buttonStyle(.plain).chatFont(size: 15.5, weight: .medium)
                    .background(Color(rgb: theme.foreground).opacity(0.08), in: .rect(cornerRadius: 14))
                    .fixedSize(horizontal: false, vertical: true)
                }
            }
        }
        .onGeometryChange(for: CGFloat.self) {
            $0.size.height
        } action: {
            actionsHeight = $0
        }
    }

    /// What the card takes besides what it asks: its edges, the line that
    /// says what is out of sight, and the buttons. The same in both forms.
    private var chrome: CGFloat { actionsHeight + 10 + 36 + line + 10 }
    /// Not even the buttons fit beside what is asked: the whole card scrolls,
    /// in exactly the room the feed leaves.
    private var tight: Bool { room - chrome < 72 }

    private var more: some View {
        Text("\(Int((hidden / line).rounded(.up))) more lines").chatFont(size: 13)
            .foregroundStyle(Ink.secondary).accessibilityIdentifier("ask-more")
    }

    private func scroller(_ inside: some View, height: CGFloat) -> some View {
        ScrollView { inside }
            .scrollPosition($position)
            .scrollBounceBehavior(.basedOnSize)
            .frame(maxHeight: max(44, height))
            .fixedSize(horizontal: false, vertical: true)
            .onScrollGeometryChange(for: CGFloat.self) { geometry in
                max(0, geometry.contentSize.height - geometry.visibleRect.maxY - (tight ? actionsHeight + 10 : 0))
            } action: { _, left in
                hidden = left
                if left <= 1 { seenEnd = true }
            }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if tight {
                scroller(
                    VStack(alignment: .leading, spacing: 10) {
                        content
                        if let said = feed.said[item.id] {
                            Text(verbatim: said).chatFont(size: 14).foregroundStyle(Ink.waitingText)
                        }
                        actions
                    }, height: room - 28
                )
                .overlay(alignment: .bottomTrailing) {
                    if hidden > 1 {
                        more.padding(.horizontal, 8).padding(.vertical, 3)
                            .background(Color(rgb: theme.background).opacity(0.92), in: .capsule)
                    }
                }
            } else {
                scroller(content, height: room - chrome)
                if hidden > 1 { more }
                if let said = feed.said[item.id] {
                    Text(verbatim: said).chatFont(size: 14).foregroundStyle(Ink.waitingText)
                        .accessibilityIdentifier("ask-said")
                }
                actions
            }
        }
        .disabled(!ready || sending)
        .padding(tight ? 10 : 14)
        .background(Color(rgb: theme.foreground).opacity(0.05), in: .rect(cornerRadius: 22))
        .overlay { RoundedRectangle(cornerRadius: 22).strokeBorder(Ink.rule) }
        .padding(.horizontal, 10).padding(.bottom, 8)
        .task(id: item.id) {
            // A card that appears while someone types takes no press for 1.5 seconds.
            if typing { try? await Task.sleep(for: .seconds(1.5)) }
            ready = true
            #if DEBUG
                // Pictures: -MoonshipTestCardEnd shows the card's hidden end.
                if ProcessInfo.processInfo.arguments.contains("-MoonshipTestCardEnd") {
                    try? await Task.sleep(for: .seconds(1))
                    position.scrollTo(id: "ask-end", anchor: .bottom)
                }
            #endif
        }
    }
}

/// A question, in the composer's place: one at a time, choices, "Something
/// else…", Skip and Answer.
struct ChatQuestionCard: View {
    let item: ChatItem
    let feed: ChatFeed
    let room: CGFloat
    let typing: Bool
    @Environment(\.theme) private var theme
    @State private var ready = false
    @State private var chrome: CGFloat = 160
    @State private var shown: CGFloat = 0
    @State private var index = 0
    @State private var chosen: [String: [String]] = [:]
    @State private var own: [String: String] = [:]
    @State private var sending = false
    @FocusState private var writing: Bool

    private var questions: [ChatValue] { item["questions"]?.array ?? [] }

    private func toggle(_ question: String, _ choice: String, many: Bool) {
        var list = chosen[question] ?? []
        if many {
            if let at = list.firstIndex(of: choice) { list.remove(at: at) } else { list.append(choice) }
        } else {
            list = [choice]
            own[question] = nil
        }
        chosen[question] = list
    }

    private func answer(skip: Bool) {
        sending = true
        var answers = [String: [String]]()
        for question in questions {
            guard let id = question["id"]?.string else { continue }
            var list = skip ? [] : chosen[id] ?? []
            if !skip, let words = own[id]?.trimmingCharacters(in: .whitespacesAndNewlines), !words.isEmpty {
                list.append(words)
            }
            answers[id] = list
        }
        Task {
            defer { sending = false }
            do {
                try await feed.session.request(["do": "answer", "ask": item.id, "answers": answers])
            } catch ChatFailure.refused(let words) {
                feed.said[item.id] = words
            } catch {}
        }
    }

    var body: some View {
        let question = questions.indices.contains(index) ? questions[index] : ChatValue.object([:])
        let id = question["id"]?.string ?? ""
        let many = question["many"]?.bool ?? false
        let none = (chosen[id] ?? []).isEmpty && (own[id] ?? "").isEmpty
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Image(systemName: "questionmark.circle.fill").foregroundStyle(Ink.waiting)
                Text(verbatim: ChatVisible.text(question["title"]?.string ?? item["title"]?.string ?? ""))
                    .chatFont(size: 16, weight: .semibold).fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 4)
                if questions.count > 1 {
                    Text("\(index + 1) of \(questions.count)").chatFont(size: 13.5, digits: true)
                        .foregroundStyle(Ink.secondary)
                }
            }
            ScrollView {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(Array((question["choices"]?.array ?? []).enumerated()), id: \.offset) { number, choice in
                        let choiceID = choice["id"]?.string ?? ""
                        let on = chosen[id]?.contains(choiceID) ?? false
                        Button {
                            toggle(id, choiceID, many: many)
                        } label: {
                            HStack(alignment: .top, spacing: 12) {
                                Image(
                                    systemName: many
                                        ? (on ? "checkmark.square.fill" : "square")
                                        : (on ? "largecircle.fill.circle" : "circle")
                                )
                                .chatFont(size: 20).foregroundStyle(on ? Color.primary : Ink.tertiary)
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(verbatim: choice["name"]?.string ?? "").chatFont(size: 16)
                                    if let about = choice["about"]?.string {
                                        Text(verbatim: about).chatFont(size: 13.5).foregroundStyle(Ink.secondary)
                                    }
                                }
                                .fixedSize(horizontal: false, vertical: true)
                                Spacer(minLength: 0)
                            }
                            .padding(12).contentShape(.rect)
                            .background(
                                on ? Color(rgb: theme.foreground).opacity(0.08) : .clear, in: .rect(cornerRadius: 14))
                        }
                        .buttonStyle(.plain)
                        // 1–9 choose, unless something else is being written.
                        .keyboardShortcut(
                            writing || number > 8
                                ? nil : KeyboardShortcut(KeyEquivalent(Character(String(number + 1))), modifiers: [])
                        )
                        .accessibilityAddTraits(on ? .isSelected : [])
                        .accessibilityIdentifier("ask-choice-" + choiceID)
                    }
                    if question["own"]?.bool == true {
                        HStack(spacing: 12) {
                            Image(systemName: "circle").chatFont(size: 20).foregroundStyle(Ink.tertiary)
                            TextField("Something else…", text: Binding(get: { own[id] ?? "" }, set: { own[id] = $0 }))
                                .chatFont(size: 16).focused($writing)
                                .onChange(of: own[id] ?? "") {
                                    if !many && !(own[id] ?? "").isEmpty { chosen[id] = [] }
                                }
                        }
                        .padding(12)
                    }
                }
            }
            .scrollBounceBehavior(.basedOnSize)
            .frame(maxHeight: max(72, room - chrome))
            .fixedSize(horizontal: false, vertical: true)
            .onGeometryChange(for: CGFloat.self) {
                $0.size.height
            } action: {
                shown = $0
            }
            if let said = feed.said[item.id] {
                Text(verbatim: said).chatFont(size: 14).foregroundStyle(Ink.waitingText)
            }
            HStack(spacing: 10) {
                Button {
                    answer(skip: true)
                } label: {
                    Text("Skip").frame(maxWidth: .infinity, minHeight: 48)
                }
                .buttonStyle(.plain).chatFont(size: 16, weight: .medium)
                .background(Color(rgb: theme.foreground).opacity(0.08), in: .rect(cornerRadius: 14))
                Button {
                    if index + 1 < questions.count {
                        index += 1
                    } else {
                        answer(skip: false)
                    }
                } label: {
                    Text(index + 1 < questions.count ? "Next" : "Answer").frame(maxWidth: .infinity, minHeight: 48)
                }
                .buttonStyle(.plain).chatFont(size: 16, weight: .semibold)
                .foregroundStyle(Color(rgb: theme.background))
                // Nothing chosen yet: it looks as unready as it is.
                .background(Color.primary.opacity(none ? 0.3 : 1), in: .rect(cornerRadius: 14))
                .keyboardShortcut(.defaultAction)
                .disabled(none)
                .accessibilityIdentifier("ask-answer")
            }
        }
        .disabled(!ready || sending)
        .padding(14)
        .background(Color(rgb: theme.foreground).opacity(0.05), in: .rect(cornerRadius: 22))
        .overlay { RoundedRectangle(cornerRadius: 22).strokeBorder(Ink.rule) }
        .padding(.horizontal, 10).padding(.bottom, 8)
        // What isn't the choices: its title, the buttons and the edges.
        .onGeometryChange(for: CGFloat.self) {
            $0.size.height
        } action: {
            chrome = max(0, $0 - shown)
        }
        .task(id: item.id) {
            if typing { try? await Task.sleep(for: .seconds(1.5)) }
            ready = true
        }
    }
}
