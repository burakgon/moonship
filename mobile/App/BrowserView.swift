import MoonshipBridge
import SwiftUI
import WebKit

struct PageView: UIViewRepresentable {
    let page: Page
    let fullScreen: Bool
    var bottom: CGFloat = 0
    func makeUIView(context: Context) -> WKWebView { page.web }
    func updateUIView(_ uiView: WKWebView, context: Context) {
        // The full-screen frame already excludes the camera. Applying
        // the side bar inset again leaves a blank column in the webpage.
        let mode: UIScrollView.ContentInsetAdjustmentBehavior = fullScreen ? .never : .automatic
        if uiView.scrollView.contentInsetAdjustmentBehavior != mode {
            uiView.scrollView.contentInsetAdjustmentBehavior = mode
        }
        // The page goes on under the floating bar and can scroll out of it.
        if uiView.scrollView.contentInset.bottom != bottom {
            uiView.scrollView.contentInset.bottom = bottom
            uiView.scrollView.verticalScrollIndicatorInsets.bottom = bottom
        }
        uiView.isFindInteractionEnabled = true
    }
}

/// The browser uses the whole display: the page, and one floating bar with
/// back, forward, the address, the tabs and "…".
struct BrowserView: View {
    let host: Computer
    @Bindable var browser: Browser
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @State private var address = ""
    @State private var selection: TextSelection?
    @State private var editing = false
    @State private var tabs = false
    @State private var capture: Capture?
    @FocusState private var focused: Bool
    let embedded: Bool

    init(host: Computer, embedded: Bool = false) {
        self.embedded = embedded
        self.host = host
        browser = host.browser
    }

    var body: some View {
        ZStack(alignment: .bottom) {
            if let page = browser.current, !editing {
                PageView(page: page, fullScreen: true, bottom: 76).id(page.id).ignoresSafeArea()
            } else {
                BrowserStart(host: host, browser: browser) { url in
                    editing = false
                    browser.visit(url, replacing: nil)
                }
            }
            bar
        }
        .background(Color(rgb: theme.background).ignoresSafeArea())
        .tint(.primary)
        .statusBarHidden(browser.current != nil && !editing)
        .sheet(isPresented: $tabs) { NavigationStack { BrowserTabs(browser: browser) } }
        .fullScreenCover(item: $capture) { capture in
            MarkupView(capture: capture, host: host, terminal: host.selectedTerminal)
        }
        .alert(
            "Open tunnel?",
            isPresented: Binding(get: { browser.pending != nil }, set: { if !$0 { browser.pending = nil } }),
            presenting: browser.pending
        ) { site in
            Button("Open tunnel") { browser.preview(site, on: host.ssh, direct: host.directDestination) }
            Button("Cancel", role: .cancel) {}
        } message: { site in
            Text("\(site.url.absoluteString) is on \(fleet.computerName(host)). It opens through a private tunnel.")
        }
        .onChange(of: browser.current?.address, initial: true) { address = browser.current?.address ?? "" }
        .onChange(of: browser.current?.id) { _, page in if page != nil { editing = false } }
        .onAppear { if browser.current == nil { editing = true } }
    }

    private var bar: some View {
        VStack(spacing: 6) {
            if let failure = browser.failure ?? browser.current?.failure {
                Text(verbatim: failure).font(.footnote).foregroundStyle(Ink.failed).padding(.horizontal, 14)
                    .padding(.vertical, 8).glassEffect(in: .rect(cornerRadius: 14))
            }
            HStack(spacing: 6) {
                Button("Close", systemImage: "xmark") {
                    if embedded { browser.dockedTo = nil } else { fleet.panel = nil }
                }
                .accessibilityIdentifier("browser-close")
                if let page = browser.current, !editing {
                    Button("Back", systemImage: "chevron.backward") { page.web.goBack() }.disabled(!page.back)
                    Button("Forward", systemImage: "chevron.forward") { page.web.goForward() }.disabled(!page.next)
                }
                field
                if !editing {
                    Button {
                        tabs = true
                    } label: {
                        Text(browser.pages.count, format: .number).font(.footnote.weight(.semibold)).monospacedDigit()
                            .frame(minWidth: 20, minHeight: 20)
                            .overlay { RoundedRectangle(cornerRadius: 5).strokeBorder(.primary, lineWidth: 1.4) }
                            .frame(width: 44, height: 44)
                    }
                    .accessibilityLabel("Tabs").accessibilityIdentifier("browser-tabs")
                    if let page = browser.current { menu(page) }
                }
            }
            .labelStyle(.iconOnly).buttonStyle(.plain).font(.system(size: 17, weight: .medium))
            .padding(.horizontal, 6).frame(height: 54)
            .glassEffect(in: .capsule)
        }
        .padding(.horizontal, 10).padding(.bottom, 6)
        .environment(\.colorScheme, barScheme)
    }

    /// Over a page, the page's appearance; else the app's.
    private var barScheme: ColorScheme {
        if let page = browser.current, !editing { return page.light ? .light : .dark }
        return theme.isDark ? .dark : .light
    }

