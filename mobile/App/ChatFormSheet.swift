import MoonshipBridge
import SwiftUI

/// How what a server of the agent's asks is answered from here. Nobody but the person answers it,
/// and nothing is sent of it that did not stand before them.
extension ChatFeed {
    /// The form as far as it is filled in here.
    func filled(_ form: ChatForm) -> ChatFormFill { writing.forms[form.print] ?? ChatFormFill(form) }

    /// All that stands in the form goes to the server, or its yes where it has no field. Whether
    /// it was taken: else it stands as it was, and says why.
    @discardableResult
    func send(_ form: ChatForm) async -> Bool {
        guard answering.insert(form.ask).inserted else { return false }
        defer { answering.remove(form.ask) }
        refused[form.ask] = nil
        hasRead()
        do {
            let line: [String: Any] = ["do": "answer", "ask": form.ask, "form": filled(form).line(form)]
            try await session.request(session.seen(line))
            writing.forms[form.print] = nil
            tookIt()
            return true
        } catch ChatFailure.refused(let why) {
            sentOff = nil
            refuse(form.ask, why)
        } catch {}
        return false
    }

    /// What was filled in goes with its form once that was answered or taken back, unless the same
    /// one asks again; and that a page was opened, with its card.
    func followForms() {
        if !writing.pages.isEmpty {
            for item in items where item.kind == "ask" && item.state != "open" { writing.pages.remove(item.id) }
        }
        guard !writing.forms.isEmpty else { return }
        let forms = items.lazy.filter { $0.kind == "ask" && $0["of"]?.string == "form" }
        let asked = Set(forms.filter { $0.state == "open" }.compactMap { ChatForm($0)?.print })
        for item in forms where item.state != "open" {
            if let print = ChatForm(item)?.print, !asked.contains(print) { writing.forms[print] = nil }
        }
    }

    /// The page that a server's card leads to was opened from here: the card says so, and can be
    /// answered with that.
    func openedPage(_ card: ChatItem) { writing.pages.insert(card.id) }
    func hasOpenedPage(_ card: ChatItem) -> Bool { writing.pages.contains(card.id) }
}

/// What a server that the agent works with asks its person, on the plane above the field: a form,
/// which opens in a sheet, a yes or no, or a page to open. Its title is what the server says, and
/// under it stands whose it is. The field under it is for a message all the while.
struct ChatServerCard: View {
    let item: ChatItem
    let feed: ChatFeed
    let host: Computer
    let terminal: Terminal
    /// Someone was writing when it came: no press counts for 1.5 seconds.
    let typing: Bool
    var folded = false
    var unfold: (() -> Void)?
    @Environment(\.chatHeight) private var chat
    @Environment(Fleet.self) private var fleet
    @State private var settles = false
    @State private var tall: CGFloat = 0

    /// What is longer than that is read under the title, whole.
    static let long = 160

    private var ready: Bool { feed.stood == feed.stand(item) }

    var body: some View {
        let (form, link) = (ChatForm(item), ChatFormLink(item))
        // Of its own sign-in the agent asks, and a client of before has the code in its title.
        let signs = link.flatMap { link in link.types.map { (code: $0, title: String(localized: "Sign in to \(link.server)")) } }
        let words = form?.title ?? signs?.title ?? link?.title ?? ""
        let server = signs == nil ? form?.server ?? link?.server ?? "" : ""
        let asker = server.isEmpty ? feed.agentName : server
        let isLong = words.count > Self.long && !folded
        AskPlane(
            sign: .question,
            title: (words.isEmpty || isLong ? Text("\(asker) asks") : Text(verbatim: words))
                .accessibilityLabel(words.isEmpty ? Text("\(asker) asks") : Text("\(asker) asks: \(words)")),
            trailing: feed.cards.map { Text(verbatim: $0) }, folded: folded, unfold: unfold
        ) {
            if isLong { said(words) }
            if !server.isEmpty, !words.isEmpty, !isLong {
                Label {
                    Text(verbatim: server).fixedSize(horizontal: false, vertical: true)
                } icon: {
                    Image(systemName: "puzzlepiece.extension").accessibilityHidden(true)
                }
                .font(.footnote).foregroundStyle(Ink.secondary).accessibilityIdentifier("ask-server")
            }
            if let signs { types(signs.code) } else if let link { address(link) }
            // While the sheet stands over it, that says why.
            if let refused = feed.refused[item.id], feed.sheet != .form(item.id) {
                Text(verbatim: ChatWords.local(refused)).font(.footnote).foregroundStyle(Ink.waitingText)
                    .accessibilityIdentifier("ask-said")
            }
            if let form {
                answers(form)
            } else if let signs, let url = link?.url {
                AnswerPair(
                    plain: Text("Cancel"), main: feed.hasOpenedPage(item) ? Text("Open Again") : Text("Open Page"),
                    plainID: "ask-decline", mainID: "ask-page-open", onPlain: decline
                ) {
                    guard ready else { return }
                    UIPasteboard.general.string = signs.code
                    open(url)
                }
            } else if let link {
                answers(link)
            }
            if item["action"]?["id"]?.string == "terminal" {
                Button {
                    feed.showTerminal()
                } label: {
                    Text("Show Terminal").frame(maxWidth: .infinity, minHeight: 30)
                }
                .buttonStyle(PlainAnswer()).font(.subheadline.weight(.semibold))
                .accessibilityIdentifier("ask-terminal")
            }
        }
        .disabled(settles || feed.answering.contains(item.id))
        .task(id: item.id) {
            (feed.stood, settles) = (nil, typing)
            try? await Task.sleep(for: ChatAsk.settle(typing: typing))
            if Task.isCancelled { return }
            (feed.stood, settles) = (feed.stand(item), false)
        }
    }

