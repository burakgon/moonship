import SwiftUI

/// Encode each key through the running terminal's modes. A shortcut
/// never sends an intermediate prefix if any step cannot be represented.
struct KeyChord: Codable, Equatable, Identifiable {
    var id = UUID()
    var code: UInt16 = 0
    var text = ""
    var modifiers: UInt8 = 0
    static let special = [
        "", "esc", "↩", "⇥", "⌫", "Ins", "⌦", "←", "→", "↑", "↓", "PgUp", "PgDn", "Home", "End",
    ]
    static let codes = Array(1...14) + Array(21...55)
    static func title(_ code: Int) -> String {
        if special.indices.contains(code) { return special[code] }
        return "F" + String(code - 20)
    }
    var valid: Bool {
        if code != 0 { return Self.codes.contains(Int(code)) }
        return text.unicodeScalars.count == 1
            && !text.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains)
    }
    var label: String {
        let base = code != 0 ? Self.title(Int(code)) : text == " " ? "␣" : text.uppercased()
        return (modifiers & 4 != 0 ? "⌃" : "") + (modifiers & 2 != 0 ? "⌥" : "")
            + (modifiers & 1 != 0 ? "⇧" : "") + base
    }
}

extension Shortcut {
    static let digits = Array(1...9) + [0]
    static func key(_ number: Int) -> String { "⌃⌘" + String(number) }

    func conflicts(in all: [Shortcut]) -> Bool {
        guard let digit else { return false }
        return !Self.digits.contains(digit) || all.contains { $0.id != id && $0.digit == digit }
    }

    var description: String {
        let words = sequence?.map(\.label).joined(separator: "  ") ?? text
        return words + (enter ? " ↩" : "")
    }
    var valid: Bool {
        guard !label.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, label.count <= 32 else { return false }
        if let sequence { return (1...32).contains(sequence.count) && sequence.allSatisfy(\.valid) }
        return !text.isEmpty && text.utf8.count <= 16 << 10
    }

    @MainActor func encoded(on screen: Screen) -> Data? {
        guard valid else { return nil }
        var data = Data()
        if let sequence {
            for chord in sequence {
                let text = chord.modifiers & 1 == 0 ? chord.text : chord.text.uppercased()
                let bytes = screen.key(chord.code, chord.modifiers, chord.code == 0 ? text : "", 0)
                guard !bytes.isEmpty else { return nil }
                data.append(bytes)
            }
        } else {
            data = screen.paste(text)
        }
        if enter { data.append(screen.key(2, 0, "", 0)) }
        return data
    }
}

extension Terminal {
    @discardableResult
    func run(_ shortcut: Shortcut, source: PasteSource = .terminal) -> Bool {
        guard shortcut.valid, let live else { return false }
        if shortcut.sequence == nil { return paste(shortcut.text, enter: shortcut.enter, source: source) }
        guard let bytes = shortcut.encoded(on: live) else { return false }
        return send(bytes)
    }
}

struct Shortcuts: View {
    @Environment(Preferences.self) private var preferences
    @State private var editor: Shortcut?
    var body: some View {
        List {
            Section {
                ForEach(preferences.shortcuts) { shortcut in
                    Button {
                        editor = shortcut
                    } label: {
                        HStack {
                            VStack(alignment: .leading, spacing: 5) {
                                Text(verbatim: shortcut.label).font(.headline)
                                Text(verbatim: shortcut.description).font(.system(.subheadline, design: .monospaced))
                                    .foregroundStyle(.secondary).lineLimit(3)
                            }
                            Spacer()
                            if let digit = shortcut.digit {
                                Text(verbatim: Shortcut.key(digit)).font(.subheadline.monospaced()).foregroundStyle(
                                    .secondary)
                            }
                            if shortcut.pinned == true { Image(systemName: "keyboard").foregroundStyle(.tint) }
                            Image(systemName: "chevron.right").font(.caption).foregroundStyle(.secondary)
                        }.frame(minHeight: 48).contentShape(.rect)
                    }.buttonStyle(.plain)
                        .accessibilityIdentifier("edit-shortcut-" + shortcut.label)
                }.onDelete { preferences.shortcuts.remove(atOffsets: $0) }
                    .onMove { from, to in preferences.shortcuts.move(fromOffsets: from, toOffset: to) }
                Button("New shortcut", systemImage: "plus") { editor = Shortcut(label: "", text: "") }
            } header: {
                Text("Key menu")
            } footer: {
                Text("Shortcuts are saved in app preferences. Keep secrets out of them.")
            }
            Section {
                NavigationLink("Drawn shortcuts") { GestureSettings() }
            }
        }.sheetTitle("Shortcuts").toolbar { EditButton() }
            .sheet(item: $editor) { shortcut in
                NavigationStack { ShortcutEditor(value: shortcut) }
            }
    }
}

