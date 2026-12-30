import MoonshipBridge
import SwiftUI

// The profiles of a computer's browser on this phone (ADR-0088): the mark at
// the head of a page's address, whose menu has the page in another one at a
// press, and the pages that say which agents may use each.

/// What stands for a profile before its name: the first letter of one of the
/// person's on its colour, a head for Default, glasses for Private. The window
/// draws the same.
struct PageProfileMark: View {
    let profile: BrowserProfiles.Profile
    var size: CGFloat = 22

    static func letter(_ profile: BrowserProfiles.Profile) -> String { profile.name.prefix(1).uppercased() }
    static func symbol(_ profile: BrowserProfiles.Profile) -> String {
        profile.id == BrowserProfiles.secret ? "eyeglasses" : "person.crop.circle"
    }

    var body: some View {
        Group {
            if profile.isOwn {
                Text(verbatim: Self.letter(profile))
                    .font(.system(size: size * 0.58, weight: .bold, design: .rounded)).foregroundStyle(.white)
                    .frame(width: size, height: size)
                    .background(Color(rgb: BrowserProfiles.colours[profile.colour ?? 0]), in: .rect(cornerRadius: size * 0.3))
            } else {
                // Glasses are wider than they are high: none stands wider than a mark does.
                Image(systemName: Self.symbol(profile)).resizable().scaledToFit().foregroundStyle(Ink.secondary)
                    .frame(width: size * 0.92, height: size * 0.92)
                    .frame(width: size, height: size)
            }
        }
        .accessibilityHidden(true)
    }

    /// The same in a menu, which draws every sign in its own ink but a picture.
    @MainActor static func picture(_ profile: BrowserProfiles.Profile) -> Image {
        guard profile.isOwn else { return Image(systemName: symbol(profile)) }
        let side = CGSize(width: 22, height: 22)
        let words = NSAttributedString(
            string: letter(profile),
            attributes: [
                .font: UIFont.systemFont(ofSize: 13, weight: .bold), .foregroundColor: UIColor.white,
            ])
        let picture = UIGraphicsImageRenderer(size: side).image { _ in
            UIColor(Color(rgb: BrowserProfiles.colours[profile.colour ?? 0])).setFill()
            UIBezierPath(roundedRect: CGRect(origin: .zero, size: side), cornerRadius: 6.5).fill()
            let room = words.size()
            words.draw(at: CGPoint(x: (side.width - room.width) / 2, y: (side.height - room.height) / 2))
        }
        return Image(uiImage: picture.withRenderingMode(.alwaysOriginal))
    }
}

/// How profiles and what is set of them are called.
@MainActor enum PageProfileWords {
    /// The two that are always there are called in the phone's language.
    static func name(_ profile: BrowserProfiles.Profile, bundle: Bundle = .main) -> String {
        switch profile.id {
        case BrowserProfiles.standard: String(localized: "Default", bundle: bundle)
        case BrowserProfiles.secret: String(localized: "Private", bundle: bundle)
        default: profile.name
        }
    }

    /// The person's own between the two that are always there.
    static func ordered(_ list: BrowserProfiles) -> [BrowserProfiles.Profile] {
        [list[BrowserProfiles.standard]].compactMap(\.self) + list.profiles.filter(\.isOwn)
            + [list[BrowserProfiles.secret]].compactMap(\.self)
    }

    /// Through which computer a page comes, and in which profile where that is not Default.
    static func way(_ computer: String, _ profile: BrowserProfiles.Profile?, bundle: Bundle = .main) -> String {
        guard let profile, profile.id != BrowserProfiles.standard else {
            return String(localized: "Through \(computer)", bundle: bundle)
        }
        return "\(name(profile, bundle: bundle)) · \(computer)"
    }

