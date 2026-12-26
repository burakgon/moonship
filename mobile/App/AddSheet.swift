import MoonshipBridge
import SwiftUI

/// Adding a computer: one sheet from the first step to the last, whichever
/// way was taken. The first step has the way out, the later ones the way back,
/// and each at most one main action at its foot.
struct AddSheet: View {
    @Environment(Fleet.self) private var fleet

    var body: some View {
        @Bindable var adding = fleet.adding
        NavigationStack(path: $adding.path) {
            first
                .closesSheet { adding.putAway(in: fleet) }
                .modifier(AddPage())
                .navigationDestination(for: Adding.Step.self) { step in
                    AddStep(step: step).environment(\.pushedPage, true).modifier(AddPage())
                }
        }
        .interactiveDismissDisabled(adding.holds)
    }

    @ViewBuilder private var first: some View {
        if fleet.adding.sent {
            ReviewStep()
        } else {
            switch fleet.adding.way {
            case .scan: ScanStep()
            case .code: CodeStep()
            case .nearby: NearbyStep()
            case .address: AddressStep()
            }
        }
    }
}

/// How each step writes its values, and what it stands on. Said of each: those
/// over the first hear nothing said of the stack.
private struct AddPage: ViewModifier {
    func body(content: Content) -> some View { content.labeledContentStyle(ValueRow()).sheetPage(cards: true) }
}

/// A step over the first one.
private struct AddStep: View {
    let step: Adding.Step
    @Environment(Fleet.self) private var fleet

    var body: some View {
        switch step {
        case .review: ReviewStep()
        case .confirm: ConfirmStep()
        case .address: AddressStep()
        case .advanced: AdvancedStep()
        case .signIn(let id):
            if let host = fleet.computers.first(where: { $0.id == id }) {
                SignIn(computer: host, added: true) { fleet.adding.end(with: host, in: fleet) }
            } else {
                ContentUnavailableView("This computer was removed", systemImage: MoreRow.computers.symbol)
            }
        case .tailscale: TailnetPage(fromList: true)
        }
    }
}

/// Adding a computer over a page that stands in a sheet: that page is there
/// again behind it. Said of what the sheet holds, once in each.
private struct AddsOver: ViewModifier {
    @Environment(Fleet.self) private var fleet

    func body(content: Content) -> some View {
        content.sheet(
            isPresented: Binding(
                get: { fleet.adding.over && !fleet.locked },
                // The app lock takes it away too: it is there again after it.
                set: { if !$0, !fleet.locked { fleet.adding.over = false } })
        ) { AddSheet().overSheet() }
    }
}

/// What a sheet over another one looks like: as the window's own, and covered
/// as that is while the app is locked or lies behind another.
private struct OverSheet: ViewModifier {
    @Environment(Fleet.self) private var fleet
    @Environment(Preferences.self) private var preferences
    @Environment(\.theme) private var theme
    @Environment(\.scenePhase) private var phase

    func body(content: Content) -> some View {
        content
            .sheetGround(theme.raisedSheet)
            .tint(Color.primary)
            .preferredColorScheme(theme.isDark ? .dark : .light)
            .presentationDragIndicator(.visible)
            .privacySensitive()
            .overlay { if fleet.locked || phase != .active && preferences.lock { theme.backdrop.ignoresSafeArea() } }
    }
}

extension View {
    /// Lets a computer be added over this page, which stands in a sheet.
    func addsOver() -> some View { modifier(AddsOver()) }
    /// Said of what a sheet holds that opens over another.
    func overSheet() -> some View { modifier(OverSheet()) }
}

// MARK: - An address

/// The address of a computer, and what is asked for with it. It is added as
/// it is written, and its sign-in follows. Of one that is there already by
/// another way only that is asked which leads to it.
struct AddressStep: View {
    @Environment(Fleet.self) private var fleet
    @FocusState private var field: ConnectionField?
    @State private var details = false

    private var adding: Adding { fleet.adding }
    /// The computer that is there already.
    private var wanted: Computer? { adding.wanted.flatMap { id in fleet.computers.first { $0.id == id } } }

    var body: some View {
        @Bindable var adding = fleet.adding
        ScrollViewReader { reader in
            Form {
                AddressRows(
                    profile: $adding.profile, port: $adding.port, field: $field, details: $details,
                    issue: adding.edited.saveIssue, asked: adding.asked, known: adding.wanted != nil
                ) {
                    field = nil
                    adding.path.append(.advanced)
                }
                if let problem = adding.problem {
                    Section {
                        Text(verbatim: problem).foregroundStyle(Ink.failedText).accessibilityIdentifier("add-problem")
                    }
                }
                if let name = adding.coded {
                    Section {
                        Button("Scan a Code", systemImage: AddWay.scan.symbol) { adding.turn(to: .scan) }
                            .foregroundStyle(Color.primary).accessibilityIdentifier("computer-pair")
                    } footer: {
                        Text(
                            "Its address may not be enough to reach \(name). With the code it shows, no password is needed."
                        )
                        .foregroundStyle(Ink.secondary)
                    }
                }
            }
            .scrollDismissesKeyboard(.interactively)
            .keeps(field, inSightOf: reader)
        }
        .pageFoot(cards: true) { foot }
        .navigationTitle(adding.wanted == nil ? AddWay.address.title : "Address")
        .navigationBarTitleDisplayMode(.inline)
        .barSubtitle(wanted.map { fleet.computerName($0) })
        .onAppear(perform: begin)
    }

    /// The first thing that is still to be written has the keys: the address,
    /// or the account on one that was found.
    private func begin() {
        if adding.edited.special { details = true }
        guard field == nil, adding.added == nil else { return }
        let endpoint = adding.edited.endpoint
        if endpoint.host.isEmpty { field = .address } else if endpoint.user.isEmpty { field = .user }
    }

    /// One that is there already is opened, not added a second time.
    @ViewBuilder private var foot: some View {
        if adding.asked, let known = adding.known(in: fleet) {
            VStack(spacing: 0) {
                Text("Already saved as \(known.profile.name).").font(.subheadline).foregroundStyle(Ink.secondary)
                    .multilineTextAlignment(.center).padding(.horizontal, Measure.margin).padding(.top, 6)
                    .accessibilityIdentifier("computer-known")
                MainAction("Open Computer") { fleet.leaveAdding(for: known) }
                    .accessibilityIdentifier("computer-open")
            }
        } else {
            MainAction(adding.wanted == nil ? "Add" : "Continue", action: add)
                .disabled(adding.edited.endpoint.host.isEmpty).accessibilityIdentifier("save-computer")
        }
    }

    private func add() {
        if let issue = adding.add(in: fleet) { field = issue.field } else { field = nil }
    }
}

extension Fleet {
    /// Leaves adding for the page of a computer that is there already.
    func leaveAdding(for host: Computer) {
        adding.over = false
        panel = .connection(host.id)
    }
}

/// How a new computer is reached where its address alone does not do.
private struct AdvancedStep: View {
    @Environment(Fleet.self) private var fleet

    var body: some View {
        @Bindable var adding = fleet.adding
        AdvancedConnection(profile: $adding.profile, new: true)
    }
}