    @ViewBuilder private var field: some View {
        if editing {
            TextField("Address or port", text: $address, selection: $selection)
                .textInputAutocapitalization(.never).autocorrectionDisabled().keyboardType(.URL).submitLabel(.go)
                .focused($focused).font(.body)
                .onSubmit {
                    editing = false
                    browser.visit(address, replacing: browser.current?.id)
                }
                .padding(.horizontal, 12).frame(maxWidth: .infinity, minHeight: 38)
                .background(Ink.field.opacity(0.7), in: .capsule)
                .onAppear {
                    focused = true
                    selection = TextSelection(range: address.startIndex..<address.endIndex)
                }
                .accessibilityIdentifier("browser-address")
            if browser.current != nil {
                Button("Cancel") { editing = false }.labelStyle(.titleOnly).font(.body).padding(.horizontal, 6)
            }
        } else {
            Button {
                editing = true
            } label: {
                HStack(spacing: 6) {
                    if browser.current?.loading == true { ProgressView().controlSize(.mini) }
                    Text(verbatim: browser.current.map(Self.place) ?? String(localized: "Address or port"))
                        .lineLimit(1).truncationMode(.middle)
                }
                .font(.subheadline.weight(.medium)).frame(maxWidth: .infinity, minHeight: 38)
                .background(Ink.field.opacity(0.5), in: .capsule).contentShape(.capsule)
            }
            .accessibilityIdentifier("browser-address")
        }
    }

    /// The host and port, as a person reads where they are.
    static func place(_ page: Page) -> String {
        let url = page.displayURL ?? page.site.url
        let host = url.host ?? url.absoluteString
        return url.port.map { host + ":" + String($0) } ?? host
    }

    private func menu(_ page: Page) -> some View {
        Menu {
            Button("Reload", systemImage: "arrow.clockwise") { page.web.reload() }
            Button("Find on page", systemImage: "magnifyingglass") {
                page.web.findInteraction?.presentFindNavigator(showingReplace: false)
            }
            Toggle(
                isOn: Binding(
                    get: { page.desktop },
                    set: {
                        page.desktop = $0
                        page.web.reload()
                    })
            ) {
                Label("Desktop site", systemImage: "desktopcomputer")
            }
            if let url = page.displayURL ?? Optional(page.site.url) { ShareLink(item: url) }
            Button("Mark up and send to agent", systemImage: "pencil.tip.crop.circle") { snapshot(page) }
                .disabled(host.selectedTerminal == nil)
            Divider()
            Button("New tab", systemImage: "plus") {
                address = ""
                editing = true
            }
            Button("Close tab", systemImage: "xmark", role: .destructive) { browser.close(page) }
        } label: {
            Image(systemName: "ellipsis").frame(width: 44, height: 44).contentShape(.rect)
        }
        .menuIndicator(.hidden)
        .accessibilityLabel("Page options").accessibilityIdentifier("browser-menu")
    }

    private func snapshot(_ page: Page) {
        page.web.takeSnapshot(with: nil) { image, _ in
            guard let image else { return }
            Task { @MainActor in capture = Capture(image: image) }
        }
    }
}

/// The empty page: an address, and the development servers the computer
/// runs. Opening one forwards it; Stop closes a forwarded one.
private struct BrowserStart: View {
    let host: Computer
    let browser: Browser
    let open: (String) -> Void
    @State private var report: AppInventory.Report?
    @State private var failed = false

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                Text("Development servers on \(host.profile.name)").font(.footnote.weight(.semibold))
                    .foregroundStyle(Ink.secondary).padding(.horizontal, 20).padding(.top, 70).padding(.bottom, 6)
                if let report {
                    if report.rows.isEmpty {
                        Text("None running.").foregroundStyle(Ink.tertiary).padding(.horizontal, 20)
                    }
                    ForEach(report.rows) { server in
                        let page = browser.pages.first { $0.forward?.remotePort == Int(server.port) && !$0.stopped }
                        HStack(spacing: 12) {
                            Image(systemName: "globe").foregroundStyle(Ink.secondary)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(verbatim: server.runtime).font(.body.weight(.medium))
                                Text(verbatim: server.endpoint).font(.footnote.monospaced())
                                    .foregroundStyle(Ink.secondary)
                            }
                            Spacer()
                            if let page {
                                Button("Stop") { browser.close(page) }.buttonStyle(.bordered)
                                    .accessibilityIdentifier("server-stop")
                            }
                        }
                        .padding(.horizontal, 20).frame(minHeight: 56).contentShape(.rect)
                        .onTapGesture {
                            if let page {
                                browser.selected = page.id
                            } else if let site = try? Site("http://" + server.endpoint) {
                                // Opening one is what forwards it: no second question.
                                browser.preview(site, on: host.ssh, direct: host.directDestination)
                            }
                        }
                        .accessibilityAddTraits(.isButton)
                        .accessibilityIdentifier("running-server")
                    }
                } else if failed {
                    Text("Moonship couldn’t read the servers on this computer.").foregroundStyle(Ink.tertiary)
                        .padding(.horizontal, 20)
                } else {
                    ProgressView().padding(.horizontal, 20)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .task(id: host.connectionID) {
            do { report = try await AppInventory.servers(host) } catch { failed = true }
        }
    }
}

/// The open pages, to switch to or close.
private struct BrowserTabs: View {
    let browser: Browser
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        List {
            ForEach(browser.pages) { page in
                Button {
                    browser.selected = page.id
                    dismiss()
                } label: {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(verbatim: page.title.isEmpty ? BrowserView.place(page) : page.title).lineLimit(1)
                        Text(verbatim: BrowserView.place(page)).font(.caption).foregroundStyle(Ink.secondary)
                    }
                }
                .foregroundStyle(.primary)
                .swipeActions { Button("Close", role: .destructive) { browser.close(page) } }
            }
        }
        .navigationTitle("Tabs").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } }
        }
        .tint(.primary)
        .presentationDetents([.medium, .large])
    }
}