    /// Which agents may use it, by the names of their accounts.
    static func agents(
        _ agents: BrowserProfiles.Agents, of accounts: [AgentProfile], bundle: Bundle = .main
    ) -> String {
        let named = { (ones: [AgentProfile]) in ones.map(\.title).formatted(.list(type: .and)) }
        let may = accounts.filter { agents.has($0.id) }
        if may.isEmpty { return String(localized: "No agent", bundle: bundle) }
        guard agents.later else { return named(may) }
        let not = accounts.filter { !agents.has($0.id) }
        return not.isEmpty
            ? String(localized: "Every agent", bundle: bundle)
            : String(localized: "Every agent but \(named(not))", bundle: bundle)
    }

    /// Whether what was written can be a name.
    static func takes(_ name: String) -> Bool {
        !name.allSatisfy(\.isWhitespace) && name.count <= BrowserProfiles.longest
    }
}

extension Computer {
    /// The accounts of its agents, as the profiles know them.
    var pageAgents: [AgentProfile] { agentProfiles ?? [] }

    func letAgent(_ key: String, use profile: BrowserProfiles.Profile, _ on: Bool) {
        Task { await changePageProfiles(.browser(profile.agents.with(key, on), use: profile.id)) }
    }
}

// MARK: - At the address

/// The profile that the page in sight is in, or the next one opens in, at the
/// head of its address: a press shows those that it can be in instead. Nothing
/// where the computer tells of none.
struct PageProfileSwitch: View {
    let host: Computer
    let browser: Browser
    /// Asks how a new one is called, and shows what is set of them.
    let new: () -> Void
    let all: () -> Void
    /// There is something to choose from.
    var shown: Bool { host.pageProfiles.list != nil }

    var body: some View {
        if let list = host.pageProfiles.list, let now = list[browser.profile] ?? list[BrowserProfiles.standard] {
            Menu {
                PageProfileChoices(host: host, browser: browser, new: new, all: all).equatable()
            } label: {
                PageProfileMark(profile: now).frame(width: 42, height: Measure.target).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text("Browser Profile"))
            .accessibilityValue(Text(verbatim: PageProfileWords.name(now)))
            .accessibilityIdentifier("browser-profile")
        }
    }
}

/// The profiles, and what is to be said of the one that is chosen. Kept apart
/// from what changes around it: an open menu closes when it is built anew.
private struct PageProfileChoices: View, Equatable {
    let host: Computer
    let browser: Browser
    let new: () -> Void
    let all: () -> Void

    nonisolated static func == (one: Self, other: Self) -> Bool {
        one.host === other.host && one.browser === other.browser
    }

    var body: some View {
        if let list = host.pageProfiles.list {
            Section {
                ForEach(PageProfileWords.ordered(list)) { profile in
                    Toggle(isOn: Binding(get: { browser.profile == profile.id }, set: { _ in browser.use(profile.id) })) {
                        Label {
                            Text(verbatim: PageProfileWords.name(profile))
                        } icon: {
                            PageProfileMark.picture(profile)
                        }
                    }
                    .accessibilityIdentifier("browser-profile-" + profile.id)
                }
            }
            if let now = list[browser.profile] {
                Section {
                    project(now, of: list)
                    agents(now)
                }
                .disabled(!host.canInteract)
            }
            Section {
                Button("New Profile…", systemImage: "plus", action: new)
                    .disabled(!host.canInteract || list.profiles.filter(\.isOwn).count >= BrowserProfiles.most)
                    .accessibilityIdentifier("browser-profile-new")
                Button("Browser Profiles…", systemImage: "person.2", action: all)
                    .accessibilityIdentifier("browser-profiles")
            }
        }
    }

    /// Said where it would change something, and where it was said.
    @ViewBuilder private func project(_ now: BrowserProfiles.Profile, of list: BrowserProfiles) -> some View {
        if now.id != BrowserProfiles.secret, let root = host.pageProject(of: host.selected) {
            let on = list.projects[root] == now.id
            if on || list.opening(in: root) != now.id {
                Toggle(
                    "Use \(PageProfileWords.name(now)) for This Project", systemImage: "folder",
                    isOn: Binding(
                        get: { on },
                        set: { on in
                            Task { await host.changePageProfiles(.browser("project", root, on ? now.id : "")) }
                        }))
            }
        }
    }

