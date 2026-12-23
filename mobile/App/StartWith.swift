import MoonshipBridge
import SwiftUI
import UIKit

/// The ground of a group of rows on a sheet: the sheet's own ink, a little
/// lighter in the dark and darker in the light, so that it shows on the
/// raised ground of OLED too (the drawing's `--hover`).
enum GroupInk {
    static let ground = Color(
        uiColor: UIColor { traits in
            traits.userInterfaceStyle == .dark
                ? UIColor.white.withAlphaComponent(0.07)
                : UIColor(red: 15 / 255, green: 26 / 255, blue: 55 / 255, alpha: 0.05)
        })
    /// The line between two rows of a group, seen on its ground.
    static let rule = Color(
        uiColor: UIColor { traits in
            traits.userInterfaceStyle == .dark
                ? UIColor.white.withAlphaComponent(0.1)
                : UIColor(red: 15 / 255, green: 26 / 255, blue: 55 / 255, alpha: 0.1)
        })
}

/// A sheet as tall as its page asks: its words, its foot, and the bar over
/// them; the screen's height at most, where the page scrolls.
enum SheetFit {
    /// The grabber and the navigation bar of a sheet.
    static let bar: CGFloat = 64
    /// The whole height of a card on a wide screen, where there is room for it.
    static let whole: CGFloat = 640

    static func detents(_ page: CGFloat) -> Set<PresentationDetent> {
        page > 0 ? [.height(page + bar)] : [.large]
    }
}

/// A sheet as tall as the list or page it scrolls, which a hand can still
/// pull to the whole height; on a wide screen a card in the middle, as tall
/// as its content. Until the content is measured, the whole height. It
/// measures its first page alone: those opened over it say `wholeSheet`.
struct FittedSheet: ViewModifier {
    @State private var page: CGFloat = 0
    @State private var detent: PresentationDetent = .large
    @State private var room = SheetRoom()
    /// The person had pulled it to the whole height before it was asked for.
    @State private var pulled = false

    func body(content: Content) -> some View {
        let fitted: PresentationDetent = .height(page + SheetFit.bar)
        let fits = page > 0 && !room.whole
        content
            .environment(\.sheetRoom, room)
            .onScrollGeometryChange(for: CGFloat.self) { $0.contentSize.height } action: { _, height in
                let height = ceil(height)
                guard height > 0, abs(height - page) >= 1 else { return }
                // Kept where the person pulled it; else it follows its content.
                let following = (detent != .large || page == 0) && !room.whole
                page = height
                if following { detent = .height(height + SheetFit.bar) }
            }
            .onChange(of: room.whole) { _, whole in
                if whole {
                    pulled = page > 0 && detent == .large
                    detent = .large
                } else if page > 0 && !pulled {
                    detent = .height(page + SheetFit.bar)
                }
            }
            .frame(idealHeight: fits ? page + SheetFit.bar : room.whole ? SheetFit.whole : nil)
            .presentationDetents(fits ? [fitted, .large] : [.large], selection: $detent)
            .presentationSizing(.form.fitted(horizontal: false, vertical: true))
    }
}

/// What the pages of a fitted sheet ask of it.
@MainActor @Observable
final class SheetRoom {
    var whole = false
}

extension EnvironmentValues {
    @Entry var sheetRoom: SheetRoom?
}

private struct WholeSheet: ViewModifier {
    let on: Bool
    @Environment(\.sheetRoom) private var room
    /// A page that is itself open over another has nothing to say here: the
    /// one under it has asked already.
    @Environment(\.pushedPage) private var pushed

    func body(content: Content) -> some View {
        content.onChange(of: on, initial: true) { if !pushed { room?.whole = on } }
    }
}

extension View {
    /// As tall as what it holds: see ``FittedSheet``.
    func fittedSheet() -> some View { modifier(FittedSheet()) }
    /// Said by the first page of a fitted sheet while others are open over
    /// it: they are looked through, and a short form's height hides their rows.
    func wholeSheet(_ on: Bool) -> some View { modifier(WholeSheet(on: on)) }
}

/// The ground of a sheet that leaves the work in sight under it. On OLED it
/// is a card with an edge of one pixel, never black on black.
struct SheetGround: ViewModifier {
    let ground: Color
    @Environment(\.theme) private var theme
    @Environment(\.displayScale) private var scale

    func body(content: Content) -> some View {
        content
            .presentationBackground(ground)
            // A list shows the sheet's ground, not a grey of its own.
            .scrollContentBackground(theme.background == 0 ? .hidden : .automatic)
            .environment(\.inSheet, true)
            .overlay {
                if theme.background == 0 {
                    // Half of the line lies outside the sheet: one pixel shows.
                    ConcentricRectangle().stroke(Color.white.opacity(0.13), lineWidth: 2 / max(scale, 1))
                        .ignoresSafeArea().allowsHitTesting(false).accessibilityHidden(true)
                }
            }
    }
}

