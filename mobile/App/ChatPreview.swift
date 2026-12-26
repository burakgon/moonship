import MoonshipBridge
import SwiftUI

/// What a choice would look like, as the agent drew or wrote it: shown in letters of one width,
/// with its blanks and line breaks as they are.
struct ChatPreview {
    /// The one that is looked at: a choice of the question in front, of the card `ask`.
    struct Look: Equatable {
        let ask, choice: String
    }

    let lines: [String]
    /// How wide the widest is and how high one is, in letters of `size`.
    let widest, high: CGFloat
    static let size: CGFloat = 10

    @MainActor private static var known = [String: ChatPreview]()

    /// That of a choice, if it has one to see. The marks that begin and end code are left out:
    /// all of it is shown as such.
    @MainActor static func of(_ choice: ChatValue) -> ChatPreview? {
        guard let told = choice["preview"]?.string, !told.isEmpty else { return nil }
        // A card is made anew with every letter that is written under it.
        if let known = known[told] { return known.lines.isEmpty ? nil : known }
        if known.count > 40 { known = [:] }
        let preview = ChatPreview(told)
        known[told] = preview
        return preview.lines.isEmpty ? nil : preview
    }

    init(_ told: String) {
        var lines = ChatVisible.text(told.replacing("\r\n", with: "\n").replacing("\t", with: "    "))
            .split(separator: "\n", omittingEmptySubsequences: false)
            .filter { line in !["```", "~~~"].contains { line.drop(while: \.isWhitespace).hasPrefix($0) } }
            .map { line in String(line.prefix(through: line.lastIndex { !$0.isWhitespace } ?? line.startIndex)) }
        while lines.first?.allSatisfy(\.isWhitespace) == true { lines.removeFirst() }
        while lines.last?.allSatisfy(\.isWhitespace) == true { lines.removeLast() }
        self.lines = lines
        let font = UIFont.monospacedSystemFont(ofSize: Self.size, weight: .regular)
        widest = lines.map { ($0 as NSString).size(withAttributes: [.font: font]).width }.max() ?? 0
        high = font.lineHeight
    }
}

/// It in small under its choice, as wide as the row has room and at most 80 points high, fading at
/// its foot where there is more. A press shows all of it, and chooses nothing.
struct ChatPreviewPicture: View {
    let preview: ChatPreview
    let open: () -> Void
    /// Told as it is laid out; till then that of most phones.
    @State private var width: CGFloat = 300

    private static let most: CGFloat = 80, inset: CGFloat = 8

    var body: some View {
        let scale = min(1, max(0.2, (width - 2 * Self.inset) / max(1, preview.widest)))
        let whole = CGFloat(preview.lines.count) * preview.high * scale + 2 * Self.inset
        let shown = preview.lines.prefix(Int(Self.most / (preview.high * scale)) + 2)
        Button(action: open) {
            Text(verbatim: shown.joined(separator: "\n"))
                .font(.system(size: ChatPreview.size * scale, design: .monospaced)).foregroundStyle(Ink.secondary)
                .fixedSize().padding(Self.inset)
                .frame(maxWidth: .infinity, alignment: .leading)
                .frame(height: min(whole, Self.most), alignment: .top).clipped()
                .mask {
                    LinearGradient(
                        stops: [.init(color: .black, location: whole > Self.most ? 0.6 : 1), .init(color: .clear, location: 1)],
                        startPoint: .top, endPoint: .bottom)
                }
                .background(Plane.field, in: .rect(cornerRadius: 10))
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .onGeometryChange(for: CGFloat.self) {
            $0.size.width
        } action: {
            width = $0
        }
        .accessibilityLabel(Text("What it would look like"))
    }
}

/// All of it, to be moved both ways, and the choices beside it to be gone through by a swipe.
struct ChatPreviewSheet: View {
    let feed: ChatFeed
    @State private var at: String
    private let ask: String
    @Environment(\.theme) private var theme

    init(feed: ChatFeed, look: ChatPreview.Look) {
        self.feed = feed
        ask = look.ask
        _at = State(initialValue: look.choice)
    }

    private struct Choice: Identifiable {
        let id, name: String
        let preview: ChatPreview
    }

    private var card: ChatItem? { feed.taking.flatMap { $0.id == ask ? $0 : nil } }

    var body: some View {
        let question = card.map(feed.front)
        let all = (question?["choices"]?.array ?? []).compactMap { choice in
            ChatPreview.of(choice).map { preview in
                let words = ChatChoice(name: choice["name"]?.string ?? "", about: nil)
                return Choice(id: choice["id"]?.string ?? "", name: words.name.map(\.text).joined(), preview: preview)
            }
        }
        let place = all.firstIndex { $0.id == at } ?? 0
        let isMany = question?["many"]?.bool == true
        let isChosen = card.map { feed.given($0).chosen[question?["id"]?.string ?? ""]?.contains(at) ?? false } ?? false
        NavigationStack {
            TabView(selection: $at) {
                ForEach(all) { choice in
                    ScrollView([.horizontal, .vertical]) {
                        Text(verbatim: choice.preview.lines.joined(separator: "\n"))
                            .chatFont(size: ChatType.output, design: .monospaced).textSelection(.enabled)
                            .fixedSize().padding(.horizontal, Measure.margin).padding(.vertical, Measure.gap)
                    }
                    // One that fits leaves a finger that goes sideways to the pages.
                    .scrollBounceBehavior(.basedOnSize, axes: [.horizontal, .vertical])
                    .defaultScrollAnchor(.topLeading)
                    .tag(choice.id)
                }
            }
            .tabViewStyle(.page(indexDisplayMode: .never))
            .background(theme.raisedSheet)
            .pageFoot {
                MainAction(isChosen ? "Chosen" : "Choose This", symbol: isChosen ? "checkmark" : nil) {
                    if let card { feed.choose(at, of: card) }
                }
                .disabled(isChosen && !isMany)
                .accessibilityIdentifier("choice-choose")
            }
            .navigationTitle(Text(verbatim: all.indices.contains(place) ? all[place].name : ""))
            .navigationBarTitleDisplayMode(.inline).closesSheet()
            .barSubtitle(all.count > 1 ? String(localized: "\(place + 1) of \(all.count)") : nil, sheet: true)
        }
        .sheetGround(theme.raisedSheet)
        // It was answered elsewhere, or taken back.
        .onChange(of: card == nil, initial: true) { if $1 { feed.sheet = nil } }
    }
}
