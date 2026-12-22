import SwiftUI

/// The colours of the Terminal, and with them of the app, seen as they are
/// chosen. A theme of Ghostty or iTerm can be taken from a file.
struct ColoursPage: View {
    @Environment(Preferences.self) private var preferences
    @Environment(\.theme) private var theme
    @State private var importing = false
    @State private var problem: String?

    var body: some View {
        @Bindable var prefs = preferences
        Form {
            Section { sample }
            Section {
                Picker("Colors", selection: $prefs.choice) {
                    ForEach(preferences.colourChoices, id: \.self) { Text(verbatim: Preferences.colours($0)).tag($0) }
                }
                .pickerStyle(.inline).labelsHidden()
                .accessibilityIdentifier("colors-choice")
            }
            Section {
                Button("Import Ghostty or iTerm Theme…", systemImage: "square.and.arrow.down") { importing = true }
                    .labelStyle(FormActionLabel()).tint(Color.primary).accessibilityIdentifier("colors-import")
                    .alert(
                        "The theme was not read",
                        isPresented: Binding(get: { problem != nil }, set: { if !$0 { problem = nil } })
                    ) {
                        Button("OK", role: .cancel) {}
                    } message: {
                        Text(verbatim: problem ?? "")
                    }
            }
        }
        // The check beside the one chosen: the list draws it, in its own tint.
        .tint(Brand.blue)
        .accessibilityIdentifier("colors-page")
        .navigationTitle("Colors").navigationBarTitleDisplayMode(.inline)
        .fileImporter(isPresented: $importing, allowedContentTypes: [.data]) { result in
            do {
                var theme = try Theme.imported(result.get())
                theme.name = Preferences.mark + theme.name
                preferences.custom = theme
                preferences.choice = theme.name
            } catch {
                problem = error.localizedDescription
            }
        }
    }

    /// Some lines of a Terminal, in its colours and its type.
    private var sample: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(verbatim: "❯ git status")
            Text(verbatim: "  main ✓").foregroundStyle(Color(rgb: theme.indexed(2)))
            Text(verbatim: "  modified: README.md").foregroundStyle(Color(rgb: theme.indexed(1)))
            Text(verbatim: "❯ ▌")
        }
        .font(Font(preferences.type.font() as CTFont)).lineLimit(1)
        .foregroundStyle(Color(rgb: theme.foreground))
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(14)
        .background(Color(rgb: theme.background), in: .rect(cornerRadius: 12))
        .listRowInsets(EdgeInsets(top: 10, leading: 10, bottom: 10, trailing: 10))
        .accessibilityElement(children: .ignore).accessibilityLabel("Sample")
        .accessibilityValue(Text(verbatim: preferences.colours))
    }
}

extension Preferences {
    /// Stands before the kept name of an imported theme, so that none is
    /// taken for one of the app's own.
    static let mark = "◆ "

    /// What can be chosen, by the names they are kept under.
    var colourChoices: [String] {
        ["System", Theme.light.name, Theme.dark.name, Theme.oled.name] + [custom?.name].compactMap { $0 }
    }

    /// What is chosen, as people read it; one that is no more is the dark.
    var colours: String { Self.colours(colourChoices.contains(choice) ? choice : Theme.dark.name) }

    static func colours(_ kept: String) -> String {
        switch kept {
        case "System": String(localized: "System")
        case Theme.light.name: String(localized: "Light")
        case Theme.dark.name: String(localized: "Dark")
        case Theme.oled.name: "OLED"
        default: kept.hasPrefix(mark) ? String(kept.dropFirst(mark.count)) : kept
        }
    }
}
