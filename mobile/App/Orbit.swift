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

struct Welcome: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    var computer: Computer?

    private var settings: some View {
        Button {
            fleet.panel = .settings
        } label: {
            Image(systemName: "gearshape").font(.title3).frame(width: 44, height: 44)
                .contentShape(.circle)
        }
        .buttonStyle(.plain).glassEffect()
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .accessibilityLabel("Settings")
        .accessibilityIdentifier("welcome-settings")
        .accessibilityShowsLargeContentViewer { Label("Settings", systemImage: "gearshape") }
    }

    private func identity(short: Bool, compact: Bool = false) -> some View {
        VStack(spacing: short ? 5 : 10) {
            MoonMark().frame(width: short ? 76 : type.isAccessibilitySize ? 92 : 160)
                .accessibilityHidden(true)
            Text("Moonship")
                .font(.system(.largeTitle, design: .rounded, weight: .bold)).tracking(-0.9)
                .lineLimit(1).minimumScaleFactor(0.67).accessibilityAddTraits(.isHeader)
            let subtitle: LocalizedStringKey =
                computer == nil ? "Add the computer your agents run on." : "Connect to your computer"
            if !compact || type < .accessibility3 {
                Text(subtitle)
                    .font(.body).foregroundStyle(theme.muted)
                    .fixedSize(horizontal: false, vertical: true)
                    .multilineTextAlignment(.center)
                    .frame(maxWidth: 294)
            }
        }
        .padding(.horizontal, type.isAccessibilitySize ? 12 : 24)
    }

    private func option(
        _ title: LocalizedStringKey, _ icon: String, _ hint: LocalizedStringKey, action: @escaping () -> Void
    ) -> some View {
        Button(action: action) { optionLabel(title, icon, hint) }
            .buttonStyle(.plain).accessibilityLabel(Text(title)).accessibilityHint(Text(hint))
    }

    private func optionLabel(_ title: LocalizedStringKey, _ icon: String, _ hint: LocalizedStringKey) -> some View {
            HStack(spacing: 14) {
                if !type.isAccessibilitySize {
                    Image(systemName: icon).font(.title3).foregroundStyle(.primary)
                        .frame(width: 26).accessibilityHidden(true)
                }
                VStack(alignment: .leading, spacing: 3) {
                    Text(title).font(.body.weight(.medium))
                    if type < .accessibility3 {
                        Text(hint).font(.subheadline).foregroundStyle(theme.muted)
                    }
                }
                .fixedSize(horizontal: false, vertical: true)
                .multilineTextAlignment(.leading)
                Spacer(minLength: 0)
                if !type.isAccessibilitySize {
                    Image(systemName: "chevron.forward").font(.caption.weight(.semibold))
                        .foregroundStyle(.tertiary).accessibilityHidden(true)
                }
            }
            .frame(maxWidth: .infinity, minHeight: 48, alignment: .leading)
            .padding(.horizontal, 16).padding(.vertical, 10).contentShape(.rect)
    }

    private func credentials(_ computer: Computer) -> some View {
        HStack(spacing: 12) {
            if !type.isAccessibilitySize {
                Image(systemName: "laptopcomputer").font(.title2).foregroundStyle(theme.tint)
            }
            VStack(alignment: .leading, spacing: 3) {
                Text(verbatim: computer.profile.name).font(.headline).lineLimit(2)
                Text(verbatim: computer.profile.accountLabel)
                    .font(.system(.footnote, design: .monospaced)).foregroundStyle(theme.muted)
                    .textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 0)
            if computer.profile.directAccess != nil {
                Image(systemName: "lock.shield").foregroundStyle(theme.tint).accessibilityLabel("Moonship Direct")
            } else if !computer.profile.endpoint.fingerprints.isEmpty {
                Image(systemName: "lock.shield").foregroundStyle(theme.tint).accessibilityLabel("Pinned host key")
            }
        }
        .padding(16).background(.ultraThinMaterial, in: .rect(cornerRadius: 20))
    }

    private var actions: some View {
        VStack(spacing: 14) {
            if let computer { credentials(computer) }
            if computer != nil {
                Button {
                    if let computer {
                        fleet.panel = .login(computer.id)
                    } else {
                        fleet.panel = .computer(nil)
                    }
                } label: {
                    let title: LocalizedStringKey = computer == nil ? "Add a computer" : "Sign in with SSH"
                    Group {
                        if type.isAccessibilitySize {
                            Text(title)
                        } else {
                            Label(title, systemImage: computer == nil ? "plus" : "key.fill")
                        }
                    }
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, minHeight: 28)
                }
                .prominentAction().controlSize(.large)
                .accessibilityIdentifier(computer == nil ? "add-first-computer" : "sign-in-ssh")
            }
            VStack(spacing: 0) {
                if computer != nil {
                    option("Manage computers", "laptopcomputer", "Connections and sign-in") {
                        fleet.panel = .connections
                    }
                } else {
                    // Two ways first (0.31); SSH, keys and fingerprints behind the third.
                    option(
                        "Scan the Code on Your Computer", "qrcode.viewfinder",
                        "In Moonship there: Settings › Computers and Phones › Connect a Phone…"
                    ) {
                        fleet.panel = .pairing
                    }
                    .accessibilityIdentifier("welcome-pair")
                    Divider().padding(.leading, type.isAccessibilitySize ? 16 : 56)
                    option("Type the Code", "keyboard", "Copy Code there, then paste it here") {
                        fleet.panel = .pairingCode
                    }
                    Divider().padding(.leading, type.isAccessibilitySize ? 16 : 56)
                    Menu {
                        Button("Find One Nearby", systemImage: "dot.radiowaves.left.and.right") { fleet.panel = .discover }
                            .accessibilityIdentifier("discover-computers")
                        Button("Enter an Address (SSH)", systemImage: "network") { fleet.panel = .computer(nil) }
                    } label: {
                        optionLabel("Connect Another Way (SSH)…", "network", "Nearby, or an address, an account and a key")
                    }
                    .buttonStyle(.plain)
                    .accessibilityIdentifier("add-first-computer")
                }
            }
            .background(.ultraThinMaterial, in: .rect(cornerRadius: 23))
            .overlay { RoundedRectangle(cornerRadius: 23).strokeBorder(.primary.opacity(0.075)) }
        }
        .frame(maxWidth: 370)
        .padding(.horizontal, type.isAccessibilitySize ? 14 : 22)
    }

    private func column<Content: View>(@ViewBuilder content: () -> Content) -> some View {
        ScrollView {
            content().padding(.vertical, 14).frame(maxWidth: .infinity)
        }
        .scrollBounceBehavior(.basedOnSize)
        .defaultScrollAnchor(.top, for: .sizeChanges)
        .defaultScrollAnchor(.center, for: .alignment)
    }

    var body: some View {
        ZStack {
            Horizon()
            VStack(alignment: .trailing, spacing: 0) {
                settings.padding(.horizontal, 16).padding(.vertical, 10)
                GeometryReader { space in
                    let size = space.size
                    let division = DisplayDivision.active(in: space, minimum: CGSize(width: 224, height: 138))
                    let short = size.height < (computer == nil && size.width < 580 ? 630 : 520)
                    let separate =
                        (size.width >= 740 && size.width >= size.height * 0.90) || (short && size.width >= 580)
                    if let division {
                        let layout =
                            division.horizontal
                            ? AnyLayout(HStackLayout(spacing: 0)) : AnyLayout(VStackLayout(spacing: 0))
                        layout {
                            column { identity(short: short || !division.horizontal) }
                                .frame(
                                    width: division.horizontal ? division.firstEnd : nil,
                                    height: division.horizontal ? nil : division.firstEnd)
                            Color.clear.frame(
                                width: division.horizontal ? division.secondStart - division.firstEnd : nil,
                                height: division.horizontal ? nil : division.secondStart - division.firstEnd
                            )
                            .allowsHitTesting(false)
                            column { actions }
                        }
                    } else if separate {
                        HStack(spacing: 0) {
                            column { identity(short: short) }
                            column { actions }
                        }.frame(maxWidth: 900).frame(maxWidth: .infinity)
                    } else {
                        column {
                            VStack(spacing: short ? 16 : 30) {
                                identity(short: short, compact: true)
                                actions
                            }
                            .padding(.bottom, short || type.isAccessibilitySize ? 0 : 44)
                        }
                    }
                }
                .clipped()
            }
        }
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
