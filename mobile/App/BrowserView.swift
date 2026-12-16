import MoonshipBridge
import SwiftUI
import WebKit

struct PageView: UIViewRepresentable {
    let page: Page
    let fullScreen: Bool
    func makeUIView(context: Context) -> WKWebView { page.web }
    func updateUIView(_ uiView: WKWebView, context: Context) {
        // The full-screen frame already excludes the camera. Applying
        // the side bar inset again leaves a blank column in the webpage.
        let mode: UIScrollView.ContentInsetAdjustmentBehavior = fullScreen ? .never : .automatic
        if uiView.scrollView.contentInsetAdjustmentBehavior != mode {
            uiView.scrollView.contentInsetAdjustmentBehavior = mode
        }
    }
}

struct BrowserView: View {
    let host: Computer
    @Bindable var browser: Browser
    @Environment(\.theme) private var theme
    @Environment(Fleet.self) private var fleet
    @State private var address = ""
    let embedded: Bool
    init(host: Computer, embedded: Bool = false) {
        self.embedded = embedded
        self.host = host
        browser = host.browser
    }

    var body: some View {
        VStack {
            HStack {
                Button("Close", systemImage: "xmark") {
                    if embedded { browser.dockedTo = nil } else { fleet.panel = nil }
                }
                TextField("Address", text: $address).textInputAutocapitalization(.never).autocorrectionDisabled()
                    .keyboardType(.URL).onSubmit { browser.visit(address, replacing: browser.selected) }
                Button("New tab", systemImage: "plus") {
                    browser.selected = nil
                    address = ""
                }
            }.labelStyle(.iconOnly).padding()
            if let failure = browser.failure { Text(failure) }
            if let page = browser.current { PageView(page: page, fullScreen: true).id(page.id) } else { Spacer() }
        }.onChange(of: browser.current?.address, initial: true) { address = browser.current?.address ?? "" }
            .alert(
                "Open tunnel?",
                isPresented: Binding(get: { browser.pending != nil }, set: { if !$0 { browser.pending = nil } }),
                presenting: browser.pending
            ) { site in
                Button("Open tunnel") { browser.preview(site, on: host.ssh, direct: host.directDestination) }
                Button("Cancel", role: .cancel) {}
            } message: { site in
                Text(site.url.absoluteString)
            }
    }
}
