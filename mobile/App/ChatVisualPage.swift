import MoonshipBridge
import SwiftUI
import WebKit

/// A page that an agent drew, large: over its chat, or beside it where there is room. It moves and is brought
/// closer as any page is, and can be handed on as a file or as a picture.
struct ChatVisualPage: View {
    let host: Computer
    let terminal: Terminal
    let page: DrawnPage
    @State private var large = VisualLarge()
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.colorSchemeContrast) private var contrast
    @PageStack private var stack
    @ScaledMetric(relativeTo: .body) private var text = ChatType.text

    var body: some View {
        let visuals = terminal.chatFeed().visuals
        let one = visuals.page(page.file)
        let stand = large.hasStopped ? .why(.stopped) : visuals.stand(one)
        Group {
            switch stand {
            case .drawn(let drawn):
                VisualLargeSlot(
                    drawn: drawn, look: .of(theme, contrast: contrast, letters: text / ChatType.text), large: large,
                    times: large.times, visuals: visuals
                ) { fleet.press($0, on: host, in: terminal) }
                .ignoresSafeArea(.container, edges: .bottom)
                .accessibilityIdentifier("chat-page-large")
            case .coming: ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            default:
                ScrollView {
                    ChatVisualCard(page: page, stand: stand, computer: fleet.computerName(host)) {
                        if large.hasStopped { large.tryAgain() } else { visuals.goesOn(one) }
                    }
                    .padding(Measure.edge)
                }
            }
        }
        .background(Color(rgb: theme.background))
        .onAppear { visuals.shows(large: page.file, true) }
        .onDisappear { visuals.shows(large: page.file, false) }
        .navigationTitle(Text(verbatim: ChatVisible.text(page.title))).navigationBarTitleDisplayMode(.inline)
        .toolbar {
            PageMenu {
                if stack.beside {
                    Button("Open Large", systemImage: "arrow.up.left.and.arrow.down.right") {
                        fleet.pages = [WorkRoute(.visual(page), terminal, on: host)]
                    }
                }
                Section {
                    Button("Share Page…", systemImage: "square.and.arrow.up") { large.share(page) }
                    Button("Share Picture…", systemImage: "photo") { large.sharePicture(page) }
                }
                .disabled(!large.isThere)
            }
        }
    }
}

/// The view of a page that is shown large, for as long as it is.
@MainActor @Observable final class VisualLarge {
    /// It ended, and once more after it was loaded again.
    private(set) var hasStopped = false
    /// There is something of it to hand on.
    private(set) var isThere = false
    /// How often it was ended by the system while the app was away: it is made anew then.
    private(set) var times = 0
    @ObservationIgnored private(set) var web: VisualWeb?
    @ObservationIgnored private var coming: Task<Void, Never>?
    @ObservationIgnored fileprivate var opens: (URL) -> Void = { _ in }

    fileprivate func shows(_ drawn: VisualPage.Drawn, _ look: VisualLook, of visuals: VisualPages, in place: UIView) {
        if let web, web.drawn == drawn {
            web.wear(look)
            if web.web.superview !== place { lies(web, in: place) }
            return
        }
        coming?.cancel()
        coming = Task { [weak self, weak place] in
            await VisualDoor.shared.open()
            let list = try? await VisualRules.list(net: !drawn.sealed)
            guard !Task.isCancelled, let self, let place else { return }
            guard let list else { return hasStopped = true }
            leaves()
            let store = VisualPool.shared.store(of: visuals)
            let web = VisualWeb(drawn, look: look, list: list, store: store, size: place.bounds.size, isLarge: true) {
                [weak self] in self?.heard($0)
            }
            self.web = web
            lies(web, in: place)
        }
    }

    private func lies(_ web: VisualWeb, in place: UIView) {
        web.web.frame = place.bounds
        web.web.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        place.addSubview(web.web)
    }

    private func heard(_ told: VisualWeb.Told) {
        switch told {
        case .loaded: isThere = true
        case .link(let url): opens(url)
        case .stopped:
            leaves()
            hasStopped = true
        case .gone:
            leaves()
            times += 1
        case .high, .used: break
        }
    }

    func tryAgain() { hasStopped = false }

    private func leaves() {
        web?.close()
        web = nil
        if isThere { isThere = false }
    }

    func close() {
        coming?.cancel()
        coming = nil
        leaves()
    }

    // MARK: Handing it on

    /// The page as a file, which any browser shows.
    func share(_ page: DrawnPage) {
        guard let web, let file = VisualShare.file(Data(web.drawn.html.utf8), named: page.title, "html") else { return }
        VisualShare.show(file, over: web.web, dark: web.look.isDark)
    }

    /// All of it as it stands now, also what is out of sight.
    func sharePicture(_ page: DrawnPage) {
        Task {
            guard let web, let data = await web.whole()?.pngData(), let file = VisualShare.file(data, named: page.title, "png")
            else { return }
            VisualShare.show(file, over: web.web, dark: web.look.isDark)
        }
    }
}

private struct VisualLargeSlot: UIViewRepresentable {
    let drawn: VisualPage.Drawn
    let look: VisualLook
    let large: VisualLarge
    let times: Int
    let visuals: VisualPages
    let opens: (URL) -> Void

    func makeUIView(context: Context) -> UIView {
        let place = UIView()
        place.clipsToBounds = true
        return place
    }

    func updateUIView(_ place: UIView, context: Context) {
        large.opens = opens
        large.shows(drawn, look, of: visuals, in: place)
    }

    func makeCoordinator() -> VisualLarge { large }

    static func dismantleUIView(_ place: UIView, coordinator: VisualLarge) {
        // Another view of the same page may have it by now, as where the device was folded.
        if coordinator.web?.web.superview === place || coordinator.web == nil { coordinator.close() }
    }
}

/// A file that is handed on, and is there only for as long as that takes.
@MainActor enum VisualShare {
    static func name(_ title: String, _ ending: String) -> String {
        let name = String(
            ChatVisible.text(title).map { "/\\:*?\"<>|\n\r\t".contains($0) ? "-" : $0 }.drop { $0 == "." || $0.isWhitespace }.prefix(80))
        return (name.isEmpty ? "page" : name) + "." + ending
    }

    static func file(_ data: Data, named title: String, _ ending: String) -> URL? {
        let folder = FileManager.default.temporaryDirectory.appending(path: "chat-pages/\(UUID().uuidString)", directoryHint: .isDirectory)
        let file = folder.appending(path: name(title, ending))
        do {
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try data.write(to: file, options: .completeFileProtection)
            return file
        } catch { return nil }
    }

    /// Opened by itself: the system's own link to its share sheet does nothing in the menu of a Duo's column.
    static func show(_ file: URL, over view: UIView, dark: Bool) {
        guard let stage = sequence(first: view as UIResponder, next: \.next).lazy.compactMap({ $0 as? UIViewController }).first
        else { return }
        let sheet = UIActivityViewController(activityItems: [file], applicationActivities: nil)
        sheet.overrideUserInterfaceStyle = dark ? .dark : .light
        sheet.popoverPresentationController?.sourceView = view
        sheet.popoverPresentationController?.sourceRect = CGRect(x: view.bounds.maxX - 24, y: 0, width: 1, height: 1)
        sheet.completionWithItemsHandler = { _, _, _, _ in
            try? FileManager.default.removeItem(at: file.deletingLastPathComponent())
        }
        stage.present(sheet, animated: true)
    }
}