    @ViewBuilder private func agents(_ now: BrowserProfiles.Profile) -> some View {
        let accounts = host.pageAgents.filter { !$0.hidden }
        if !accounts.isEmpty {
            Menu("Agents That May Use It", systemImage: "sparkles") {
                ForEach(accounts) { account in
                    Toggle(
                        isOn: Binding(
                            get: { now.agents.has(account.id) }, set: { host.letAgent(account.id, use: now, $0) })
                    ) { Text(verbatim: account.title) }
                }
                .menuActionDismissBehavior(.disabled)
            }
        }
    }
}

/// Asks how a new profile is called, and hands on the one that was made.
struct NamesPageProfile: ViewModifier {
    let host: Computer
    @Binding var asks: Bool
    var made: (String) -> Void = { _ in }
    @State private var name = ""

    func body(content: Content) -> some View {
        content
            .nameAlert(
                Text("New Profile"), item: Binding(get: { asks ? host.id : nil }, set: { if $0 == nil { asks = false } }),
                text: $name, prompt: Text("Name"), confirm: Text("Create"),
                message: Text("Its pages have sign-ins of their own."), confirmID: "browser-profile-create",
                takes: PageProfileWords.takes
            ) { _, name in
                Task { if let id = await host.changePageProfiles(.browser("add", name))?.made { made(id) } }
            }
            .onChange(of: asks) { if asks { name = "" } }
    }
}

// MARK: - What is set of them

/// The profiles as a sheet over the browser.
struct PageProfilesSheet: View {
    let host: Computer
    @State private var pages = MorePages()

    var body: some View {
        MoreStack(pages: pages) { PageProfilesPage(host: host).closesSheet() }
            .presentationDragIndicator(.visible)
    }
}

/// The profiles of a computer's browser: each with the agents that may use it.
struct PageProfilesPage: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet
    @State private var asks = false

    var body: some View {
        Form {
            if let list = host.pageProfiles.list {
                Section {
                    ForEach(PageProfileWords.ordered(list)) { profile in
                        NavigationLink(value: MoreRoute.pageProfile(host.id, profile.id)) { row(profile) }
                            .accessibilityIdentifier("page-profile-" + profile.id)
                    }
                    Button("New Profile…") { asks = true }
                        .disabled(!host.canInteract || list.profiles.filter(\.isOwn).count >= BrowserProfiles.most)
                        .accessibilityIdentifier("page-profile-new")
                } footer: {
                    Text("The pages of each keep sign-ins of their own, on this phone apart from those on \(fleet.computerName(host)).")
                }
                PageProfileRefused(host: host)
            }
        }
        .accessibilityIdentifier("page-profiles")
        .overlay {
            if host.pageProfiles.list == nil {
                CardsGround()
                ContentUnavailableView(
                    "No profiles yet", systemImage: "person.2",
                    description: Text("They come with a newer Moonship on \(fleet.computerName(host)).")
                        .foregroundStyle(Ink.secondary))
            }
        }
        .modifier(NamesPageProfile(host: host, asks: $asks))
        .navigationTitle("Browser Profiles").navigationBarTitleDisplayMode(.inline)
        .barSubtitle(fleet.computerName(host))
        .task(id: host.connectionID) { await read() }
    }

    private func read() async {
        async let accounts: Void = host.readProfiles()
        async let profiles: Void = host.readPageProfiles()
        _ = await (accounts, profiles)
    }

    private func row(_ profile: BrowserProfiles.Profile) -> some View {
        HStack(spacing: 12) {
            PageProfileMark(profile: profile, size: 28)
            VStack(alignment: .leading, spacing: 2) {
                Text(verbatim: PageProfileWords.name(profile))
                Text(verbatim: PageProfileWords.agents(profile.agents, of: host.pageAgents))
                    .font(.subheadline).foregroundStyle(Ink.secondary)
            }
            // The lines between the rows begin at the words, not at the letter of a mark.
            .alignmentGuide(.listRowSeparatorLeading) { $0[.leading] }
        }
        .accessibilityElement(children: .combine)
    }
}

