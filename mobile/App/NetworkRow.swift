import MoonshipBridge
import SwiftUI

/// What became of the computers on this phone, or why it did not: one line
/// over whatever is in front, wherever its person is.
struct NetworkNews: View {
    /// Nothing lies over it: under a sheet nobody reads it.
    let seen: Bool
    @Environment(Fleet.self) private var fleet

    var body: some View {
        if let news = fleet.news {
            NoticeLine(Text(verbatim: news.words), undo: nil)
                .frame(maxWidth: 470).id(news.id).accessibilityIdentifier("network-news")
                .task(id: seen) {
                    guard seen else { return }
                    AccessibilityNotification.Announcement(news.words).post()
                    try? await Task.sleep(for: NoticeLine.shown)
                    if !Task.isCancelled, fleet.news?.id == news.id { fleet.news = nil }
                }
        }
    }
}

/// One quiet line over the agents, where a person is, for what there is to
/// do about the computers.
struct NetworkRow: View {
    let line: NetworkLine
    /// It was put away, and goes at once.
    let away: () -> Void
    @Environment(Fleet.self) private var fleet
    /// How tall it was with something to press: it stays that while it says
    /// what comes of that, as all of the list stands under it.
    @State private var tall: CGFloat = 0

    var body: some View {
        // In a stack: what it is about changes, and it stays the same row.
        VStack(spacing: 0) {
            Group {
                switch line {
                case .coming(let arrival):
                    QuietLine(words: Text(verbatim: arrival.words), id: "network-coming", busy: true)
                case .asks(let asked):
                    QuietLine(words: Text("\(asked.agent) asks for a change"), id: "network-ask", title: "Answer…") {
                        fleet.look(at: asked)
                    }
                    .id(asked)
                case .forgot(let host):
                    QuietLine(
                        words: Text("\(host.profile.name) no longer knows this phone"), id: "network-again",
                        title: "Connect Again", busy: host.neighbours.joining
                    ) { fleet.connectAgain(host) }
                    .id(host.id)
                case .more(let offer): more(offer).id(offer.host.id)
                }
            }
            .frame(minHeight: line.arrival == nil ? nil : tall)
            .background(Plane.raised.laid, in: .rect(cornerRadius: Measure.corner))
            .onGeometryChange(for: CGFloat.self) {
                $0.size.height
            } action: {
                if line.arrival == nil { tall = $0 }
            }
        }
        // What was pressed is not there any more to say it.
        .onChange(of: line.arrival?.id) {
            if let arrival = line.arrival { AccessibilityNotification.Announcement(arrival.words).post() }
        }
    }

    private func more(_ offer: Offer) -> some View {
        let name = offer.host.profile.name
        let one = offer.rows.count == 1
        return QuietLine(
            words: one
                ? Text("\(name) has one more computer: \(offer.rows[0].title)")
                : Text("\(name) has \(offer.rows.count) more computers"),
            id: "network-more", title: one ? "Add" : "Add All", act: { fleet.use(offer) },
            leave: {
                fleet.pass(offer)
                away()
            })
    }
}

/// Words on a plane, with one way on and, where it can be, one to put the line
/// away. While what was pressed is under way a ring turns in its place.
private struct QuietLine: View {
    let words: Text
    let id: String
    var title: LocalizedStringKey?
    var busy = false
    var act: () -> Void = {}
    var leave: (() -> Void)?
    @Environment(\.dynamicTypeSize) private var type
    /// It comes by itself, a moment after the list, where a finger may be on
    /// its way to the row that stood there.
    @State private var settled = Settled()

    var body: some View {
        // At the largest sizes the way on goes under the words.
        let large = type.isAccessibilitySize
        let layout =
            large ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2)) : AnyLayout(HStackLayout(spacing: 6))
        HStack(alignment: large ? .top : .center, spacing: 0) {
            layout {
                words.font(.subheadline).foregroundStyle(Ink.secondary).fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 8)
                    .accessibilityIdentifier(id)
                if busy {
                    ProgressView().controlSize(.small).frame(minWidth: Measure.target, minHeight: Measure.target)
                } else if let title {
                    Button {
                        if settled.counts() { act() }
                    } label: {
                        Text(title).font(.subheadline.weight(.semibold)).foregroundStyle(Brand.blue)
                            .frame(minHeight: Measure.target).padding(.horizontal, large ? 0 : 6).contentShape(.rect)
                    }
                    .buttonStyle(.plain).fixedSize().accessibilityIdentifier(id + "-do")
                }
            }
            if let leave {
                Button {
                    if settled.counts() { leave() }
                } label: {
                    Image(systemName: "xmark").font(.footnote.weight(.semibold)).foregroundStyle(Ink.secondary)
                        .frame(width: Measure.target, height: Measure.target).contentShape(.rect)
                        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                }
                .buttonStyle(.plain).accessibilityLabel("Dismiss").accessibilityIdentifier(id + "-leave")
                .accessibilityShowsLargeContentViewer { Label("Dismiss", systemImage: "xmark") }
            }
        }
        .padding(.leading, Measure.inset).padding(.trailing, leave == nil ? 8 : 0)
        .settles(settled).accessibilityElement(children: .contain)
    }
}

