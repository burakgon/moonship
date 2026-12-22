import SwiftUI
import UIKit

// Small status labels have to remain readable on both light and dark
// sheets. Keep the system's destructive controls and the terminal palette
// independent from these semantic colors.
enum StatusInk: CaseIterable {
    case working, waiting, finished, error
    func rgb(dark: Bool) -> UInt32 {
        switch self {
        case .working: dark ? 0xa4b9ff : 0x33469f
        case .waiting: dark ? 0xffb96a : 0x833b00
        case .finished: dark ? 0x6fdec6 : 0x07624c
        case .error: dark ? 0xff8d9a : 0x9e243f
        }
    }
    var color: Color {
        Color.adaptive(light: rgb(dark: false), dark: rgb(dark: true))
    }
}

/// The colours of the screens around the terminal, from the mock-up
/// (`yeni/mock/base.css`): OLED and dark share the dark values.
enum Ink {
    static let secondary = Color.adaptive(
        page: (0x646876, 0x8e8e93), column: (0x646876, 0xaeaeb4), chosen: (0x545864, 0xd2d2d7))
    /// The quietest a word is written in, legible still on what it stands on;
    /// what is fainter is a sign's.
    static let tertiary = Color.adaptive(
        page: (0x727684, 0x7a7a82), column: (0x727684, 0xa4a4ab), chosen: (0x5c606d, 0xc8c8ce))
    static let hover = Color.adaptive(light: 0xe9ebf0, dark: 0x1a1a1d)
    static let focus = Color.adaptive(light: 0xffffff, dark: 0x1c1c1e)
    static let field = Color.adaptive(light: 0xdcdde1, dark: 0x1c1c1e)
    static let chip = Color.adaptive(light: 0xe4e5ea, dark: 0x1c1c1f)
    static let card = Color.adaptive(light: 0xffffff, dark: 0x161618)
    static let rule = Color.adaptive(light: 0xe4e5e9, dark: 0x262628)
    static let edge = Color.adaptive(light: 0xd8d9de, dark: 0x3a3a3d)
    static let button = Color.adaptive(light: 0x1d1d1f, dark: 0xe8e8ed)
    static let buttonLabel = Color.adaptive(light: 0xffffff, dark: 0x000000)
    static let working = Color.adaptive(light: 0x2f62f0, dark: 0x4f7dff)
    static let waiting = Color.adaptive(light: 0xe07b00, dark: 0xff9f0a)
    static let waitingText = Color.adaptive(
        page: (0xb56000, 0xff9f0a), column: (0xb56000, 0xff9f0a), chosen: (0x964f00, 0xffbd59))
    static let done = Color.adaptive(light: 0x1f9d44, dark: 0x30d158)
    static let failed = Color.adaptive(light: 0xe0342b, dark: 0xff453a)
    static let failedText = Color.adaptive(
        page: (0xd92f26, 0xff453a), column: (0xd92f26, 0xff7d75), chosen: (0xb3241c, 0xffaaa4))
    static let added = Color.adaptive(light: 0x1a873a, dark: 0x30d158)
    static let removed = failed
}

// SwiftUI can resolve a cached color on a render worker, including
// during a Canvas interaction. Only dictionary access belongs to the
// main actor. The provider captures two immutable values.
extension Color {
    fileprivate nonisolated static func adaptive(light: UInt32, dark: UInt32) -> Color {
        Color(
            uiColor: UIColor { @Sendable traits in
                UIColor(rgb: traits.userInterfaceStyle == .dark ? dark : light)
            })
    }

    /// An ink for words, light and dark for each ground they stand on.
    fileprivate nonisolated static func adaptive(
        page: (UInt32, UInt32), column: (UInt32, UInt32), chosen: (UInt32, UInt32)
    ) -> Color {
        Color(
            uiColor: UIColor { @Sendable traits in
                let ink =
                    switch traits[GroundTrait.self] {
                    case .page: page
                    case .column: column
                    case .chosen: chosen
                    }
                return UIColor(rgb: traits.userInterfaceStyle == .dark ? ink.1 : ink.0)
            })
    }
}