/// Why the last change did not go through, in the computer's words.
private struct PageProfileRefused: View {
    let host: Computer

    var body: some View {
        if let why = host.pageProfiles.refusal {
            Section { Text(verbatim: why).foregroundStyle(Ink.failedText) }
                .accessibilityIdentifier("page-profile-refused")
        }
    }
}

/// One of them: its name and colour, which agents may use it and which always
/// do, and which pages open in it.
struct PageProfilePage: View {
    let host: Computer
    let id: String
    @Environment(Fleet.self) private var fleet
    @Environment(\.morePages) private var pages
    @State private var renaming = false
    @State private var name = ""
    @State private var clearing = false
    @State private var deleting = false

    var body: some View {
        Group {
            if let list = host.pageProfiles.list, let profile = list[id] {
                Form {
                    if profile.isOwn { look(profile) }
                    agents(profile)
                    pagesOf(profile, list)
                    PageProfileRefused(host: host)
                    if id != BrowserProfiles.secret { ends(profile) }
                }
                .disabled(!host.canInteract)
                .navigationTitle(Text(verbatim: PageProfileWords.name(profile)))
            } else {
                ContentUnavailableView("This profile was deleted", systemImage: "person.2")
            }
        }
        .accessibilityIdentifier("page-profile")
        .navigationBarTitleDisplayMode(.inline)
    }

    private func change(_ words: String...) {
        Task { await host.changePageProfiles(.profiles(["browser"] + words)) }
    }

    // MARK: How it looks