// MARK: - What an agent asks

extension AskedChange {
    /// Who asks: an agent by its name.
    var agent: String { ask.by.isEmpty ? String(localized: "An agent") : ask.by }

    /// What would change, in as many sentences as it has parts. This phone is
    /// "this phone" on itself; another one of the person's goes by its name.
    var sentences: [String] {
        let phone = ask.you ? nil : ask.phone
        return [Self.adds(ask.adds, all: ask.all, to: phone), Self.leaves(ask.leaves, phone)].compactMap { $0 }
    }

    private static func adds(_ names: [String], all: Bool, to phone: String?) -> String? {
        let list = names.inWords
        if all, names.isEmpty {
            return phone.map { String(localized: "Connect \($0) with all computers") }
                ?? String(localized: "Connect this phone with all computers")
        }
        if all {
            return phone.map { String(localized: "Connect \($0) with all computers: \(list)") }
                ?? String(localized: "Connect this phone with all computers: \(list)")
        }
        guard let last = names.last else { return nil }
        guard names.count > 1 else {
            return phone.map { String(localized: "Connect \($0) with \(last)") }
                ?? String(localized: "Connect this phone with \(last)")
        }
        // Not as one list: of several some languages say it with other words.
        let first = names.dropLast().joined(separator: ", ")
        return phone.map { String(localized: "Connect \($0) with \(first) and \(last)") }
            ?? String(localized: "Connect this phone with \(first) and \(last)")
    }

    private static func leaves(_ names: [String], _ phone: String?) -> String? {
        guard let last = names.last else { return nil }
        guard names.count > 1 else {
            return phone.map { String(localized: "Disconnect \($0) from \(last)") }
                ?? String(localized: "Disconnect this phone from \(last)")
        }
        let first = names.dropLast().joined(separator: ", ")
        return phone.map { String(localized: "Disconnect \($0) from \(first) and \(last)") }
            ?? String(localized: "Disconnect this phone from \(first) and \(last)")
    }
}

/// An agent asks to change what a phone reaches: who asks and in which project,
/// what would change, and the two answers. Put away without one nothing is
/// allowed, and it is found over the agents for as long as it stands.
struct AskedSheet: View {
    let asked: AskedChange
    @Environment(Fleet.self) private var fleet
    @State private var settled = Settled()

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                ForEach(asked.sentences, id: \.self) { Text(verbatim: $0).font(.headline) }
                    .accessibilityIdentifier("network-change")
                if asked.ask.all {
                    Text("Computers you add later come too.").font(.subheadline).foregroundStyle(Ink.secondary)
                }
                AnswerPair(
                    plain: Text("Don’t Allow"), main: Text("Allow"), plainID: "network-refuse", mainID: "network-allow",
                    onPlain: { answer(false) }, onMain: { answer(true) }
                )
                .settles(settled).padding(.top, 10)
            }
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: 560, alignment: .leading).frame(maxWidth: .infinity)
            .padding(.horizontal, Measure.margin).padding(.vertical, 14)
        }
        .scrollBounceBehavior(.basedOnSize)
        .navigationTitle(Text("\(asked.agent) asks")).navigationBarTitleDisplayMode(.inline)
        .barSubtitle(asked.ask.project.isEmpty ? nil : asked.ask.project)
        .closesSheet()
        // Answered on another phone or at the computer, or that one went away.
        .onChange(of: fleet.asked.contains(asked), initial: true) { _, stands in
            if !stands { fleet.close(.asked(asked)) }
        }
        .accessibilityIdentifier("network-asked")
    }

    /// It comes up by itself, where a finger just was.
    private func answer(_ yes: Bool) {
        guard settled.counts() else { return }
        fleet.answer(asked, yes: yes)
        fleet.close(.asked(asked))
    }
}

/// Such a question comes up by itself, once, as soon as nothing else is open
/// over the window.
struct AsksForChanges: ViewModifier {
    /// Nothing is shown over the window, nor on its way out.
    let ready: Bool
    @Environment(Fleet.self) private var fleet

    private var next: AskedChange? {
        guard ready, fleet.panel == nil, !fleet.locked, !fleet.isAsked else { return nil }
        return fleet.asked.first { !fleet.seen.contains($0) }
    }

    func body(content: Content) -> some View {
        content.onChange(of: next, initial: true) { _, next in if let next { fleet.look(at: next) } }
    }
}

extension Fleet {
    /// Shows what an agent asks for, by itself or as its person wants it.
    func look(at asked: AskedChange) {
        seen.insert(asked)
        panel = .asked(asked)
    }

    /// The window asks its person something else already.
    fileprivate var isAsked: Bool {
        link != nil || losing != nil || formQuestion != nil || forms.naming != nil || notice != nil
            || current?.notice != nil
    }
}