private struct ShortcutEditor: View {
    @State var value: Shortcut
    @Environment(Preferences.self) private var preferences
    @Environment(\.dismiss) private var dismiss
    @State private var next = KeyChord()
    private var chords: [KeyChord] { value.sequence ?? [] }
    @State private var savedText = ""
    @State private var savedSteps = [KeyChord]()

    var body: some View {
        Form {
            Section {
                TextField("Name", text: $value.label).accessibilityIdentifier("shortcut-label")
                Toggle("Pin to keyboard", isOn: Binding(get: { value.pinned == true }, set: { value.pinned = $0 }))
                Picker(
                    "Mode",
                    selection: Binding(
                        get: { value.sequence != nil },
                        set: { keyMode in
                            if keyMode {
                                savedText = value.text
                                value.text = ""
                                value.sequence = savedSteps
                            } else {
                                savedSteps = chords
                                value.sequence = nil
                                value.text = savedText
                            }
                        })
                ) {
                    Text("Text").tag(false)
                    Text("Key sequence").tag(true)
                }.pickerStyle(.segmented)
                if value.sequence == nil {
                    TextField("Text", text: $value.text, axis: .vertical).literalInput().lineLimit(1...8)
                        .accessibilityIdentifier("shortcut-input")
                        .font(.system(.body, design: .monospaced))
                }
                Toggle("Press Return", isOn: $value.enter)
            }
            Section {
                Picker(
                    "Keyboard shortcut",
                    selection: Binding(
                        get: { value.digit },
                        set: { digit in
                            value.digit = digit
                            value.runOnKey = nil
                        })
                ) {
                    Text("None").tag(nil as Int?).accessibilityIdentifier("digit-none")
                    ForEach(Shortcut.digits, id: \.self) { digit in
                        if let other = preferences.shortcuts.first(where: { $0.id != value.id && $0.digit == digit }) {
                            Text(verbatim: Shortcut.key(digit) + " · " + other.label).tag(digit as Int?).disabled(true)
                        } else {
                            Text(verbatim: Shortcut.key(digit)).tag(digit as Int?).accessibilityIdentifier(
                                "digit-" + String(digit))
                        }
                    }
                }.accessibilityIdentifier("shortcut-digit")
                if value.digit != nil {
                    Toggle(
                        "Run without review",
                        isOn: Binding(get: { value.runOnKey == true }, set: { value.runOnKey = $0 }))
                }
            } footer: {
                if value.conflicts(in: preferences.shortcuts) {
                    Text("That key is already assigned.").foregroundStyle(.red)
                } else if value.digit != nil {
                    Text(
                        "Use Control and Command with a number. When review is off, the shortcut goes straight to the active terminal."
                    )
                }
            }
            if value.sequence != nil {
                Section("Key sequence") {
                    ForEach(chords.indices, id: \.self) { i in
                        HStack {
                            Text(verbatim: String(i + 1)).foregroundStyle(.secondary)
                            Text(verbatim: chords[i].label).font(.body.monospaced())
                            Spacer()
                            Button("Remove", systemImage: "minus.circle", role: .destructive) {
                                value.sequence?.remove(at: i)
                            }.labelStyle(.iconOnly)
                        }
                    }
                }
                Section("Next key") {
                    HStack(spacing: 12) {
                        modifier("ctrl", 4)
                        modifier("opt", 2)
                        modifier("⇧", 1)
                    }.buttonStyle(.borderless)
                    Picker("Key", selection: $next.code) {
                        Text("Character").tag(UInt16(0))
                        ForEach(KeyChord.codes, id: \.self) { i in Text(verbatim: KeyChord.title(i)).tag(UInt16(i)) }
                    }
                    if next.code == 0 {
                        TextField("Character", text: $next.text).literalInput()
                            .onChange(of: next.text) { _, s in if s.count > 1 { next.text = String(s.suffix(1)) } }
                    }
                    Button("Add key", systemImage: "plus.circle") {
                        value.sequence?.append(next)
                        next = KeyChord()
                    }.disabled(!next.valid || chords.count >= 32)
                }
            }
        }
        .navigationTitle("Shortcuts").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
            ToolbarItem(placement: .confirmationAction) {
                Button("Save") {
                    if let index = preferences.shortcuts.firstIndex(where: { $0.id == value.id }) {
                        preferences.shortcuts[index] = value
                    } else {
                        preferences.shortcuts.append(value)
                    }
                    dismiss()
                }.disabled(!value.valid || value.conflicts(in: preferences.shortcuts))
            }
        }
    }

    private func modifier(_ label: String, _ bit: UInt8) -> some View {
        Button {
            next.modifiers ^= bit
        } label: {
            Text(verbatim: label).font(.body.monospaced()).frame(maxWidth: .infinity, minHeight: 44)
                .foregroundStyle(next.modifiers & bit == 0 ? Color.primary : Color.accentColor)
                .background(.primary.opacity(next.modifiers & bit == 0 ? 0.06 : 0.18), in: .rect(cornerRadius: 12))
        }.accessibilityAddTraits(next.modifiers & bit == 0 ? [] : .isSelected)
    }
}
