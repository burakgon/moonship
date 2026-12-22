import SwiftUI

struct Horizon: View {
    @Environment(\.theme) private var theme
    var body: some View {
        ZStack {
            theme.backdrop
            RadialGradient(
                colors: [Color(rgb: 0x6876ff).opacity(theme.isDark ? 0.25 : 0.14), .clear],
                center: UnitPoint(x: 0.48, y: 0.32), startRadius: 0, endRadius: 410)
            Canvas { context, size in
                let center = CGPoint(x: size.width / 2, y: size.height * 0.33)
                for i in 0..<88 {
                    let x = CGFloat((i * i * 307 + i * 43) % 997) / 997
                    let y = CGFloat((i * 79 + 23) % 163) / 163
                    let diameter: CGFloat = i % 11 == 0 ? 2.4 : 1.2
                    let dot = CGRect(x: x * size.width, y: y * size.height, width: diameter, height: diameter)
                    context.fill(Path(ellipseIn: dot), with: .color(theme.tint.opacity(y < 0.52 ? 0.42 : 0.15)))
                }
                context.translateBy(x: center.x, y: center.y)
                context.rotate(by: .degrees(-21))
                for radius: CGFloat in [230, 338, 478] {
                    let rect = CGRect(x: -radius, y: -radius * 0.37, width: radius * 2, height: radius * 0.74)
                    context.stroke(Path(ellipseIn: rect), with: .color(theme.tint.opacity(0.085)), lineWidth: 0.7)
                }
            }
            .accessibilityHidden(true)
        }
        .ignoresSafeArea()
    }
}

extension Fleet {
    /// The one computer there is, where it needs its person before it has
    /// anything to show.
    var unopened: Computer? {
        guard computers.count == 1, let current, current.state == .login, current.layout.rows.isEmpty else {
            return nil
        }
        return current
    }

    /// The page that welcomes is in front: there is nothing to write on it.
    var welcomes: Bool { computers.isEmpty || unopened != nil }
}

/// The page of a window that has nothing to show yet. On a new phone: what
/// this is, and the four ways to add a computer. With one computer that needs
/// its person before its work can be shown: that computer, and what it needs.
struct Welcome: View {
    var computer: Computer?
    @Environment(Fleet.self) private var fleet
    /// Where the page lies across the fold of a half opened screen.
    @State private var division: DisplayDivision?

    /// Its pairing has run out: a new code is the short way back.
    private var expired: Bool { computer.map { DirectStand($0.profile) == .expired } ?? false }