    private func said(_ words: String) -> some View {
        ScrollView {
            Text(verbatim: words).font(.subheadline).textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
                .onGeometryChange(for: CGFloat.self) {
                    $0.size.height
                } action: {
                    tall = $0
                }
        }
        .scrollBounceBehavior(.basedOnSize)
        .frame(height: min(max(96, chat / 3), max(tall, 1)))
        .accessibilityIdentifier("ask-server-words")
    }

    private func answers(_ form: ChatForm) -> some View {
        AnswerPair(
            plain: Text("Decline"), main: form.fields.isEmpty ? Text("Accept") : Text("Fill In…"),
            plainID: "ask-decline", mainID: "ask-fill", onPlain: decline
        ) {
            guard ready else { return }
            Tick.light()
            if form.fields.isEmpty { Task { await feed.send(form) } } else { feed.sheet = .form(item.id) }
        }
    }

    /// The code to type on the page of a sign-in: it is copied as that opens.
    private func types(_ code: String) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(verbatim: code).font(.title2.monospaced().weight(.semibold)).textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("ask-page-code")
            Text("The page opens in your browser, with this code copied: paste it there. The chat goes on by itself.")
                .font(.footnote).foregroundStyle(Ink.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }

    /// Where the page is, by itself and in its plain letters, and the address whole.
    private func address(_ link: ChatFormLink) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            if let host = link.host {
                Text(verbatim: host).font(.subheadline.weight(.semibold)).accessibilityIdentifier("ask-page-host")
            }
            ScrollView {
                // Broken anywhere: an address has no blanks to be broken at.
                Text(verbatim: link.whole.map { "\($0)\u{200B}" }.joined()).font(.footnote.monospaced())
                    .foregroundStyle(Ink.secondary).accessibilityLabel(Text(verbatim: link.whole))
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .onGeometryChange(for: CGFloat.self) {
                        $0.size.height
                    } action: {
                        tall = $0
                    }
            }
            .scrollBounceBehavior(.basedOnSize)
            .frame(height: min(max(72, chat / 5), max(tall, 1)))
            .accessibilityIdentifier("ask-page")
        }
    }

    @ViewBuilder private func answers(_ link: ChatFormLink) -> some View {
        if let url = link.url {
            let isOpened = feed.hasOpenedPage(item)
            if isOpened {
                Text("Opened in your browser.").font(.footnote).foregroundStyle(Ink.secondary)
                    .accessibilityIdentifier("ask-page-opened")
            }
            AnswerPair(
                plain: Text("Decline"), main: isOpened ? Text("Done") : Text("Open Page"),
                plainID: "ask-decline", mainID: isOpened ? "ask-page-done" : "ask-page-open", onPlain: decline
            ) {
                guard ready else { return }
                if isOpened { Task { await feed.answer(item, "done") } } else { open(url) }
            }
            if isOpened {
                Button("Open Again") { if ready { open(url) } }
                    .buttonStyle(.plain).font(.footnote).frame(maxWidth: .infinity, minHeight: 24)
                    .accessibilityIdentifier("ask-page-again")
            }
        } else {
            Button(action: decline) { Text("Decline").frame(maxWidth: .infinity, minHeight: 30) }
                .buttonStyle(PlainAnswer()).font(.subheadline.weight(.semibold)).accessibilityIdentifier("ask-decline")
        }
    }

    private func decline() {
        guard ready else { return }
        Task { await feed.answer(item, "decline") }
    }

    private func open(_ url: URL) {
        guard fleet.openHere(url, on: host, in: terminal) else { return }
        feed.openedPage(item)
    }
}

/// The form itself: a row for each field, as the app's own forms have them. What the server put in
/// stands in its rows, and what stands there is what is sent. A swipe down leaves all of it.
struct ChatFormSheet: View {
    let feed: ChatFeed
    let ask: String
    @Environment(\.theme) private var theme
    @FocusState private var typing: String?
    /// Send was pressed: from then on each field says what does not fit.
    @State private var tried = false

