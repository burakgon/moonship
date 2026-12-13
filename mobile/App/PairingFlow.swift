import AVFoundation
import MoonshipBridge
import SwiftUI
import UniformTypeIdentifiers
import VisionKit

/// Start only on a visible camera. Layout, host status changes and
/// keyboard frames must never start a second scan after a successful read.
private struct PairingCamera: UIViewControllerRepresentable {
    let receive: (String?) -> Void

    func makeUIViewController(context: Context) -> Reader {
        let reader = Reader()
        reader.receive = receive
        return reader
    }

    func updateUIViewController(_ reader: Reader, context: Context) {
        if reader.receive != nil { reader.receive = receive }
    }

    static func dismantleUIViewController(_ reader: Reader, coordinator: Void) {
        reader.receive = nil
        reader.scanner.stopScanning()
    }

    final class Reader: UIViewController, DataScannerViewControllerDelegate {
        var receive: ((String?) -> Void)?
        let scanner = DataScannerViewController(
            recognizedDataTypes: [.barcode(symbologies: [.qr])],
            qualityLevel: .balanced, recognizesMultipleItems: false,
            isGuidanceEnabled: false, isHighlightingEnabled: true)

        override func viewDidLoad() {
            super.viewDidLoad()
            addChild(scanner)
            view.addSubview(scanner.view)
            scanner.view.frame = view.bounds
            scanner.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            scanner.didMove(toParent: self)
            scanner.delegate = self
        }

        override func viewDidAppear(_ animated: Bool) {
            super.viewDidAppear(animated)
            guard receive != nil, !scanner.isScanning else { return }
            do { try scanner.startScanning() } catch { finish(nil) }
        }

        override func viewWillDisappear(_ animated: Bool) {
            scanner.stopScanning()
            super.viewWillDisappear(animated)
        }

        private func finish(_ code: String?) {
            let callback = receive
            receive = nil
            scanner.stopScanning()
            callback?(code)
        }

        func dataScanner(
            _ dataScanner: DataScannerViewController,
            becameUnavailableWithError error: DataScannerViewController.ScanningUnavailable
        ) {
            finish(nil)
        }

        func dataScanner(
            _ dataScanner: DataScannerViewController, didAdd items: [RecognizedItem], allItems: [RecognizedItem]
        ) {
            for item in items {
                if case .barcode(let code) = item, let text = code.payloadStringValue {
                    finish(text)
                    return
                }
            }
        }
    }
}