extension View {
    func sheetGround(_ ground: Color) -> some View { modifier(SheetGround(ground: ground)) }
    /// Said of each page that may stand in a sheet over its first one: they
    /// all have one ground. The system gives those over the first its own
    /// grey, which on OLED is another than the sheet's. In a place it changes
    /// nothing. `cards`: cards stand on it that bring no ground of their own,
    /// as a form's do; in every look it is that of such a page then.
    func sheetPage(cards: Bool = false) -> some View { modifier(SheetPage(cards: cards)) }
}

private struct SheetPage: ViewModifier {
    let cards: Bool
    @Environment(\.inSheet) private var inSheet
    @Environment(\.theme) private var theme

    private var ground: Color? {
        if theme.background == 0 { return theme.raisedSheet }
        return cards ? Color(uiColor: .systemGroupedBackground) : nil
    }

    func body(content: Content) -> some View {
        if inSheet, let ground {
            content.scrollContentBackground(.hidden).containerBackground(ground, for: .navigation)
        } else {
            content
        }
    }
}

extension EnvironmentValues {
    /// What is shown stands in a sheet, not in a place of the window.
    @Entry var inSheet = false
}

extension PlanLeft {
    /// What VoiceOver says of it where the plan's words say nothing: "Its
    /// own key", "Not signed in".
    var spoken: String? { if case .words(let words) = self { words } else { nil } }
}

/// One choice of a menu: what it is, and what it says.
struct MenuChoice: Identifiable, Equatable {
    let id: String
    let title: String
    /// Why it cannot be chosen now.
    var why: String? = nil
}

/// The choices in their menu: the one in force has the check, and one that
/// cannot be chosen now stands dim and says why.
struct ChoiceItems: View {
    let choices: [MenuChoice]
    @Binding var selection: String

    var body: some View {
        ForEach(choices) { choice in
            Toggle(
                isOn: Binding(
                    get: { selection == choice.id }, set: { _ in if selection != choice.id { selection = choice.id } })
            ) {
                Text(verbatim: choice.title)
                if let why = choice.why { Text(verbatim: why) }
            }
            .disabled(choice.why != nil)
        }
    }
}

/// A row of a group whose value is a menu of the platform: its name, and
/// at its right the value with the menu's sign. One that takes no choice now
/// says why under it, where that is told.
struct MenuRow: View {
    let name: LocalizedStringKey
    let value: String
    let choices: [MenuChoice]
    @Binding var selection: String
    var locked = false
    var why: String? = nil
    let identifier: String

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            menu
            if let why {
                Text(verbatim: why).font(.footnote).foregroundStyle(Ink.secondary)
                    .fixedSize(horizontal: false, vertical: true).padding(.bottom, 12)
                    .accessibilityIdentifier(identifier + "-why")
            }
        }
    }

    private var menu: some View {
        Menu {
            ChoiceItems(choices: choices, selection: $selection)
        } label: {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 10) {
                    Text(name).foregroundStyle(.primary)
                    Spacer(minLength: 12)
                    Text(verbatim: value).foregroundStyle(Ink.secondary).lineLimit(1)
                    sign
                }
                // At the largest sizes the value goes under its name.
                VStack(alignment: .leading, spacing: 2) {
                    Text(name).foregroundStyle(.primary)
                    HStack(spacing: 8) {
                        Text(verbatim: value).foregroundStyle(Ink.secondary)
                        sign
                    }
                }
                .fixedSize(horizontal: false, vertical: true).padding(.vertical, 6)
            }
            .frame(maxWidth: .infinity, minHeight: 46, alignment: .leading).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .disabled(locked || choices.count < 2)
        .accessibilityLabel(Text(name))
        .accessibilityValue(Text(verbatim: value))
        .accessibilityIdentifier(identifier)
    }

    private var sign: some View {
        Image(systemName: "chevron.up.chevron.down").font(.caption2.weight(.semibold)).foregroundStyle(Ink.tertiary)
            .opacity(locked ? 0 : 1)
    }
}