    private var form: ChatForm? {
        feed.items.first { $0.id == ask && $0.state == "open" }.flatMap(ChatForm.init)
    }
    private var isAway: Bool { feed.answering.contains(ask) }

    var body: some View {
        let form = form
        NavigationStack {
            ScrollViewReader { reader in
                Form {
                    if let form { rows(form) }
                }
                .labeledContentStyle(ValueRow())
                .disabled(isAway)
                .keeps(typing, inSightOf: reader)
                .onChange(of: feed.refused[ask]) {
                    if $1 != nil { withAnimation { reader.scrollTo("refused", anchor: .top) } }
                }
                .toolbar {
                    ToolbarItem(placement: .confirmationAction) { confirm(form, reader) }
                }
            }
            .navigationTitle(Text(verbatim: form.map { $0.server.isEmpty ? feed.agentName : $0.server } ?? ""))
            .navigationBarTitleDisplayMode(.inline).closesSheet()
        }
        .sheetGround(theme.raisedSheet)
        .interactiveDismissDisabled(isAway)
        .tint(.primary)
        .accessibilityIdentifier("form")
        // It was answered elsewhere, or the server took it back.
        .onChange(of: form == nil, initial: true) { if $1, feed.sheet == .form(ask) { feed.sheet = nil } }
    }

    @ViewBuilder private func confirm(_ form: ChatForm?, _ reader: ScrollViewProxy) -> some View {
        if isAway {
            ProgressView().accessibilityLabel(Text("Sending…"))
        } else {
            Button("Send", systemImage: "checkmark") { if let form { send(form, reader) } }
                .tint(Brand.blue).disabled(form == nil).keyboardShortcut(.return, modifiers: .command)
                .accessibilityIdentifier("form-send")
        }
    }

    private func send(_ form: ChatForm, _ reader: ScrollViewProxy) {
        let fill = feed.filled(form)
        tried = true
        if let first = form.fields.first(where: { fill.wrong($0) != nil }) {
            withAnimation { reader.scrollTo(first.id, anchor: .center) }
            typing = first.kind.written ? first.id : nil
            return
        }
        typing = nil
        Task { if await feed.send(form), feed.sheet == .form(ask) { feed.sheet = nil } }
    }

    @ViewBuilder private func rows(_ form: ChatForm) -> some View {
        if !form.title.isEmpty || feed.refused[ask] != nil {
            Section {
                if let refused = feed.refused[ask] {
                    Text(verbatim: ChatWords.local(refused)).font(.subheadline).foregroundStyle(Ink.failedText)
                        .id("refused").accessibilityIdentifier("form-refused")
                }
                if !form.title.isEmpty { Text(verbatim: form.title).font(.subheadline) }
            }
        }
        Section {
            ForEach(form.fields) { field in
                let wrong = tried ? feed.filled(form).wrong(field) : nil
                VStack(alignment: .leading, spacing: 4) {
                    ChatFormRow(field: field, fill: fill(form), typing: $typing) { next(form, after: field) }
                    if let about = field.about {
                        Text(verbatim: about).font(.footnote).foregroundStyle(Ink.secondary)
                    }
                    if let wrong {
                        Text(verbatim: wrong.words).font(.footnote).foregroundStyle(Ink.failedText)
                            .accessibilityIdentifier("form-wrong-" + field.id)
                    }
                }
                .id(field.id)
            }
        }
    }

    /// What is typed and chosen is kept as it changes.
    private func fill(_ form: ChatForm) -> Binding<ChatFormFill> {
        Binding(get: { feed.filled(form) }, set: { feed.writing.forms[form.print] = $0 })
    }

    private func next(_ form: ChatForm, after field: ChatForm.Field) {
        let written = form.fields.filter(\.kind.written)
        let at = written.firstIndex { $0.id == field.id }.map { $0 + 1 } ?? written.count
        typing = written.indices.contains(at) ? written[at].id : nil
    }
}

/// One field of the form, by its kind.
private struct ChatFormRow: View {
    let field: ChatForm.Field
    @Binding var fill: ChatFormFill
    let typing: FocusState<String?>.Binding
    let next: () -> Void

    /// What stands in one that has nothing yet.
    private var none: Text { field.needed ? Text("Needed") : Text("Optional") }
    private var id: String { "form-" + field.id }
    /// A name that would leave no room beside it stands over what is filled in.
    private var over: Bool { field.name.count > 18 }

    var body: some View {
        switch field.kind {
        case .yes:
            Toggle(
                isOn: Binding(get: { fill[picked: field].first == "true" }, set: { fill[picked: field] = ["\($0)"] })
            ) {
                Text(verbatim: field.name)
            }
            .toggleStyle(GreenSwitch()).accessibilityIdentifier(id)
        case .one: one
        case .many: many
        case .date: day(time: false)
        case .time: day(time: true)
        case .text, .number, .whole, .email, .address: written
        }
    }

