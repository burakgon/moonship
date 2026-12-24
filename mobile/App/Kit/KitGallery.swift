#if DEBUG && targetEnvironment(simulator)
    import SwiftUI

    /// Every piece of the kit in its states on one scrolling page, to check
    /// them in each theme and text size before a screen uses them. The app
    /// shows it instead of its root when launched with `-MoonshipTestKit`
    /// (and `-MoonshipTestTheme OLED|Midnight|Daylight` for the first theme).
    /// It reaches no computer. Its words are samples, so none is localized.
    struct KitGallery: View {
        static var asked: Bool { ProcessInfo.processInfo.arguments.contains("-MoonshipTestKit") }

        private static let themes: [Theme] = [.oled, .dark, .light]
        private static var firstTheme: String {
            let arguments = ProcessInfo.processInfo.arguments
            if let at = arguments.firstIndex(of: "-MoonshipTestTheme"), at + 1 < arguments.count,
                themes.contains(where: { $0.name == arguments[at + 1] })
            {
                return arguments[at + 1]
            }
            return Theme.oled.name
        }
        private static let sizes: [DynamicTypeSize] = [.large, .xxxLarge, .accessibility2]
        /// The text size to open with (`-MoonshipTestKitSize xxxLarge|accessibility2`) and the
        /// section to open at (`-MoonshipTestKitAt NoticeLine`, a section's first word), so a
        /// picture can be taken of any part without a finger.
        private static func argument(_ name: String) -> String? {
            let arguments = ProcessInfo.processInfo.arguments
            guard let at = arguments.firstIndex(of: name), at + 1 < arguments.count else { return nil }
            return arguments[at + 1]
        }
        private static var firstSize: DynamicTypeSize {
            switch argument("-MoonshipTestKitSize") {
            case "xxxLarge": .xxxLarge
            case "accessibility2": .accessibility2
            default: .large
            }
        }

        @State private var themeName = KitGallery.firstTheme
        @State private var size = KitGallery.firstSize
        @State private var tab = 3
        @State private var mode = "chat"
        @State private var said = "—"
        @State private var renaming: Int?
        @State private var closing: Int?
        @State private var naming = false
        @State private var asking = false
        @State private var name = ""
        @State private var remaining = 0.65

        private var theme: Theme { Self.themes.first { $0.name == themeName } ?? .oled }

        private static let tabs: [TabChips<Int>.Item] = [
            .init(id: 1, title: "Fix the list of projects", sign: .working, testID: "workspace-tab-1"),
            .init(id: 2, title: "zsh", shell: true),
            .init(id: 3, title: "Waiting", sign: .question),
            .init(id: 4, title: "Review of render.rs", sign: .done),
            .init(id: 5, title: "Bench", sign: .limit),
            .init(id: 6, title: "Release notes", sign: .failed),
            .init(id: 7, title: "Helper", sign: .idle),
            .init(id: 8, title: "cargo watch", shell: true),
        ]

        var body: some View {
            NavigationStack {
                ScrollViewReader { reader in
                    ScrollView {
                        VStack(alignment: .leading, spacing: 28) {
                            settings
                            section("Plane · Brand") { planes }
                            section("StatusGlyph") { glyphs }
                            section("ProjectBadge") { badges }
                            section("GlassCircle") { circles }
                            section("MainAction") { actions }
                            section("AskPlane · AnswerPair") { asks }
                            section("StepLine") { steps }
                            section("NetLine") { nets }
                            section("NoticeLine") { notices }
                            section("SectionTitle") { titles }
                            section("TabChips") { chips }
                            section("NameAlert · AskBeside") { questions }
                            section("pageFoot · FootGround · firstRowStrip") { pages }
                            Text(verbatim: "Son: \(said)").font(.footnote).foregroundStyle(.secondary)
                        }
                        .padding(.horizontal, Measure.margin).padding(.vertical, 12)
                    }
                    .task {
                        guard let at = Self.argument("-MoonshipTestKitAt") else { return }
                        try? await Task.sleep(for: .milliseconds(300))
                        reader.scrollTo(at, anchor: .top)
                    }
                }
                .background(Plane.ground)
                .navigationTitle(Text(verbatim: "Kit"))
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    PageMenu {
                        Button { said = "Yeniden Adlandır…" } label: {
                            Label { Text(verbatim: "Yeniden Adlandır…") } icon: { Image(systemName: "pencil") }
                        }
                        Button(role: .destructive) { said = "Sil…" } label: {
                            Label { Text(verbatim: "Sil…") } icon: { Image(systemName: "trash") }
                        }
                    }
                }
                .nameAlert(
                    Text(verbatim: "Sekmeyi Yeniden Adlandır"), item: $renaming, text: $name,
                    prompt: Text(verbatim: "Waiting"), confirm: Text(verbatim: "Adlandır")
                ) { id, typed in said = "tab \(id) → “\(typed)”" }
                .nameAlert(
                    Text(verbatim: "Oturum Aç"), isPresented: $naming, text: $name,
                    prompt: Text(verbatim: "Oturumun adı"), confirm: Text(verbatim: "Aç"),
                    message: Text(verbatim: "Bu adda bir oturum varsa ona bağlanılır.")
                ) { typed in said = "oturum “\(typed)”" }
            }
            .environment(\.theme, theme)
            .preferredColorScheme(theme.isDark ? .dark : .light)
            .dynamicTypeSize(size)
            .tint(Color.primary)
        }

        private var settings: some View {
            VStack(alignment: .leading, spacing: Measure.gap) {
                Picker(selection: $themeName) {
                    ForEach(Self.themes) { Text(verbatim: $0.name).tag($0.name) }
                } label: {
                    Text(verbatim: "Tema")
                }
                .pickerStyle(.segmented)
                Picker(selection: $size) {
                    ForEach(Self.sizes, id: \.self) { Text(verbatim: "\($0)").tag($0) }
                } label: {
                    Text(verbatim: "Yazı boyu")
                }
                .pickerStyle(.segmented)
            }
        }

        private func section(_ title: String, @ViewBuilder _ content: () -> some View) -> some View {
            VStack(alignment: .leading, spacing: 12) {
                Text(verbatim: title).font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                content()
            }
            .id(title.split(separator: " ").first.map(String.init) ?? title)
        }

        private var planes: some View {
            HStack(spacing: Measure.gap) {
                swatch("ground", Plane.ground)
                swatch("raised", Plane.raised)
                swatch("field", Plane.field)
                swatch("line", Plane.line)
                swatch("blue", Brand.blue)
            }
        }

        private func swatch(_ name: String, _ style: some ShapeStyle) -> some View {
            VStack(spacing: 4) {
                RoundedRectangle(cornerRadius: 10).fill(style).frame(height: 44)
                    .overlay { RoundedRectangle(cornerRadius: 10).strokeBorder(Color.primary.opacity(0.2)) }
                Text(verbatim: name).font(.caption2).foregroundStyle(.secondary)
            }
        }

        private var glyphs: some View {
            VStack(alignment: .leading, spacing: 10) {
                ForEach([13, 18, 20, 28] as [CGFloat], id: \.self) { size in
                    HStack(spacing: 14) {
                        ForEach(
                            [.working, .question, .done, .limit, .failed, .asleep, .waking, .idle]
                                as [StatusGlyph.State], id: \.self
                        ) {
                            StatusGlyph(state: $0, size: size)
                        }
                        Text(verbatim: "\(Int(size)) pt").font(.caption).foregroundStyle(.secondary)
                    }
                }
            }
        }

        private var badges: some View {
            HStack(spacing: 12) {
                ProjectBadge(letters: "Or", tint: .yellow)
                ProjectBadge(letters: "No", tint: .green)
                ProjectBadge(letters: "Mo", hue: 2, dark: theme.isDark)
                ProjectBadge(letters: "Ap", hue: 5, dark: theme.isDark, size: 38)
                ProjectBadge(letters: "Ka", hue: 1, dark: theme.isDark, closed: true)
            }
        }

        private var circles: some View {
            HStack(spacing: 12) {
                GlassCircle(Text(verbatim: "Terminal"), systemImage: mode == "chat" ? "apple.terminal" : "bubble.left") {
                    mode = mode == "chat" ? "terminal" : "chat"
                }
                GlassCircle(Text(verbatim: "Tam Ekrandan Çık"), systemImage: "arrow.down.right.and.arrow.up.left") {
                    said = "Tam Ekrandan Çık"
                }
                GlassCircleMenu(Text(verbatim: "Ekle"), systemImage: "plus") {
                    Button { said = "Dosya…" } label: { Text(verbatim: "Dosya…") }
                    Button { said = "Fotoğraf…" } label: { Text(verbatim: "Fotoğraf…") }
                }
            }
        }

        private var actions: some View {
            VStack(spacing: 22) {
                MainAction(Text(verbatim: "3 Dosyayı Commit Et…")) { said = "commit" }
                MainAction(Text(verbatim: "2 Commit’i Gönder"), busy: true) {}
                MainAction(Text(verbatim: "Pull Request Aç…")) {}.disabled(true)
            }
            .padding(.horizontal, -Measure.margin).padding(.bottom, 9)
        }

        private var asks: some View {
            VStack(spacing: 12) {
                AskPlane(sign: .question, title: Text(verbatim: "src/pane.rs düzenlensin mi?"), trailing: Text(verbatim: "+3 −1")) {
                    Text(verbatim: "- let rows = all\n+ let rows = changed").font(.footnote.monospaced())
                        .foregroundStyle(.secondary)
                    AnswerPair(
                        plain: Text(verbatim: "İzin Verme"), main: Text(verbatim: "İzin Ver"),
                        plainID: "ask-deny", mainID: "ask-allow",
                        onPlain: { said = "İzin Verme" }, onMain: { said = "İzin Ver" })
                }
                AskPlane(
                    sign: .question, title: Text(verbatim: "Which screen should I measure next?"), folded: true,
                    unfold: { said = "açıldı" }
                ) {
                    EmptyView()
                }
                AskPlane(sign: .limit, title: Text(verbatim: "Plan doldu"), trailing: Text(verbatim: "12:58’de yenilenir")) {
                    AnswerPair(
                        plain: Text(verbatim: "Şununla Sürdür…"), main: Text(verbatim: "12:58’de Sürdür"),
                        mainEnabled: false, onPlain: {}, onMain: {})
                }
                AnswerPair(
                    plain: Text(verbatim: "Sıraya Al"), main: Text(verbatim: "Şimdi Gönder"),
                    onPlain: { said = "Sıraya Al" }, onMain: { said = "Şimdi Gönder" })
            }
        }

        private var steps: some View {
            VStack(spacing: 12) {
                StepLine(
                    step: Text(verbatim: "Fold the field’s row"), count: Text(verbatim: "2/3"),
                    detail: Text(verbatim: "1 ajan · 1 kabuk · 4 dk 49 sn"), shortDetail: Text(verbatim: "4 dk 49 sn")
                ) { said = "adımlar" }
                StepLine(
                    step: Text(verbatim: "Fold the field’s row"), count: Text(verbatim: "2/3"),
                    detail: Text(verbatim: "1 ajan · 1 kabuk · 4 dk 49 sn"), shortDetail: Text(verbatim: "4 dk 49 sn")
                )
                .frame(width: 280)
                StepLine(step: Text(verbatim: "Düşünüyor"))
            }
        }

        private var nets: some View {
            VStack(spacing: 12) {
                NetLine(.offline, text: Text(verbatim: "Studio bağlı değil"), actionTitle: Text(verbatim: "Bağlan")) {
                    said = "Bağlan"
                }
                NetLine(.dialing, text: Text(verbatim: "Studio’ya bağlanıyor"))
                NetLine(.needsYou, text: Text(verbatim: "Giriş gerekli"), actionTitle: Text(verbatim: "Giriş Yap")) {}
                NetLine(.failed, text: Text(verbatim: "Girdi gönderilmedi"), actionTitle: Text(verbatim: "Yazmayı Sürdür")) {}
            }
        }

        private var notices: some View {
            VStack(spacing: 12) {
                NoticeLine(Text(verbatim: "Bitti olarak işaretlendi"), undoID: "list-undo") { said = "Geri Al" }
                NoticeLine(Text(verbatim: "“Waiting” kapanıyor"), remaining: remaining) { said = "Geri Al" }
                NoticeLine(Text(verbatim: "Bağlantı kopyalandı"), undo: nil)
                Slider(value: $remaining) { Text(verbatim: "Kalan") }
            }
        }

        private var titles: some View {
            List {
                Section {
                    Text(verbatim: "Waiting · src/pane.rs")
                } header: {
                    SectionTitle(Text(verbatim: "Sizi bekleyenler"))
                }
                Section {
                    Text(verbatim: "Review of render.rs bitti")
                } header: {
                    SectionTitle(Text(verbatim: "Olup bitenler"))
                }
            }
            .listStyle(.plain)
            .scrollDisabled(true)
            .frame(height: 220)
        }

        private var chips: some View {
            VStack(alignment: .leading, spacing: 12) {
                TabChips(
                    tabs: Self.tabs, selected: $tab,
                    rename: { name = ""; renaming = $0 },
                    close: { closing = $0 })
                TabChips(tabs: Array(Self.tabs.prefix(2)), selected: $tab)
            }
            .askBeside(
                Text(verbatim: "“\(Self.tabs.first { $0.id == closing }?.title ?? "")” kapatılsın mı?"),
                item: $closing, message: Text(verbatim: "Claude Code çalışıyor. 2 yardımcısı var.")
            ) { id in
                Button(role: .destructive) { said = "kapat \(id)" } label: { Text(verbatim: "Sekmeyi Kapat") }
                Button(role: .destructive) { said = "yardımcılarla kapat \(id)" } label: {
                    Text(verbatim: "Yardımcılarıyla Birlikte Kapat")
                }
            }
        }

        private var questions: some View {
            HStack(spacing: 12) {
                Button { name = ""; naming = true } label: { Text(verbatim: "Ad sor") }
                    .buttonStyle(.bordered)
                Button { asking = true } label: { Text(verbatim: "Yanında sor") }
                    .buttonStyle(.bordered)
                    .askBeside(Text(verbatim: "Şuna kadar ertele"), isPresented: $asking) {
                        ForEach(["1 Saat Sonra", "Bu Akşam", "Yarın"], id: \.self) { when in
                            Button { said = when } label: { Text(verbatim: when) }
                        }
                    }
            }
            .buttonBorderShape(.capsule)
        }

        private var pages: some View {
            VStack(alignment: .leading, spacing: 12) {
                NavigationLink { FootPage() } label: { Text(verbatim: "Ayağında ana eylem ve alan olan sayfa") }
                NavigationLink { FirstRowPage(tabs: Self.tabs) } label: { Text(verbatim: "İlk satırda sekmeler") }
            }
        }
    }

    /// A page with its main action at the foot, and a field on the foot's ground.
    private struct FootPage: View {
        @State private var words = ""
        @State private var busy = false

        var body: some View {
            List(0..<40, id: \.self) { Text(verbatim: "Satır \($0)") }
                .listStyle(.plain)
                .navigationTitle(Text(verbatim: "Değişiklikler"))
                .navigationBarTitleDisplayMode(.inline)
                .pageFoot {
                    VStack(spacing: 14) {
                        TextField(text: $words, prompt: Text(verbatim: "Commit mesajı")) { Text(verbatim: "Mesaj") }
                            .padding(.horizontal, Measure.inset).frame(minHeight: Measure.target)
                            .background(Plane.field, in: .capsule)
                            .padding(.horizontal, Measure.margin)
                        MainAction(Text(verbatim: "3 Dosyayı Commit Et…"), busy: busy) { busy.toggle() }
                    }
                    .padding(.bottom, 17)
                    .background { FootGround() }
                }
        }
    }

    /// The cover's tight top: the tabs in the first row over what scrolls.
    private struct FirstRowPage: View {
        let tabs: [TabChips<Int>.Item]
        @State private var tab = 1
        @State private var strip = true
        @Environment(\.dismiss) private var dismiss

        var body: some View {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    Button { dismiss() } label: { Text(verbatim: "Geri") }
                    Toggle(isOn: $strip) { Text(verbatim: "Şerit (klavye kapalı)") }
                    ForEach(0..<30, id: \.self) {
                        Text(verbatim: "Each row keeps a revision now, and redraw skips the rows whose revision did not change. \($0)")
                    }
                }
                .padding(.horizontal, Measure.margin)
            }
            .firstRowStrip(true, showsStrip: strip) { TabChips(tabs: tabs, selected: $tab) }
            .toolbarVisibility(.hidden, for: .navigationBar)
        }
    }
#endif