/// "Starts with": the model and the effort, each a menu of the platform,
/// and the profile's own arguments, in one group; under it, where they
/// are, where they are changed. No Effort row where the model chosen has
/// none. The same rows in the picker of a scheduled task's form and in a
/// chat that runs.
struct StartsWithRows: View {
    let models: [MenuChoice]
    @Binding var model: String
    let modelValue: String
    /// Empty: no Effort row.
    let efforts: [MenuChoice]
    @Binding var effort: String
    let effortValue: String
    var modelLocked = false
    var effortLocked = false
    var modelWhy: String? = nil
    var effortWhy: String? = nil
    /// No Model row: an agent with no models to choose.
    var showsModel = true
    /// The profile's arguments; empty: no row.
    var arguments = ""
    var identifiers = (model: "new-tab-model", effort: "new-tab-effort")

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HeadingWords("Starts with").overGroup()
            VStack(spacing: 0) {
                if showsModel {
                    MenuRow(
                        name: "Model", value: modelValue, choices: models, selection: $model, locked: modelLocked,
                        why: modelWhy, identifier: identifiers.model)
                    if !efforts.isEmpty || effortWhy != nil {
                        Rectangle().fill(GroupInk.rule).frame(height: 1)
                        MenuRow(
                            name: "Effort", value: effortValue, choices: efforts, selection: $effort,
                            locked: effortLocked, why: effortWhy, identifier: identifiers.effort)
                    }
                }
                if !arguments.isEmpty {
                    if showsModel { Rectangle().fill(GroupInk.rule).frame(height: 1) }
                    ArgumentsRow(line: arguments)
                }
            }
            .padding(.horizontal, 14)
            .background(GroupInk.ground, in: .rect(cornerRadius: 16))
            if !arguments.isEmpty {
                Text("Arguments are the profile’s. Change them in Agents, on a computer.")
                    .font(.footnote).foregroundStyle(Ink.tertiary).fixedSize(horizontal: false, vertical: true)
                    .padding(.horizontal, 4).padding(.top, 7)
            }
        }
    }
}

/// The profile's arguments, as it starts with them: words, no control.
struct ArgumentsRow: View {
    let line: String

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 12) {
                Text("Arguments").foregroundStyle(.primary)
                Spacer(minLength: 12)
                words.lineLimit(1).truncationMode(.middle)
            }
            .frame(minHeight: 46)
            // At the largest sizes the words go under the name, whole.
            VStack(alignment: .leading, spacing: 2) {
                Text("Arguments").foregroundStyle(.primary)
                words.fixedSize(horizontal: false, vertical: true)
            }
            .padding(.vertical, 8)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text("Arguments"))
        .accessibilityValue(Text(verbatim: line))
        .accessibilityIdentifier("new-tab-arguments")
    }

    private var words: some View {
        Text(verbatim: line).font(.system(.body, design: .monospaced)).foregroundStyle(Ink.secondary)
    }
}

/// The model and effort a start of a profile can name, as 0.25's options
/// offered them: Default first, then the agent's list; the efforts of the
/// model chosen, with Default where the agent has one.
struct ProfileChoices {
    let profile: AgentProfile
    /// The agent's list of models; nil until the computer told it.
    let list: [ModelChoice]?

    private var models: [ModelChoice] { list ?? [] }
    /// Whether the agent has models to choose: until its list is here, it
    /// is taken to have.
    var hasModels: Bool { list.map { !$0.isEmpty } ?? true }

    func modelItems(_ chosen: ModelSelection) -> [MenuChoice] {
        var items = [MenuChoice(id: "", title: String(localized: "Default"))]
        items += models.map { MenuChoice(id: $0.id, title: $0.title) }
        // A model the list does not have, the profile's or the one chosen.
        for id in [profile.model, chosen.id] where !id.isEmpty && !items.contains(where: { $0.id == id }) {
            items.append(MenuChoice(id: id, title: id))
        }
        return items
    }

    func effortItems(_ chosen: ModelSelection) -> [MenuChoice] {
        guard let model = models.first(where: { $0.id == chosen.id }), !model.efforts.isEmpty else { return [] }
        let none = ModelSelection.offersDefaultEffort(profile.agent) ? [MenuChoice(id: "", title: String(localized: "Default"))] : []
        return none + model.efforts.map { MenuChoice(id: $0, title: EffortWords.name($0)) }
    }

    func modelValue(_ chosen: ModelSelection) -> String {
        chosen.id.isEmpty ? String(localized: "Default") : models.first { $0.id == chosen.id }?.title ?? chosen.id
    }

    func effortValue(_ chosen: ModelSelection) -> String {
        chosen.effort.isEmpty ? String(localized: "Default") : EffortWords.name(chosen.effort)
    }

    /// Another model: the effort that goes with it by the rule of 0.25.
    func choosing(_ id: String, after chosen: ModelSelection) -> ModelSelection {
        chosen.choosing(id, in: models, agent: profile.agent)
    }
}

/// "Starts with" for a profile, in the picker of a scheduled task's form.
struct ProfileStartsWith: View {
    let choices: ProfileChoices
    @Binding var chosen: ModelSelection

    var body: some View {
        let profile = choices.profile
        // An agent with no models to choose, and a profile that names none: no Model row.
        let showsModel = choices.hasModels || !profile.model.isEmpty
        let arguments = profile.arguments.trimmingCharacters(in: .whitespacesAndNewlines)
        if showsModel || !arguments.isEmpty {
            StartsWithRows(
                models: choices.modelItems(chosen),
                model: Binding(get: { chosen.id }, set: { chosen = choices.choosing($0, after: chosen) }),
                modelValue: choices.modelValue(chosen),
                efforts: choices.effortItems(chosen),
                effort: Binding(get: { chosen.effort }, set: { chosen = ModelSelection(id: chosen.id, effort: $0) }),
                effortValue: choices.effortValue(chosen),
                showsModel: showsModel, arguments: arguments)
        }
    }
}