/// What words stand on: a page; the column a list has beside what its rows
/// open, which the system lights in a dark look; or the row chosen in it.
enum WordsGround: Int, Sendable { case page, column, chosen }

private struct GroundTrait: UITraitDefinition, UITraitBridgedEnvironmentKey {
    static let defaultValue = WordsGround.page
    static let affectsColorAppearance = true
    static func read(from traits: UITraitCollection) -> WordsGround { traits[GroundTrait.self] }
    static func write(to traits: inout any UIMutableTraits, value: WordsGround) { traits[GroundTrait.self] = value }
}

extension EnvironmentValues {
    var wordsGround: WordsGround {
        get { self[GroundTrait.self] }
        set { self[GroundTrait.self] = newValue }
    }
}

struct Theme: Codable, Hashable, Identifiable {
    var id: String { name }
    var name: String
    var foreground, background, cursor: UInt32
    var palette: [UInt32]

    static let dark = Self(
        name: "Midnight", foreground: 0xe2e6f2, background: 0x10121a, cursor: 0xa5afff,
        palette: [
            0x222530, 0xff808c, 0x73e3b0, 0xffcd80, 0x86aaff, 0xcba0ff, 0x65dded, 0xd7dbe5,
            0x888da3, 0xff9ea5, 0x96edc5, 0xffdf9b, 0xa3c1ff, 0xdbbdff, 0x97effa, 0xffffff,
        ])
    static let oled = Self(name: "OLED", foreground: 0xe7e7ec, background: 0, cursor: 0xc4c9ff, palette: dark.palette)
    static let light = Self(
        name: "Daylight", foreground: 0x1d2030, background: 0xffffff, cursor: 0x4855d0,
        palette: [
            0x1d1d1f, 0xc72741, 0x147747, 0xa05405, 0x1c53b6, 0x8944ab, 0x0071a4, 0xc7c7cc,
            0x6e6e73, 0xcd2835, 0x158348, 0xad6705, 0x1662c5, 0x9037a6, 0x14718c, 0xf2f2f7,
        ])

    static func luminance(_ rgb: UInt32) -> Double {
        func channel(_ shift: UInt32) -> Double {
            let x = Double((rgb >> shift) & 255) / 255
            return x <= 0.04045 ? x / 12.92 : pow((x + 0.055) / 1.055, 2.4)
        }
        return 0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    }
    static func contrast(_ a: UInt32, _ b: UInt32) -> Double {
        let x = luminance(a)
        let y = luminance(b)
        return (max(x, y) + 0.05) / (min(x, y) + 0.05)
    }
    var isDark: Bool { Self.luminance(background) < 0.179 }
    private func legible(_ preferred: UInt32) -> UInt32 {
        if Self.contrast(preferred, background) >= 4.5 && Self.contrast(preferred, backdropRGB) >= 4.5 {
            return preferred
        }
        return isDark ? 0xffffff : 0
    }
    var actionRGB: UInt32 {
        if Self.contrast(cursor, background) >= 4.5 && Self.contrast(cursor, backdropRGB) >= 4.5 { return cursor }
        return legible(isDark ? 0xb1bcff : 0x3546b7)
    }
    var mutedRGB: UInt32 { legible(isDark ? 0xbfc4d6 : 0x454d65) }
    var backdropRGB: UInt32 { isDark ? (background == 0 ? 0 : 0x090b11) : 0xf3f4f8 }
    var tint: Color { Color(rgb: actionRGB) }
    /// UIKit caches a menu's tint while its presentation stays open.
    /// Resolve from the current appearance even if the cached color was
    /// created before a system or theme change.
    @MainActor var interfaceTint: Color {
        let dark = isDark ? actionRGB : Self.dark.actionRGB
        let light = isDark ? Self.light.actionRGB : actionRGB
        let key = UInt64(dark) << 32 | UInt64(light)
        if let tint = Self.tints[key] { return tint }
        // Keep the same dynamic color while menu items are on screen.
        // Replacing the provider invalidates the tint of every descendant.
        let color = Color.adaptive(light: light, dark: dark)
        if Self.tints.count >= 32 { Self.tints.removeAll(keepingCapacity: true) }
        Self.tints[key] = color
        return color
    }