    var body: some View {
        NavigationStack {
            ZStack {
                Color(uiColor: .systemGroupedBackground).ignoresSafeArea()
                if let division { parted(division) } else { list(under: true).frame(maxWidth: 600) }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .onGeometryChange(for: DisplayDivision?.self) {
                DisplayDivision.active(in: $0, minimum: CGSize(width: 224, height: 138))
            } action: {
                division = $0
            }
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Settings", systemImage: "gearshape") { fleet.panel = .settings }
                        .accessibilityIdentifier("welcome-settings")
                }
            }
        }
    }

    /// The name on one side of the fold, what can be done on the other.
    private func parted(_ division: DisplayDivision) -> some View {
        let beside = division.horizontal
        let layout = beside ? AnyLayout(HStackLayout(spacing: 0)) : AnyLayout(VStackLayout(spacing: 0))
        let fold = division.secondStart - division.firstEnd
        return layout {
            ScrollView {
                heading.padding(.horizontal, 2 * Measure.margin).padding(.vertical, 28)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            .scrollBounceBehavior(.basedOnSize)
            .defaultScrollAnchor(beside ? .top : .bottom, for: .alignment)
            .frame(width: beside ? division.firstEnd : nil, height: beside ? nil : division.firstEnd)
            Color.clear.frame(width: beside ? fold : nil, height: beside ? nil : fold).allowsHitTesting(false)
            list(under: false)
        }
    }

    private var heading: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(verbatim: "Moonship").font(.largeTitle.bold()).foregroundStyle(Color.primary)
                .lineLimit(1).minimumScaleFactor(0.6).accessibilityAddTraits(.isHeader)
            Text(line).font(.body).foregroundStyle(Ink.secondary).fixedSize(horizontal: false, vertical: true)
        }
        .textCase(nil)
    }

    private var line: LocalizedStringKey {
        if computer == nil { return "Add the computer your agents run on." }
        return expired
            ? "This phone’s access to your computer has run out. Scan a new code there."
            : "Sign in to your computer to see its work."
    }

    private func list(under name: Bool) -> some View {
        List {
            Section {
                if let computer { row(of: computer) } else { ForEach(AddWay.allCases) { row($0) } }
            } header: {
                if name { heading.padding(.top, 28).padding(.bottom, 14) }
            }
            if let computer {
                Section {
                    if expired { signIn(computer) } else { row(.scan) }
                    row("Computers", "Add another, or change this one", symbol: MoreRow.computers.symbol) {
                        fleet.panel = .connections
                    }
                    .accessibilityIdentifier("welcome-computers")
                }
            }
        }
        .listStyle(.insetGrouped).scrollBounceBehavior(.basedOnSize)
        .pageFoot(cards: true) {
            VStack(spacing: 0) {
                DeliveredLine().padding(.horizontal, Measure.margin).padding(.bottom, Measure.gap)
                if let computer {
                    if expired {
                        MainAction(AddWay.scan.title) { fleet.addComputer(by: .scan) }
                            .accessibilityIdentifier(AddWay.scan.row)
                    } else {
                        MainAction("Sign In") { fleet.panel = .login(computer.id) }
                            .accessibilityIdentifier("sign-in-ssh")
                    }
                }
            }
        }
    }

    private func row(_ way: AddWay) -> some View {
        row(way.title, way.takes, symbol: way.symbol) { fleet.addComputer(by: way) }.accessibilityIdentifier(way.row)
    }

    private func signIn(_ computer: Computer) -> some View {
        row("Sign In", "Over SSH, with its password or a key", symbol: "key") { fleet.panel = .login(computer.id) }
            .accessibilityIdentifier("sign-in-ssh")
    }

    private func row(
        _ title: LocalizedStringKey, _ under: LocalizedStringKey, symbol: String, act: @escaping () -> Void
    ) -> some View {
        Button(action: act) {
            WelcomeRow(title: Text(title), under: Text(under).foregroundStyle(Ink.secondary), symbol: symbol)
        }
        .accessibilityLabel(Text(title)).accessibilityHint(Text(under))
    }

    /// The computer itself: its page says how it stands, and changes it.
    private func row(of computer: Computer) -> some View {
        Button {
            fleet.panel = .connection(computer.id)
        } label: {
            WelcomeRow(
                title: Text(verbatim: computer.profile.name),
                under: Text(verbatim: computer.profile.accountLabel).font(.subheadline.monospaced())
                    .foregroundStyle(Ink.secondary),
                symbol: ComputerStand.symbol(computer.profile.name))
        }
        .accessibilityIdentifier("welcome-computer")
    }
}

/// A row of this page: what it is, what it takes, and that it leads on. At
/// the largest sizes the words have all of it.
private struct WelcomeRow: View {
    let title, under: Text
    let symbol: String
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        HStack(spacing: 14) {
            if !type.isAccessibilitySize {
                Image(systemName: symbol).font(.title3).foregroundStyle(Ink.secondary).frame(width: 30)
                    .accessibilityHidden(true)
            }
            VStack(alignment: .leading, spacing: 3) {
                title.font(.body.weight(.medium)).foregroundStyle(Color.primary)
                under.font(.subheadline)
            }
            .multilineTextAlignment(.leading).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            if !type.isAccessibilitySize { WaySign() }
        }
        .padding(.vertical, 4).contentShape(.rect)
    }
}

struct StatusDot: View {
    var color: Color
    var body: some View {
        Circle().fill(color).frame(width: 7, height: 7)
            .padding(3).background(color.opacity(0.13), in: .circle)
    }
}

struct ToolIcon: View {
    let name: String
    let label: LocalizedStringKey
    /// For symbols without a plus of their own.
    var adds = false
    var body: some View {
        Image(systemName: name).font(.body.weight(.medium))
            .overlay(alignment: .bottomTrailing) {
                if adds {
                    Image(systemName: "plus.circle.fill").font(.caption2.weight(.bold))
                        .symbolRenderingMode(.palette).foregroundStyle(.background, .tint)
                        .offset(x: 5, y: 4).accessibilityHidden(true)
                }
            }
            .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
            .frame(width: 44, height: 44).contentShape(.rect)
            .accessibilityLabel(label)
            .accessibilityShowsLargeContentViewer { Label(label, systemImage: name) }
    }
}

/// Put the hit rectangle inside the button label so touches near the
/// edge of the visible control are delivered to its action.
struct IconAction: ButtonStyle {
    @Environment(\.isEnabled) private var enabled
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
            .frame(minWidth: 44, minHeight: 44).contentShape(.rect)
            .opacity(!enabled ? 0.38 : configuration.isPressed ? 0.5 : 1)
    }
}