    private func look(_ profile: BrowserProfiles.Profile) -> some View {
        Section {
            Button {
                name = profile.name
                renaming = true
            } label: {
                WayRow(name: "Name") { Text(verbatim: profile.name).lineLimit(1) }
            }
            .buttonStyle(.plain).accessibilityIdentifier("page-profile-name")
            .nameAlert(
                Text("Rename Profile"), item: Binding(get: { renaming ? id : nil }, set: { if $0 == nil { renaming = false } }),
                text: $name, prompt: Text("Name"), confirm: Text("Rename"), confirmID: "page-profile-rename",
                takes: PageProfileWords.takes
            ) { _, name in change("rename", id, name) }
            HStack(spacing: 0) {
                ForEach(BrowserProfiles.colours.indices, id: \.self) { number in
                    Button {
                        change("colour", id, String(number))
                    } label: {
                        Circle().fill(Color(rgb: BrowserProfiles.colours[number])).frame(width: 26, height: 26)
                            .overlay {
                                if profile.colour == number {
                                    Image(systemName: "checkmark").font(.system(size: 13, weight: .bold)).foregroundStyle(.white)
                                }
                            }
                            .frame(maxWidth: .infinity, minHeight: 36).contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(Text("Colour \(number + 1)"))
                    .accessibilityAddTraits(profile.colour == number ? .isSelected : [])
                }
            }
        }
    }

    // MARK: Its agents

    private func agents(_ profile: BrowserProfiles.Profile) -> some View {
        let accounts = host.pageAgents
        return Section {
            ForEach(accounts) { account in
                Toggle(
                    isOn: Binding(get: { profile.agents.has(account.id) }, set: { host.letAgent(account.id, use: profile, $0) })
                ) {
                    HStack(spacing: 12) {
                        ProfileTile(profile: account, size: 28)
                        Text(verbatim: account.title)
                    }
                }
                .accessibilityIdentifier("page-profile-agent-" + account.id)
            }
            Toggle(
                isOn: Binding(
                    get: { profile.agents.later },
                    set: { on in
                        let next = profile.agents.with(later: on, known: accounts.map(\.id))
                        Task { await host.changePageProfiles(.browser(next, use: id)) }
                    })
            ) { accounts.isEmpty ? Text("Every agent") : Text("Agents you add later") }
            .accessibilityIdentifier("page-profile-later")
        } header: {
            CardTitle("Agents That May Use It")
        } footer: {
            Text("They open pages in this profile, and see and use those that are open in it. The others hear that it is not for them.")
        }
        .toggleStyle(GreenSwitch())
    }

    // MARK: Its pages

    @ViewBuilder private func pagesOf(_ profile: BrowserProfiles.Profile, _ list: BrowserProfiles) -> some View {
        let accounts = host.pageAgents
        Section {
            if id != BrowserProfiles.secret {
                Toggle(
                    "Open New Pages in It",
                    isOn: Binding(
                        get: { list.newPages == id },
                        set: { change("new-pages", $0 ? id : BrowserProfiles.standard) })
                )
                .toggleStyle(GreenSwitch())
                // Default is left by choosing another one.
                .disabled(id == BrowserProfiles.standard && list.newPages == id)
                .accessibilityIdentifier("page-profile-new-pages")
                several(
                    "Projects", projects.map { ($0.root, $0.name) }, chosen: { list.projects[$0] == id }
                ) { root, on in change("project", root, on ? id : "") }
            }
            several("Agents", accounts.map { ($0.id, $0.title) }, chosen: { list.opens[$0] == id }) { key, on in
                change("opens", key, on ? id : "")
            }
        } header: {
            CardTitle("Always Here")
        } footer: {
            Text("A project’s pages open in its profile, and an agent’s in its own, whatever the project says.")
        }
    }

    private var projects: [(root: String, name: String)] {
        host.projects.told.compactMap { group in
            group.primary.map { ($0.root, host.projects.projectName(group)) }
        }
    }

    /// Several of a list, each chosen or not, by their names at the row's end.
    @ViewBuilder private func several(
        _ name: LocalizedStringKey, _ all: [(id: String, name: String)], chosen: @escaping (String) -> Bool,
        choose: @escaping (String, Bool) -> Void
    ) -> some View {
        if !all.isEmpty {
            let here = all.filter { chosen($0.id) }.map(\.name)
            Menu {
                ForEach(all, id: \.id) { one in
                    Toggle(isOn: Binding(get: { chosen(one.id) }, set: { choose(one.id, $0) })) { Text(verbatim: one.name) }
                }
                .menuActionDismissBehavior(.disabled)
            } label: {
                WayRow(name: name, sign: "chevron.up.chevron.down") {
                    if here.isEmpty { Text("None") } else { Text(verbatim: here.formatted(.list(type: .and))).lineLimit(2) }
                }
            }
            .buttonStyle(.plain)
        }
    }

    // MARK: Letting it go

    private func ends(_ profile: BrowserProfiles.Profile) -> some View {
        let (called, computer) = (PageProfileWords.name(profile), fleet.computerName(host))
        return Section {
            Button("Sign Out on This Phone…") { clearing = true }
                .disabled(!host.pageProfiles.keeps(id)).accessibilityIdentifier("page-profile-clear")
                .askBeside(
                    Text("Sign out of the sites in \(called)?"), isPresented: $clearing,
                    message: Text("What its pages kept on this phone goes, and those that are open close. \(computer) keeps its own.")
                ) {
                    Button("Sign Out", role: .destructive) { host.clearPages(of: id) }
                        .accessibilityIdentifier("page-profile-clear-now")
                }
            if profile.isOwn {
                Button("Delete Profile…", role: .destructive) { deleting = true }
                    .accessibilityIdentifier("page-profile-delete")
                    .askBeside(
                        Text("Delete \(called)?"), isPresented: $deleting,
                        message: Text("Its pages close and its sign-ins go, on \(computer) and on this phone.")
                    ) {
                        Button("Delete", role: .destructive) {
                            Task {
                                if await host.changePageProfiles(.browser("remove", id)) != nil {
                                    pages?.close(.pageProfile(host.id, id))
                                }
                            }
                        }
                        .accessibilityIdentifier("page-profile-delete-now")
                    }
            }
        }
    }
}