    @MainActor private static var tints = [UInt64: Color]()
    var sheet: Color { Color(rgb: background) }
    /// A sheet over part of the terminal: the theme's own ground, but in
    /// OLED, where that is the terminal's black, one card grey for every
    /// sheet, with an edge of its own (`SheetGround`).
    var raisedSheet: Color { background == 0 ? Color(rgb: 0x0b0b0c) : sheet }
    /// What lies on the terminal's ground (the tab in front, keys, hairlines):
    /// its text colour mixed into that ground, so it fits every theme.
    var onGround: Color { Color(rgb: foreground).opacity(0.09) }
    /// The same under a finger.
    var held: Color { Color(rgb: foreground).opacity(0.18) }
    var backdrop: Color { Color(rgb: backdropRGB) }
    var muted: Color { Color(rgb: mutedRGB) }

    func indexed(_ n: Int) -> UInt32 {
        if n < palette.count { return palette[n] }
        if n < 16 { return foreground }
        if n >= 232 { return UInt32(8 + 10 * (n - 232)) * 0x010101 }
        let cube: [UInt32] = [0, 95, 135, 175, 215, 255]
        let x = n - 16
        return cube[x / 36] << 16 | cube[(x / 6) % 6] << 8 | cube[x % 6]
    }

    static func imported(_ url: URL) throws -> Self {
        let access = url.startAccessingSecurityScopedResource()
        defer { if access { url.stopAccessingSecurityScopedResource() } }
        guard (try url.resourceValues(forKeys: [.fileSizeKey]).fileSize ?? 0) <= 1 << 20 else {
            throw CocoaError(.fileReadTooLarge)
        }
        let data = try Data(contentsOf: url)
        var theme = dark
        theme.name = url.deletingPathExtension().lastPathComponent
        if let plist = try? PropertyListSerialization.propertyList(from: data, format: nil) as? [String: Any] {
            func read(_ name: String) -> UInt32? {
                guard let values = plist[name + " Color"] as? [String: Any] else { return nil }
                var rgb: UInt32 = 0
                for component in ["Red", "Green", "Blue"] {
                    guard let v = values[component + " Component"] as? Double, v.isFinite else { return nil }
                    rgb = rgb << 8 | UInt32((max(0, min(1, v)) * 255).rounded())
                }
                return rgb
            }
            guard let fg = read("Foreground"), let bg = read("Background") else {
                throw CocoaError(.fileReadCorruptFile)
            }
            theme.foreground = fg
            theme.background = bg
            theme.cursor = read("Cursor") ?? fg
            for n in 0..<16 { theme.palette[n] = read("Ansi \(n)") ?? theme.palette[n] }
        } else {
            var parsed = false
            for line in String(decoding: data, as: UTF8.self).split(whereSeparator: \.isNewline) {
                let pair = line.split(separator: "=", maxSplits: 2).map { $0.trimmingCharacters(in: .whitespaces) }
                guard pair.count >= 2, let raw = pair.last?.trimmingCharacters(in: CharacterSet(charactersIn: "#")),
                    raw.count == 6, let hex = UInt32(raw, radix: 16)
                else { continue }
                switch pair[0] {
                case "background": theme.background = hex
                case "foreground": theme.foreground = hex
                case "cursor-color": theme.cursor = hex
                case "palette":
                    guard pair.count == 3, let i = Int(pair[1]), (0..<16).contains(i) else { continue }
                    theme.palette[i] = hex
                default: continue
                }
                parsed = true
            }
            if !parsed { throw CocoaError(.fileReadCorruptFile) }
        }
        return theme
    }
}

struct TypeSettings: Equatable, Codable {
    var size: Double = 13
    var family = "SF Mono"
    // Line height, cursor shape, bright bold and contrast have no setting
    // any more: a value saved by an older version is ignored.
    var leading: Double { 1.18 }
    var cursor: Int { 1 }
    var bright: Bool { true }
    var improveContrast: Bool { true }