struct PairingFlow: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.dismiss) private var dismiss
    @Environment(\.theme) private var theme
    @Environment(\.scenePhase) private var phase
    @Environment(\.openURL) private var openURL
    @Environment(\.dynamicTypeSize) private var type
    @State private var card: Pairing?
    @State private var camera: Camera = .loading
    @State private var importing = false
    @State private var editing = false
    @State private var text = ""
    @State private var error: String?
    @State private var generation = 0
    @FocusState private var typing: Bool
    @AccessibilityFocusState private var readingError: Bool
    let completion: ((Pairing) -> Void)?

    init(completion: ((Pairing) -> Void)? = nil) { self.completion = completion }

    private enum Camera { case loading, ready, denied, unsupported, unavailable }

    private var mayScan: Bool {
        phase == .active && !importing && !editing && card == nil && error == nil
    }

    private func prepareCamera() async {
        guard mayScan else { return }
        guard DataScannerViewController.isSupported else {
            camera = .unsupported
            return
        }
        if AVCaptureDevice.authorizationStatus(for: .video) == .notDetermined {
            _ = await AVCaptureDevice.requestAccess(for: .video)
        }
        guard mayScan, !Task.isCancelled else { return }
        switch AVCaptureDevice.authorizationStatus(for: .video) {
        case .authorized: camera = DataScannerViewController.isAvailable ? .ready : .unavailable
        case .denied: camera = .denied
        case .restricted: camera = .unsupported
        default: camera = .unavailable
        }
    }

    private func receive(_ string: String) {
        receive(Data(string.utf8.prefix(Pairing.byteLimit)))
    }

    private func receive(_ data: Data) {
        typing = false
        do {
            let parsed = try Pairing.decode(data)
            readingError = false
            card = parsed
            // Keep the disappearing field stable through the keyboard transition.
            // Clearing a wrapping field here starts another layout animation.
            error = nil
            editing = false
        } catch {
            self.error =
                data.count >= Pairing.byteLimit
                ? String(localized: "This code is too long. Copy a new code from Moonship.")
                : String(localized: "Invalid code. Copy a new one from Computers → Connect phone.")
            readingError = true
        }
    }

    private func load(_ result: Result<URL, any Error>) {
        do {
            let url = try result.get()
            let scoped = url.startAccessingSecurityScopedResource()
            defer { if scoped { url.stopAccessingSecurityScopedResource() } }
            let file = try FileHandle(forReadingFrom: url)
            defer { try? file.close() }
            receive(try file.read(upToCount: Pairing.byteLimit) ?? Data())
        } catch {
            guard !((error as? CocoaError)?.code == .userCancelled) else { return }
            self.error = String(localized: "Couldn’t read the connection file. Choose a Moonship JSON file.")
            readingError = true
        }
    }

    private var instructions: some View {
        VStack(spacing: 8) {
            Text("On your computer").font(.title3.weight(.semibold)).accessibilityAddTraits(.isHeader)
            Group {
                if camera == .ready {
                    Text("Open Moonship, choose Computers → Connect phone, then scan the code.")
                } else {
                    Text("Open Moonship and choose Computers → Connect phone → Copy code.")
                }
            }.font(.body).foregroundStyle(theme.muted)
        }
        .multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
        .frame(maxWidth: .infinity)
    }

    @ViewBuilder private var scanSurface: some View {
        if let error {
            VStack(spacing: 10) {
                Image(systemName: "qrcode").font(.largeTitle).foregroundStyle(.secondary).accessibilityHidden(true)
                Text("Invalid Moonship pairing code.").font(.headline)
                Text(verbatim: error).foregroundStyle(theme.muted)
                Button("Try again") {
                    self.error = nil
                    generation += 1
                }
                .buttonStyle(.bordered).accessibilityIdentifier("pair-retry")
            }
            .multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity).padding(16)
            .background(.thinMaterial, in: .rect(cornerRadius: 20))
            .accessibilityElement(children: .contain).accessibilityFocused($readingError)
        } else if camera == .ready && mayScan {
            PairingCamera { value in
                guard mayScan else { return }
                if let value { receive(value) } else { camera = .unavailable }
            }
            .aspectRatio(1, contentMode: .fit).frame(maxWidth: 304)
            .clipShape(.rect(cornerRadius: 24))
            .overlay { RoundedRectangle(cornerRadius: 24).strokeBorder(.primary.opacity(0.14)) }
            .accessibilityLabel("Scan pairing code")
        } else if camera == .loading {
            ProgressView().frame(maxWidth: .infinity, minHeight: 144)
        } else {
            VStack(spacing: 12) {
                Image(systemName: camera == .denied ? "camera.fill" : "laptopcomputer.and.iphone")
                    .font(.system(size: 42)).foregroundStyle(theme.tint).accessibilityHidden(true)
                switch camera {
                case .denied:
                    Text("Allow camera access to scan, or paste the code below.")
                    Button("Open Settings") {
                        if let url = URL(string: UIApplication.openSettingsURLString) { openURL(url) }
                    }.buttonStyle(.bordered)
                case .unavailable:
                    Text("Camera unavailable. Try again or paste the code.")
                    Button("Try again") { generation += 1 }.buttonStyle(.bordered)
                default:
                    Text("Paste the code here to check the computer before you sign in.")
                }
            }
            .multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity).padding(20)
            .background(.thinMaterial, in: .rect(cornerRadius: 20))
        }
    }

    @ViewBuilder private var codeButtons: some View {
        // Use the system paste control. A new connection should never
        // silently read the clipboard or trigger the paste permission alert.
        PasteButton(payloadType: String.self) { values in
            if let first = values.first { receive(first) }
        }.controlSize(.large).buttonBorderShape(.capsule).tint(Color.commandAccent)
            .accessibilityIdentifier("pair-clipboard")
        Button {
            text = ""
            editing = true
            error = nil
        } label: {
            Text("Enter code").fixedSize(horizontal: true, vertical: false)
        }
        .buttonStyle(.bordered).controlSize(.large).accessibilityIdentifier("pair-paste")
    }

    private var alternatives: some View {
        VStack(spacing: 4) {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 12) { codeButtons }
                VStack(spacing: 8) { codeButtons }
            }
            .padding(.bottom, 8)
            Button("Import connection", systemImage: "square.and.arrow.down") { importing = true }
                .frame(minHeight: 44).accessibilityIdentifier("pair-file")
            if completion == nil {
                Button("Enter address manually") { fleet.panel = .computer(nil) }
                    .frame(minHeight: 44).accessibilityIdentifier("pair-manual")
            }
        }
    }

    private var scan: some View {
        GeometryReader { space in
            let columns = space.size.width > 550 && space.size.height < 470 && !type.isAccessibilitySize
            ScrollView {
                let layout = columns ? AnyLayout(HStackLayout(spacing: 22)) : AnyLayout(VStackLayout(spacing: 20))
                layout {
                    if !columns { instructions }
                    scanSurface.frame(maxWidth: columns ? max(180, min(300, space.size.height - 40)) : .infinity)
                    VStack(spacing: 16) {
                        if columns { instructions }
                        alternatives
                    }
                }
                .padding(20)
                .frame(maxWidth: columns ? 800 : 430)
                .frame(maxWidth: .infinity)
            }
            .defaultScrollAnchor(.center, for: .alignment)
            .scrollBounceBehavior(.basedOnSize)
        }
    }

    private var paste: some View {
        Form {
            Section {
                TextField("Pairing code", text: $text, axis: .vertical)
                    .font(.system(.body, design: .monospaced)).lineLimit(2...5).literalInput()
                    .focused($typing).accessibilityIdentifier("pair-input")
                    .onChange(of: text) { previous, value in
                        if value.utf8.count >= Pairing.byteLimit {
                            receive(value)
                            text = ""
                        } else if previous.utf8.count < Pairing.byteLimit {
                            error = nil
                        }
                    }
                HStack {
                    PasteButton(payloadType: String.self) { values in
                        if let first = values.first { receive(first) }
                    }
                    Spacer()
                    if !text.isEmpty {
                        Button("Clear") {
                            text = ""
                            typing = true
                        }.buttonStyle(.borderless).frame(minHeight: 44)
                            .accessibilityIdentifier("pair-clear")
                    }
                }
            } header: {
                Text("Choose Copy code in Computers → Connect phone.").textCase(nil)
            } footer: {
                if let error {
                    Text(verbatim: error).foregroundStyle(StatusInk.error.color).accessibilityFocused($readingError)
                        .accessibilityIdentifier("pair-error")
                }
            }
        }
        .safeAreaInset(edge: .bottom, spacing: 0) {
            Button {
                receive(text)
            } label: {
                Text("Review computer").frame(maxWidth: .infinity, minHeight: 28)
            }
            .prominentAction().controlSize(.large)
            .disabled(text.isEmpty).accessibilityIdentifier("pair-review")
            .padding(.horizontal, 16).padding(.vertical, 8)
            .background(.bar)
        }
        .onAppear { typing = true }
        .scrollDismissesKeyboard(.interactively)
    }

    private func accept(_ value: Pairing) {
        if let completion {
            completion(value)
            dismiss()
        } else {
            do { try fleet.acceptPairing(value) } catch { self.error = error.localizedDescription }
        }
    }

    private func actionTitle(_ match: Fleet.PairingMatch) -> LocalizedStringKey {
        switch match {
        case .saved(let host): host.state == .login ? "Sign in" : "Open computer"
        case .new: completion == nil ? "Sign in" : "Use these details"
        case .differentIdentity: "Manage computers"
        }
    }

    private func review(_ value: Pairing) -> some View {
        let match = fleet.pairingMatch(value)
        return Form {
            Section {
                VStack(alignment: .leading, spacing: 6) {
                    Image(systemName: "laptopcomputer").font(.largeTitle).foregroundStyle(theme.tint)
                        .accessibilityHidden(true)
                    Text(verbatim: value.name).font(.title2.weight(.semibold))
                    Text(verbatim: value.endpoint.user + "@" + value.endpoint.host)
                        .font(.system(.body, design: .monospaced)).textSelection(.enabled)
                        .foregroundStyle(theme.muted).accessibilityIdentifier("pair-destination")
                }.fixedSize(horizontal: false, vertical: true).padding(.vertical, 4)
                if value.endpoint.port != 22 {
                    LabeledContent("SSH port", value: String(value.endpoint.port))
                }
                if let alternate = value.alternate, !alternate.isEmpty {
                    LabeledContent("Alternate address", value: alternate)
                }
            } footer: {
                switch match {
                case .new:
                    Text("Only continue if the code came from this computer. You’ll sign in on this device.")
                case .saved(let host):
                    Text("Already saved as \(host.profile.name). Your settings will stay the same.")
                case .differentIdentity:
                    Text("This computer has a different saved identity.").foregroundStyle(StatusInk.error.color)
                }
            }
            if case .differentIdentity = match {
                Section {
                    Text("Check the host key on the computer before making changes.")
                    Button("Manage computers") { fleet.panel = .connections }
                }
            } else {
                Section {
                    Button {
                        if case .saved = match {
                            do { try fleet.acceptPairing(value) } catch { self.error = error.localizedDescription }
                        } else {
                            accept(value)
                        }
                    } label: {
                        Text(actionTitle(match)).frame(maxWidth: .infinity)
                    }.prominentAction().controlSize(.large).accessibilityIdentifier("pair-continue")
                        .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
                    if let error { Text(verbatim: error).foregroundStyle(StatusInk.error.color) }
                }
            }
            Section {
                DisclosureGroup("SSH fingerprints") {
                    ForEach(value.endpoint.fingerprints, id: \.self) { key in
                        Text(verbatim: key).font(.system(.footnote, design: .monospaced)).textSelection(.enabled)
                    }
                }.accessibilityIdentifier("pair-fingerprints")
            }
        }
    }

    var body: some View {
        Group {
            if let card { review(card) } else if editing { paste } else { scan }
        }
        .navigationTitle(
            card != nil
                ? Text("Review computer")
                : editing ? Text("Enter code") : camera == .ready ? Text("Scan pairing code") : Text("Connect computer")
        )
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) {
                if editing || card != nil {
                    Button("Back", systemImage: "chevron.backward") {
                        typing = false
                        if !editing { text = "" }
                        editing = false
                        card = nil
                        error = nil
                    }.accessibilityIdentifier("pair-back")
                } else {
                    Button("Close", systemImage: "xmark") { dismiss() }
                        .keyboardShortcut(.cancelAction).accessibilityIdentifier("pair-close")
                }
            }
        }
        .task(id: mayScan ? generation : -1) { await prepareCamera() }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.json], onCompletion: load)
    }
}
