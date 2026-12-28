import SwiftUI

extension View {
    // On iPad the floating number pad intercepts the first tap outside
    // its popover, including taps on the form's primary action.
    func numericInput() -> some View {
        keyboardType(UIDevice.current.userInterfaceIdiom == .pad ? .numbersAndPunctuation : .numberPad)
    }
    func literalInput() -> some View { textInputAutocapitalization(.never).autocorrectionDisabled() }
}

/// Give large type the whole row. Keeping a leading symbol beside a long
/// translation can leave just one letter of a word on the following line.
struct FormActionLabel: LabelStyle {
    @Environment(\.dynamicTypeSize) private var type

    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 12) {
            if !type.isAccessibilitySize {
                configuration.icon.imageScale(.large).frame(width: 26).accessibilityHidden(true)
            }
            configuration.title.fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// A switch that is green when on, while the rest of the app is ink.
struct GreenSwitch: ToggleStyle {
    func makeBody(configuration: Configuration) -> some View {
        Toggle(configuration).toggleStyle(.switch).tint(.green)
    }
}

/// How something stands: a dot, and its words beside it. Where they take
/// several lines the dot keeps to the first.
struct StandLine: View {
    let dot: Color
    let words: String
    var ink = Ink.secondary
    @ScaledMetric private var scale: CGFloat = 1

    var body: some View {
        let (grown, middle) = (min(scale, 2), 5.5 * scale)
        let size = 7 * grown
        HStack(alignment: .firstTextBaseline, spacing: 6 * grown) {
            Circle().fill(dot).frame(width: size, height: size)
                .alignmentGuide(.firstTextBaseline) { $0[VerticalAlignment.center] + middle }
            Text(verbatim: words).foregroundStyle(ink)
        }
    }
}

/// The name over a card of a `Form`: as the system sets it, in an ink that
/// can be read on the light page, too.
struct CardTitle: View {
    let title: Text

    init(_ title: Text) { self.title = title }
    init(_ title: LocalizedStringKey) { self.title = Text(title) }

    var body: some View { title.foregroundStyle(Ink.secondary).textCase(nil) }
}

/// The ground of a page of cards that has none yet, under the words in its
/// overlay. The system paints an empty form as any other page: the ground
/// changed as the first card came.
struct CardsGround: View {
    @Environment(\.theme) private var theme

    var body: some View {
        // On black there is nothing to tell apart, and a sheet has its own.
        if theme.background != 0 {
            Color(uiColor: .systemGroupedBackground).ignoresSafeArea().allowsHitTesting(false)
        }
    }
}

/// A name, and what it is at the row's end: the system's row, its value in
/// that same ink. The system makes a stepper's row of it too, whose signs
/// would look as if they did nothing: that one is `.automatic`.
struct ValueRow: LabeledContentStyle {
    func makeBody(configuration: Configuration) -> some View {
        LabeledContent {
            configuration.content.foregroundStyle(Ink.secondary)
        } label: {
            configuration.label
        }
    }
}

/// A row that opens what stands under it in its own place: its sign turns as
/// it does. The system's own takes the page's ink for that sign.
struct FoldRow<Name: View>: View {
    @Binding var open: Bool
    @ViewBuilder let name: Name

    var body: some View {
        Button {
            withAnimation(.snappy) { open.toggle() }
        } label: {
            HStack(spacing: Measure.gap) {
                name
                Spacer(minLength: 0)
                WaySign(name: "chevron.down").rotationEffect(.degrees(open ? 180 : 0))
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityValue(open ? Text("Expanded") : Text("Collapsed"))
    }
}

/// A name and what it is, to be read: one line, or `lines`, the second cut in
/// its middle where it is longer. At the largest sizes it stands under the
/// name, with the row's width and more than one line.
struct FactRow<Name: View>: View {
    let value: String
    var lines = 1
    @ViewBuilder let name: Name
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        let under = type.isAccessibilitySize
        let layout =
            under
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2))
            : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: 12))
        layout {
            name
            if !under { Spacer(minLength: 0) }
            if !value.isEmpty {
                Text(verbatim: value).foregroundStyle(Ink.secondary).lineLimit(under ? 3 : lines)
                    .truncationMode(.middle).multilineTextAlignment(under ? .leading : .trailing)
                    .textSelection(.enabled)
            }
        }
        .accessibilityElement(children: .combine)
    }
}

/// A field's name, and the field at the row's end; at the largest sizes, and
/// where its name is that long (`over`), under its name, as wide as the row.
struct FieldRow: LabeledContentStyle {
    var over = false
    @Environment(\.dynamicTypeSize) private var type

    func makeBody(configuration: Configuration) -> some View {
        if over || type.isAccessibilitySize {
            VStack(alignment: .leading, spacing: 2) {
                // In the ink of what it stands over it would read as its first line.
                configuration.label.foregroundStyle(type.isAccessibilitySize ? Color.primary : Ink.secondary)
                configuration.content.foregroundStyle(Color.primary)
            }
        } else {
            LabeledContent {
                configuration.content.foregroundStyle(Color.primary).multilineTextAlignment(.trailing)
            } label: {
                configuration.label
            }
        }
    }
}

extension View {
    /// The field of a form that is written in stands over the keyboard and
    /// what lies on it. Its row has the field's own id.
    func keeps(_ field: (some Hashable)?, inSightOf reader: ScrollViewProxy) -> some View {
        modifier(FieldInSight(field: field, reader: reader))
    }
}

private struct FieldInSight<Field: Hashable>: ViewModifier {
    let field: Field?
    let reader: ScrollViewProxy
    /// How often something came up from below while a field was written in.
    @State private var risen = 0

    private struct Turn: Hashable {
        let field: Field?
        let risen: Int
    }

    func body(content: Content) -> some View {
        content
            .onChange(of: field) { show() }
            // The keyboard comes up after the field was pressed, and a bar of
            // passwords later still: each may take the room it stands in.
            .onGeometryChange(for: CGFloat.self) {
                $0.safeAreaInsets.bottom
            } action: { before, now in
                if now > before { risen += 1 }
            }
            // The form has that room a moment after this page knows of it:
            // asked at once, it would stay where it is.
            .task(id: Turn(field: field, risen: risen)) {
                guard field != nil, (try? await Task.sleep(for: .milliseconds(50))) != nil else { return }
                withAnimation { show() }
            }
            // On a small screen the title's row would go as the form is
            // brought up, come back, and take the form down with it.
            .toolbarMinimizationBehavior(.never, for: .navigationBar)
    }

    private func show() { if let field { reader.scrollTo(field, anchor: .center) } }
}

/// The sign of a row that leads on by a button, as the system's links have it.
struct WaySign: View {
    /// Of a sign, not of words: too faint for those.
    static let ink = Color(uiColor: .tertiaryLabel)
    var name = "chevron.right"

    var body: some View {
        Image(systemName: name).font(.footnote.weight(.semibold)).foregroundStyle(Self.ink)
            .accessibilityHidden(true)
    }
}

/// Such a row: its name, what it says, and the sign at its end.
struct WayRow<Value: View>: View {
    let name: LocalizedStringKey
    var sign = "chevron.right"
    @ViewBuilder let value: Value

    var body: some View {
        HStack(spacing: Measure.gap) {
            // A name with no value beside it, the system would not say aloud.
            if Value.self == EmptyView.self { Text(name) } else { LabeledContent(name) { value } }
            Spacer(minLength: 0)
            WaySign(name: sign)
        }
        .contentShape(.rect)
    }
}