    init() {}

    init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        if let size = try? c.decode(Double.self, forKey: .size), (8...28).contains(size) { self.size = size }
        if let family = try? c.decode(String.self, forKey: .family) { self.family = family }
    }

    var cellAdvance: CGFloat {
        ("M" as NSString).size(withAttributes: [.font: font()]).width
    }

    func font(bold: Bool = false, italic: Bool = false) -> UIFont {
        var result = UIFont.monospacedSystemFont(ofSize: size, weight: bold ? .bold : .regular)
        if family != "SF Mono", let font = UIFont(name: family, size: size) { result = font }
        var traits = result.fontDescriptor.symbolicTraits
        if bold { traits.insert(.traitBold) }
        if italic { traits.insert(.traitItalic) }
        if let d = result.fontDescriptor.withSymbolicTraits(traits) { result = UIFont(descriptor: d, size: size) }
        return result
    }
}

@MainActor @Observable
final class Preferences {
    static let shared = Preferences()
    private struct Values: Codable {
        var theme = "Midnight"
        var custom: Theme?
        var type = TypeSettings()
        var keyBar: KeyBarLayout?
        var haptics = true
        var lock = false
        var alerts = false
        var draftGeneration: UUID?

        init() {}

        // Each setting on its own: one an older or newer version wrote in
        // another shape falls back alone, and the others stay.
        init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            func read<T: Decodable>(_ key: CodingKeys, _ fallback: T) -> T {
                (try? c.decodeIfPresent(T.self, forKey: key)) ?? fallback
            }
            theme = read(.theme, theme)
            custom = read(.custom, custom)
            type = read(.type, type)
            keyBar = read(.keyBar, keyBar)
            haptics = read(.haptics, haptics)
            lock = read(.lock, lock)
            alerts = read(.alerts, alerts)
            draftGeneration = read(.draftGeneration, draftGeneration)
        }
    }
    private var values: Values {
        didSet { UserDefaults.standard.set(try? JSONEncoder().encode(values), forKey: "preferences") }
    }
    private convenience init() { self.init(data: UserDefaults.standard.data(forKey: "preferences") ?? Data()) }

    /// The settings as a version of the app saved them.
    init(data: Data) {
        var state = (try? JSONDecoder().decode(Values.self, from: data)) ?? Values()
        state.keyBar = state.keyBar?.validated()
        values = state
    }

    var choice: String {
        get { values.theme }
        set { values.theme = newValue }
    }
    var custom: Theme? {
        get { values.custom }
        set { values.custom = newValue }
    }
    var type: TypeSettings {
        get { values.type }
        set { values.type = newValue }
    }
    var keyBar: KeyBarLayout {
        get { values.keyBar ?? .standard }
        set { values.keyBar = newValue.validated() }
    }
    var haptics: Bool {
        get { values.haptics }
        set { values.haptics = newValue }
    }
    var lock: Bool {
        get { values.lock }
        set { values.lock = newValue }
    }
    var alerts: Bool {
        get { values.alerts }
        set { values.alerts = newValue }
    }
    var draftGeneration: UUID? {
        get { values.draftGeneration }
        set { values.draftGeneration = newValue }
    }
    var themes: [Theme] { [.dark, .light, .oled] + [custom].compactMap { $0 } }
    func theme(for scheme: ColorScheme) -> Theme {
        if choice == "System" { return scheme == .dark ? .dark : .light }
        return themes.last(where: { $0.name == choice }) ?? .dark
    }
}

extension EnvironmentValues {
    @Entry var theme: Theme = .dark
}

extension Color {
    static let commandAccent = Color(rgb: 0x444bb8)
}

extension View {
    // Imported terminal cursor colors may have very little contrast against
    // the white text used for primary actions by the system.
    func prominentAction() -> some View {
        buttonStyle(.glassProminent).tint(Color.commandAccent).foregroundStyle(.white)
    }
}