    private var one: some View {
        Picker(
            selection: Binding(get: { fill[picked: field].first }, set: { fill[picked: field] = $0.map { [$0] } ?? [] })
        ) {
            // What need not be answered can be left without an answer again.
            if fill[picked: field].isEmpty {
                none.tag(String?.none)
            } else if !field.needed {
                Text("None").tag(String?.none)
            }
            ForEach(field.choices) { Text(verbatim: $0.name).tag(Optional($0.id)) }
        } label: {
            Text(verbatim: field.name)
        }
        // Nothing is chosen yet: no less grey than the others that are empty.
        .tint(fill[picked: field].isEmpty ? Ink.tertiary : Color.primary)
        .accessibilityIdentifier(id)
    }

    private var many: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(verbatim: field.name).padding(.bottom, 4)
            ForEach(field.choices) { choice in
                let isOn = fill[picked: field].contains(choice.id)
                Button {
                    fill.tick(field, choice.id)
                } label: {
                    HStack(alignment: .firstTextBaseline, spacing: 10) {
                        Image(systemName: isOn ? "checkmark.circle.fill" : "circle").imageScale(.large)
                            .foregroundStyle(isOn ? AnyShapeStyle(Brand.blue) : AnyShapeStyle(Ink.tertiary))
                        Text(verbatim: choice.name).frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .frame(minHeight: Measure.target).contentShape(.rect)
                }
                .buttonStyle(.plain).accessibilityAddTraits(isOn ? .isSelected : [])
                .accessibilityIdentifier(id + "-" + choice.id)
            }
        }
        .accessibilityElement(children: .contain)
    }

    /// The system's pickers have no empty one: until a day is wanted, a press begins with now.
    @ViewBuilder private func day(time: Bool) -> some View {
        if let words = fill[picked: field].first, let day = ChatFormDay.read(words, time: time) {
            let picker = DatePicker(
                selection: Binding(
                    get: { day }, set: { fill[picked: field] = [ChatFormDay.written($0, time: time)] }),
                displayedComponents: time ? [.date, .hourAndMinute] : .date
            ) {
                Text(verbatim: field.name)
            }
            .accessibilityIdentifier(id)
            HStack(spacing: Measure.gap) {
                if over {
                    VStack(alignment: .leading, spacing: 6) {
                        Text(verbatim: field.name).foregroundStyle(Ink.secondary).accessibilityHidden(true)
                        picker.labelsHidden()
                    }
                    Spacer(minLength: 0)
                } else {
                    picker
                }
                if !field.needed {
                    Button("Clear", systemImage: "xmark.circle.fill") { fill[picked: field] = [] }
                        .labelStyle(.iconOnly).buttonStyle(.plain).foregroundStyle(Ink.tertiary)
                        .accessibilityIdentifier(id + "-none")
                }
            }
        } else {
            Button {
                fill[picked: field] = [ChatFormDay.written(ChatFormDay.now, time: time)]
            } label: {
                LabeledContent {
                    // One that came in a form nobody reads stands as it came, until it is changed.
                    if let words = fill[picked: field].first { Text(verbatim: words) } else { none }
                } label: {
                    Text(verbatim: field.name)
                }
                .contentShape(.rect)
            }
            .buttonStyle(.plain).accessibilityIdentifier(id)
        }
    }

    private var written: some View {
        LabeledContent {
            // Long words go on in more lines: all that is sent is in sight.
            TextField(
                field.name, text: $fill[words: field], prompt: none.foregroundStyle(Ink.tertiary),
                axis: field.kind == .text ? .vertical : .horizontal
            )
            .lineLimit(1...6).focused(typing, equals: field.id).submitLabel(.next).onSubmit(next)
            .modifier(Keys(field: field)).accessibilityIdentifier(id)
        } label: {
            Text(verbatim: field.name)
        }
        .labeledContentStyle(FieldRow(over: over))
    }

    /// The keyboard each kind is written with. One for numbers has no minus: where one can be
    /// under nothing, it is that of numbers and signs.
    private struct Keys: ViewModifier {
        let field: ChatForm.Field

        func body(content: Content) -> some View {
            let signs = field.min.map { $0 < 0 } ?? true
            switch field.kind {
            case .number: content.keyboardType(signs ? .numbersAndPunctuation : .decimalPad)
            case .whole: if signs { content.keyboardType(.numbersAndPunctuation) } else { content.numericInput() }
            case .email: content.keyboardType(.emailAddress).textContentType(.emailAddress).literalInput()
            case .address: content.keyboardType(.URL).literalInput()
            default: content
            }
        }
    }
}
