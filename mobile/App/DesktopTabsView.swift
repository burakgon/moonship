import MoonshipBridge
import SwiftUI

struct DesktopTabsView: View {
    @Environment(Fleet.self) private var fleet
    @State private var preview: DesktopPreview
    @Environment(\.theme) private var theme
    @Environment(\.scenePhase) private var phase
    @State private var confirmRecording = false
    @State private var immersive = false

    init(host: Computer, terminal: Terminal) {
        _preview = State(initialValue: DesktopPreview(host: host, terminal: terminal))
    }

    var body: some View {
        @Bindable var view = preview
        Group {
            if !preview.connected { invitation } else if let page = preview.selected { viewer(page) } else { tabs }
        }
        .fullScreenSurface(immersive, source: preview.photo?.size)
        .overlay { if preview.busy { ProgressView().padding(20).glassEffect() } }
        .sheetTitle("Desktop tabs")
        .overlay {
            if immersive {
                FloatingControls {
                    RestoreControls { immersive = false }.accessibilityIdentifier("desktop-restore")
                }
            }
        }
        .toolbar(immersive ? .hidden : .automatic, for: .navigationBar)
        .statusBarHidden(immersive)
        .persistentSystemOverlays(immersive ? .hidden : .automatic)
        .onChange(of: preview.selected?.id) { immersive = false }
        .onChange(of: preview.photo == nil) { if preview.photo == nil { immersive = false } }
        .toolbar {
            if let page = preview.selected {
                ToolbarItem(placement: .principal) {
                    VStack(spacing: 1) {
                        if !page.title.isEmpty {
                            Text(verbatim: page.title).font(.subheadline.weight(.medium))
                        }
                        Text(verbatim: page.host).font(.caption).foregroundStyle(.secondary)
                    }.lineLimit(1)
                }
            }
            if preview.host.directDestination != nil {
                ToolbarItem(placement: .primaryAction) {
                    Button("Live browser windows", systemImage: "play.rectangle") {
                        fleet.panel = .live(preview.host.id, .browser)
                    }.disabled(preview.started != nil)
                }
            }
            if preview.connected {
                ToolbarItem(placement: .primaryAction) {
                    if preview.selected != nil {
                        Button("All desktop tabs", systemImage: "square.on.square", action: preview.list)
                            .disabled(preview.busy || preview.started != nil)
                    } else {
                        Button("Refresh", systemImage: "arrow.clockwise", action: preview.list).disabled(preview.busy)
                    }
                }
            }
        }
        .interactiveDismissDisabled(preview.started != nil)
        .alert("Record this desktop tab?", isPresented: $confirmRecording) {
            Button("Record page") { preview.perform(.startRecording) }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text(
                "The computer records the visible page without audio. If you leave, it may continue for up to 60 seconds."
            )
        }
        .alert(
            "Desktop tabs",
            isPresented: Binding(
                get: { preview.issue != nil },
                set: { if !$0 { preview.issue = nil } })
        ) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: preview.issue ?? "")
        }
        .sheet(item: $view.detail) { report in
            NavigationStack {
                DesktopReportView(
                    report: report, server: preview.selected?.host ?? preview.host.profile.name,
                    choose: preview.perform)
            }
        }
        .fullScreenCover(item: $view.capture) { capture in
            MarkupView(capture: capture, host: preview.host, terminal: preview.terminal)
                .task { await keepPreviewAlive() }
        }
        .sheet(item: $view.movie) { clip in
            NavigationStack {
                MovieReview(clip: clip, host: preview.host, terminal: preview.terminal) { preview.movie = nil }
            }
        }
        .task(id: preview.connected) { await keepPreviewAlive() }
        .task(id: preview.started) {
            guard preview.started != nil else { return }
            do {
                try await Task.sleep(for: .seconds(58))
                while preview.busy { try await Task.sleep(for: .milliseconds(250)) }
                if !Task.isCancelled { preview.finishMovie() }
            } catch {}
        }
        .onChange(of: phase) { _, state in if state == .background { preview.clear() } }
        .onChange(of: preview.available) { _, value in if !value { preview.clear() } }
        .onChange(of: preview.host.connectionID) { _, _ in preview.clear() }
        .onDisappear { if preview.capture == nil { preview.clear() } }
    }

    // The parent view's task is suspended while a full-screen editor
    // covers it. Keep the original helper and tab until the editor closes.
    private func keepPreviewAlive() async {
        while preview.connected && !Task.isCancelled {
            do { try await Task.sleep(for: .seconds(40)) } catch { return }
            if phase == .active && preview.available { preview.keepAlive() }
        }
    }

    private var invitation: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 22) {
                HStack(spacing: 15) {
                    Image(systemName: "macwindow.on.rectangle")
                        .font(.system(size: 30, weight: .medium)).foregroundStyle(theme.tint.gradient)
                        .frame(width: 60, height: 60)
                        .background(theme.tint.opacity(0.12), in: .rect(cornerRadius: 18))
                        .accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: 4) {
                        Text(verbatim: "Chromium").font(.title.bold())
                        Text(verbatim: preview.host.profile.name).font(.subheadline).foregroundStyle(.secondary)
                    }
                }
                Text(
                    "Open the same tabs as your agents. Changes here affect the browser on your computer, including signed-in pages."
                )
                .fixedSize(horizontal: false, vertical: true)
                VStack(alignment: .leading, spacing: 12) {
                    Label("Keep Moonship open on the computer.", systemImage: "display")
                    Label(
                        "Uses SSH and a temporary Helper. Python 3 must be available on the computer.",
                        systemImage: "terminal")
                }.font(.subheadline).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                Button(action: preview.connect) {
                    Text("View desktop tabs").fontWeight(.semibold).frame(maxWidth: .infinity, minHeight: 32)
                }
                .prominentAction().disabled(preview.busy || !preview.available)
                .accessibilityIdentifier("desktop-connect")
            }
            .padding(24).frame(maxWidth: 490, alignment: .leading).padding(.top, 12)
        }.frame(maxWidth: .infinity)
    }

    private var tabs: some View {
        List {
            Section {
                ForEach(preview.rows) { page in
                    Button {
                        preview.show(page)
                    } label: {
                        HStack(spacing: 14) {
                            Image(systemName: page.visible ? "display" : "globe")
                                .foregroundStyle(theme.tint).frame(width: 38, height: 38)
                                .background(theme.tint.opacity(0.11), in: .rect(cornerRadius: 12))
                            VStack(alignment: .leading, spacing: 5) {
                                Text(verbatim: page.title.isEmpty ? page.host : page.title)
                                    .font(.headline).lineLimit(2)
                                Text(verbatim: "#\(page.terminal)  ·  " + page.host)
                                    .font(.caption).lineLimit(1).foregroundStyle(.secondary)
                            }
                            Spacer(minLength: 0)
                            if page.recording {
                                Image(systemName: "record.circle").foregroundStyle(StatusInk.error.color)
                                    .accessibilityLabel("Recording")
                            }
                            Image(systemName: "chevron.right").font(.caption.weight(.bold)).foregroundStyle(.tertiary)
                        }
                        .padding(.vertical, 5).contentShape(.rect)
                    }.buttonStyle(.plain)
                        .accessibilityIdentifier("desktop-page-" + String(page.id))
                }
            } header: {
                Text(verbatim: preview.host.profile.name)
            } footer: {
                Text("Closing this view leaves the original tabs open on your computer.")
            }
        }
        .overlay {
            if preview.rows.isEmpty && !preview.busy {
                ContentUnavailableView(
                    "No desktop tabs", systemImage: "macwindow",
                    description: Text("Open a page in Moonship on your computer, then refresh."))
            }
        }
    }

    private func viewer(_ page: ChromiumPage) -> some View {
        VStack(spacing: 0) {
            if let photo = preview.photo {
                ZoomPicture(image: photo, tapped: { if preview.started == nil { immersive.toggle() } })
                    .accessibilityLabel("Desktop page preview")
                    .accessibilityIdentifier("desktop-picture")
            } else if preview.busy {
                Color.clear.frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                Button("Refresh", systemImage: "arrow.clockwise") { preview.show(page) }
                    .buttonStyle(.bordered)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .accessibilityIdentifier("desktop-retry")
            }
            if !immersive {
                HStack(spacing: 0) {
                    button("Back", "chevron.left") { preview.perform(.back) }
                    button("Forward", "chevron.right") { preview.perform(.forward) }
                    button("Refresh", "arrow.clockwise") { preview.show(page, full: preview.full) }
                    button("Page elements", "list.bullet.rectangle", action: preview.elements)
                    button("Mark up", "pencil.tip.crop.circle") {
                        if let photo = preview.photo { preview.capture = Capture(image: photo) }
                    }
                    if let start = preview.started {
                        Button {
                            preview.finishMovie()
                        } label: {
                            Label {
                                Text(start, style: .timer).monospacedDigit()
                            } icon: {
                                Image(systemName: "stop.circle.fill")
                            }
                            .font(.footnote).foregroundStyle(StatusInk.error.color).fixedSize()
                            .frame(minWidth: 48, minHeight: 48)
                        }.accessibilityLabel("Stop recording")
                    } else {
                        button("Full screen", "arrow.up.left.and.arrow.down.right") { immersive = true }
                            .accessibilityIdentifier("desktop-fullscreen")
                    }
                    Menu {
                        Button("Show on computer", systemImage: "display") { preview.perform(.show) }
                        Button("Reload on computer", systemImage: "arrow.clockwise") { preview.perform(.reload) }
                        Button("Stop loading", systemImage: "xmark") { preview.perform(.stop) }
                        if preview.full {
                            Button("Visible area", systemImage: "rectangle") { preview.show(page) }
                        } else {
                            Button("Full page", systemImage: "arrow.up.and.down") { preview.show(page, full: true) }
                        }
                        Menu("Inspect page", systemImage: "hammer") {
                            ForEach(ChromiumReport.allCases, id: \.self) { report in
                                Button(report.title) { preview.inspect(report) }
                            }
                            Button("Open DevTools on computer") { preview.perform(.devTools) }
                        }
                        Menu("Viewport", systemImage: "rectangle.dashed") {
                            Button("Phone • 390") { preview.perform(.phone) }
                            Button("Tablet • 820") { preview.perform(.tablet) }
                            Button("Use pane size") { preview.perform(.reset) }
                        }
                        Button("Scroll up", systemImage: "arrow.up") { preview.perform(.up) }
                        Button("Scroll down", systemImage: "arrow.down") { preview.perform(.down) }
                        if preview.started == nil && !page.recording {
                            if page.visible {
                                Button("Record page", systemImage: "record.circle") { confirmRecording = true }
                            } else {
                                Label("Show the tab before recording", systemImage: "record.circle")
                            }
                        }
                    } label: {
                        Image(systemName: "ellipsis.circle").frame(maxWidth: .infinity, minHeight: 48)
                    }
                    .accessibilityLabel("Page options").accessibilityIdentifier("desktop-options")
                }
                .disabled(preview.busy || preview.photo == nil)
                .padding(.horizontal, 5).background(.bar)
            }
        }
    }

    private func button(_ title: LocalizedStringKey, _ symbol: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Label(title, systemImage: symbol)
                .frame(maxWidth: .infinity, minHeight: 48).contentShape(.rect)
        }.labelStyle(.iconOnly)
    }
}
