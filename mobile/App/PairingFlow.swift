import AVFoundation
import MoonshipBridge
import MoonshipLink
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

/// The phone's camera, as far as it can be used to scan. Whether there is one
/// is known at once; whether it may be used only once that was asked.
enum PhoneCamera: Equatable {
    /// It is being asked for.
    case loading
    case ready
    /// The person does not allow it.
    case denied
    /// It cannot be used now: another app has it, or it stopped.
    case taken
    /// There is none, or none may be used on this phone.
    case absent

    @MainActor static var now: PhoneCamera {
        #if DEBUG && targetEnvironment(simulator)
            if let sample { return sample }
        #endif
        guard DataScannerViewController.isSupported,
            AVCaptureDevice.authorizationStatus(for: .video) != .restricted
        else { return .absent }
        return .loading
    }

    /// Asks for it where that was never done: called only while the step that
    /// scans is in front.
    @MainActor static func ask() async -> PhoneCamera {
        #if DEBUG && targetEnvironment(simulator)
            if let sample { return sample }
        #endif
        if AVCaptureDevice.authorizationStatus(for: .video) == .notDetermined {
            _ = await AVCaptureDevice.requestAccess(for: .video)
        }
        return switch AVCaptureDevice.authorizationStatus(for: .video) {
        case .authorized: DataScannerViewController.isAvailable ? .ready : .taken
        case .denied: .denied
        case .restricted: .absent
        default: .taken
        }
    }

    #if DEBUG && targetEnvironment(simulator)
        /// `-MoonshipTestCamera ready|denied|taken|loading`: how a camera that
        /// is not there stands, for pictures and tests.
        static let sample: PhoneCamera? = {
            let arguments = ProcessInfo.processInfo.arguments
            guard let at = arguments.firstIndex(of: "-MoonshipTestCamera") else { return nil }
            return switch arguments.dropFirst(at + 1).first {
            case "ready": .ready
            case "denied": .denied
            case "taken": .taken
            case "loading": .loading
            default: .absent
            }
        }()
    #endif
}

/// The camera on the code that the computer shows. It is asked for only here,
/// and is off again as soon as a code was read, the step was left or the app
/// went behind. On a phone without one this is the step of a code's field.
struct ScanStep: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.scenePhase) private var phase
    @Environment(\.openURL) private var openURL
    @State private var camera = PhoneCamera.now
    /// Once more, after a camera that could not be used.
    @State private var turn = 0
    @State private var room = CGSize.zero
    @AccessibilityFocusState private var hearing: Bool

    private var adding: Adding { fleet.adding }
    /// It looks only while this step is in front, and nothing was read yet.
    private var looks: Bool {
        phase == .active && !fleet.locked && adding.path.isEmpty && adding.found == nil && adding.problem == nil
    }
    /// Wide and low, as a phone on its side: the words stand beside it.
    private var beside: Bool { room.width > 550 && room.height < 470 }

    var body: some View {
        if camera == .absent { CodeStep() } else { page }
    }

    private var page: some View {
        ScrollView {
            let layout = beside ? AnyLayout(HStackLayout(spacing: 22)) : AnyLayout(VStackLayout(spacing: 16))
            layout {
                surface.frame(maxWidth: beside ? max(180, min(320, room.height - 32)) : .infinity)
                VStack(spacing: 14) {
                    CodePath().multilineTextAlignment(.center)
                    PasteCode { adding.read($0, from: .text) }
                }
                .frame(maxWidth: .infinity)
            }
            .frame(maxWidth: beside ? 800 : 430).frame(maxWidth: .infinity)
            .padding(.horizontal, Measure.margin).padding(.vertical, 12)
        }
        .scrollBounceBehavior(.basedOnSize)
        .onGeometryChange(for: CGSize.self) { $0.size } action: { room = $0 }
        .pageFoot {
            // What was read is still there after the way back from its review.
            if adding.found != nil {
                MainAction("Review") { adding.review() }.accessibilityIdentifier("pair-review")
            }
        }
        .navigationTitle(AddWay.scan.title).navigationBarTitleDisplayMode(.inline)
        .task(id: looks ? turn : -1) {
            guard looks else { return }
            let now = await PhoneCamera.ask()
            if !Task.isCancelled { camera = now }
        }
        .onChange(of: adding.problem) { _, problem in hearing = problem != nil }
    }

    /// What stands in the camera's place: its picture, or why there is none.
    @ViewBuilder private var surface: some View {
        if let found = adding.found {
            plate {
                Image(systemName: ComputerStand.symbol(found.name)).font(.largeTitle).foregroundStyle(Ink.secondary)
                    .accessibilityHidden(true)
                Text("The code of \(found.name) was read.").font(.headline)
                Button("Scan Again") { adding.anew() }.quietWay().accessibilityIdentifier("pair-retry")
            }
        } else if let problem = adding.problem {
            plate {
                Text(verbatim: problem).accessibilityFocused($hearing).accessibilityIdentifier("pair-error")
                Button("Try Again") { adding.anew() }.quietWay().accessibilityIdentifier("pair-retry")
            }
        } else if camera == .denied {
            plate {
                Text("Allow Moonship the camera in Settings to scan the code, or paste it here.")
                Button("Open Settings") {
                    if let url = URL(string: UIApplication.openSettingsURLString) { openURL(url) }
                }
                .quietWay().accessibilityIdentifier("pair-settings")
            }
        } else if camera == .taken {
            plate {
                Text("The camera cannot be used now. Try again, or paste the code here.")
                Button("Try Again") {
                    camera = .loading
                    turn += 1
                }
                .quietWay().accessibilityIdentifier("pair-retry")
            }
        } else if camera == .ready && looks {
            picture.aspectRatio(1, contentMode: .fit).clipShape(.rect(cornerRadius: 26))
                .overlay {
                    Finder().stroke(.white, style: StrokeStyle(lineWidth: 4, lineCap: .round, lineJoin: .round))
                        .padding(46).allowsHitTesting(false)
                }
                .accessibilityElement().accessibilityLabel("Camera").accessibilityIdentifier("pair-camera")
        } else {
            plate { if camera == .loading { ProgressView() } }
        }
    }

    @ViewBuilder private var picture: some View {
        #if DEBUG && targetEnvironment(simulator)
            Color.black
        #else
            PairingCamera { value in
                guard looks else { return }
                if let value { adding.read(value, from: .camera) } else { camera = .taken }
            }
        #endif
    }

    /// As large as the camera's picture, so that nothing moves as it comes;
    /// larger where the words need more.
    private func plate(@ViewBuilder _ content: () -> some View) -> some View {
        ZStack {
            Color.clear.aspectRatio(1, contentMode: .fit)
            VStack(spacing: 14, content: content).multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true).padding(24)
        }
        .frame(maxWidth: .infinity)
        .background(Color(uiColor: .secondarySystemGroupedBackground), in: .rect(cornerRadius: 26))
    }
}

/// The corners a code is held between.
private struct Finder: Shape {
    func path(in rect: CGRect) -> Path {
        let arm: CGFloat = 26
        var path = Path()
        for (x, y) in [(rect.minX, rect.minY), (rect.maxX, rect.minY), (rect.maxX, rect.maxY), (rect.minX, rect.maxY)] {
            path.move(to: CGPoint(x: x == rect.minX ? x + arm : x - arm, y: y))
            path.addLine(to: CGPoint(x: x, y: y))
            path.addLine(to: CGPoint(x: x, y: y == rect.minY ? y + arm : y - arm))
        }
        return path
    }
}

/// Where a computer shows its code.
private struct CodePath: View {
    var body: some View {
        Text("In Moonship on your computer: Settings › Computers and Phones › Connect a Phone…")
            .font(.footnote).foregroundStyle(Ink.secondary).fixedSize(horizontal: false, vertical: true)
    }
}

/// The system's own button: the clipboard is read as it is pressed and never
/// before, so nothing is asked about it either.
private struct PasteCode: View {
    let take: (String) -> Void

    var body: some View {
        PasteButton(payloadType: String.self) { if let first = $0.first { take(first) } }
            .labelStyle(.titleAndIcon).buttonBorderShape(.capsule).tint(Color(white: 0.22))
            .accessibilityIdentifier("pair-clipboard")
    }
}

/// A code that was copied on the computer: pasted, taken from a file, or
/// written. What is pasted is read at once; what is no code stays in the
/// field, with why under it.
struct CodeStep: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var type
    @State private var importing = false
    @FocusState private var typing: Bool
    @AccessibilityFocusState private var hearing: Bool

    private var adding: Adding { fleet.adding }

    var body: some View {
        // All of the field stays mounted, even where one line of it at the
        // largest text is as tall as a row.
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                field
                if let problem = adding.problem {
                    Text(verbatim: problem).foregroundStyle(Ink.failedText).accessibilityFocused($hearing)
                        .accessibilityIdentifier("pair-error")
                } else if adding.code.isEmpty, let found = adding.found {
                    Text("The code of \(found.name) was read.")
                }
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 10) { ways }
                    VStack(alignment: .leading, spacing: 10) { ways }
                }
                // With the keys up there is room for the field and what is
                // wrong with it, at the largest text for no more.
                if !typing || !type.isAccessibilitySize {
                    VStack(alignment: .leading, spacing: 4) {
                        CodePath()
                        Text("Copy its code there, and paste it here.").font(.footnote).foregroundStyle(Ink.secondary)
                    }
                }
            }
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: 560, alignment: .leading).frame(maxWidth: .infinity)
            .padding(.horizontal, Measure.margin).padding(.vertical, 12)
        }
        .scrollBounceBehavior(.basedOnSize)
        .scrollDismissesKeyboard(.interactively)
        .pageFoot {
            MainAction("Review") {
                typing = false
                if adding.code.isEmpty { adding.review() } else { adding.read(adding.code, from: .text) }
            }
            .disabled(adding.code.isEmpty && adding.found == nil).accessibilityIdentifier("pair-review")
        }
        .navigationTitle(AddWay.code.title).navigationBarTitleDisplayMode(.inline)
        .onChange(of: adding.problem) { _, problem in hearing = problem != nil }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.json]) { adding.read($0) }
    }

    private var field: some View {
        @Bindable var adding = fleet.adding
        return HStack(alignment: .top, spacing: 4) {
            TextField("Code", text: $adding.code, prompt: Text("Code").foregroundStyle(Ink.tertiary), axis: .vertical)
                .font(.body.monospaced()).lineLimit(type.isAccessibilitySize ? 1...2 : 3...6)
                .frame(maxWidth: .infinity, minHeight: 44, alignment: .topLeading).literalInput()
                .focused($typing).accessibilityIdentifier("pair-input")
            if !adding.code.isEmpty {
                Button {
                    adding.code = ""
                    typing = true
                } label: {
                    Image(systemName: "xmark.circle.fill").font(.title3).foregroundStyle(Ink.tertiary)
                        .frame(width: 44, height: 44).contentShape(.rect)
                        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                }
                .buttonStyle(.plain).padding(.top, -10)
                .accessibilityLabel("Clear").accessibilityIdentifier("pair-clear")
                .accessibilityShowsLargeContentViewer { Label("Clear", systemImage: "xmark.circle.fill") }
            }
        }
        .padding(.leading, 14).padding(.trailing, 6).padding(.vertical, 12)
        .background(Color(uiColor: .secondarySystemGroupedBackground), in: .rect(cornerRadius: Measure.corner))
        .overlay {
            if adding.problem != nil {
                RoundedRectangle(cornerRadius: Measure.corner).strokeBorder(Ink.failed).allowsHitTesting(false)
            }
        }
        .contentShape(.rect).onTapGesture { typing = true }
    }

    @ViewBuilder private var ways: some View {
        PasteCode {
            typing = false
            adding.paste($0)
        }
        Button("From a File…", systemImage: "square.and.arrow.down") { importing = true }
            .buttonStyle(.bordered).buttonBorderShape(.capsule)
            // At the largest text it is as wide as the page, not wider.
            .lineLimit(1).minimumScaleFactor(0.6).accessibilityIdentifier("pair-file")
    }
}

// MARK: - What a code says

/// Which computer a code is of, and how it would be connected. Nothing goes
/// out and nothing is kept before the person agrees here.
struct ReviewStep: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var type
    /// What the page says while it goes, once another code is asked for.
    @State private var last: FoundCode?
    /// How it would be connected is in sight, for whoever wants to know.
    @State private var details = false

    private var adding: Adding { fleet.adding }

    var body: some View {
        Group {
            if let code = adding.found ?? last { page(code) } else { Color.clear }
        }
        .navigationTitle("Review Computer").navigationBarTitleDisplayMode(.inline)
        .onChange(of: adding.found, initial: true) { _, found in if let found { last = found } }
        .task(id: adding.found) { await adding.watch() }
    }

    private func match(_ code: FoundCode) -> Fleet.PairingMatch {
        switch code {
        case .card(let card): fleet.pairingMatch(card)
        case .offer(let offer): fleet.invitationMatch(offer)
        }
    }

    private func page(_ code: FoundCode) -> some View {
        let match = match(code)
        let route: Fleet.PairingRoute? = if case .card(let card) = code { fleet.pairingRoute(card) } else { nil }
        return Form {
            Section {
                HStack(spacing: 14) {
                    if !type.isAccessibilitySize {
                        Image(systemName: ComputerStand.symbol(code.name)).font(.title2).foregroundStyle(Ink.secondary)
                            .frame(width: 34).accessibilityHidden(true)
                    }
                    VStack(alignment: .leading, spacing: 3) {
                        Text(verbatim: code.name).font(.headline)
                        Text(verbatim: code.account).font(.subheadline.monospaced())
                            .textSelection(.enabled).tint(Color.primary).accessibilityIdentifier("pair-destination")
                    }
                    .fixedSize(horizontal: false, vertical: true)
                }
                .padding(.vertical, 4)
            } footer: {
                words(code, match)
            }
            Section {
                if let alternate = code.alternate {
                    LabeledContent("Backup Address", value: alternate).accessibilityIdentifier("pair-alternate")
                }
                FoldRow(open: $details) { Text("Details") }.accessibilityIdentifier("pair-details")
                if details { way(code) }
            }
            if let route { second(route) }
            if let problem = adding.problem {
                Section {
                    Text(verbatim: problem).foregroundStyle(Ink.failedText).accessibilityIdentifier("pair-error")
                }
            }
            if adding.sent, asks(match) {
                // Closed, it only waits: this is how it is not asked about again.
                Section {
                    Button("Don’t Add", systemImage: "xmark", action: fleet.refuseDelivered)
                        .foregroundStyle(Color.primary).accessibilityIdentifier("delivered-refuse")
                }
            }
        }
        // It was chosen of what was saved then.
        .onChange(of: route) { adding.alternate = nil }
        .pageFoot(cards: true) { foot(match).accessibilityIdentifier("pair-continue") }
    }

    /// Whether it is new or known, and what comes next.
    @ViewBuilder private func words(_ code: FoundCode, _ match: Fleet.PairingMatch) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            if case .differentIdentity(let host) = match {
                Text(
                    "\(host.profile.name) is saved at this address with another identity. Nothing is changed. If it was set up anew, remove it on its page, then use its code again."
                )
                .foregroundStyle(Ink.failedText).accessibilityIdentifier("pair-other")
            } else if let why = adding.useless {
                Text(verbatim: why).foregroundStyle(Ink.waitingText).accessibilityIdentifier("pair-spent")
            } else {
                if case .saved(let host) = match { Text("Already saved as \(host.profile.name).") }
                if first(match) {
                    if adding.sent {
                        Text("It was sent to this phone. Connect only if it is yours: what you write goes there.")
                    } else {
                        Text("Connect only if this code is from your own computer: what you write goes there.")
                    }
                }
                switch code {
                case .offer: Text("Both then show six digits to compare.")
                case .card: if first(match) { Text("You then sign in with your password there.") }
                }
            }
        }
        .foregroundStyle(Ink.secondary)
    }

    /// One that was sent waits for an answer still: it is not saved with
    /// these keys.
    private func asks(_ match: Fleet.PairingMatch) -> Bool {
        if case .differentIdentity = match { true } else { first(match) }
    }

    /// Its identity is taken from the code: no saved computer has one yet
    /// that it was compared with.
    private func first(_ match: Fleet.PairingMatch) -> Bool {
        switch match {
        case .new: true
        case .saved(let host): host.profile.unmet
        case .differentIdentity: false
        }
    }

    @ViewBuilder private func way(_ code: FoundCode) -> some View {
        LabeledContent("Connection") {
            switch code {
            case .card: Text(verbatim: "SSH")
            case .offer: Text(verbatim: "Moonship Direct")
            }
        }
        .accessibilityIdentifier("pair-way")
        if case .card(let card) = code, card.endpoint.port != 22 {
            LabeledContent("SSH Port", value: String(card.endpoint.port))
        }
        if case .card(let card) = code { HostKeys(keys: card.endpoint.fingerprints) }
    }

    /// A computer that is there can get its other address from its code.
    private func second(_ route: Fleet.PairingRoute) -> some View {
        Section {
            Toggle(
                isOn: Binding(get: { adding.alternate == route }, set: { adding.alternate = $0 ? route : nil })
            ) {
                Text("Add \(route.address) as its backup address").fixedSize(horizontal: false, vertical: true)
            }
            .toggleStyle(GreenSwitch()).accessibilityIdentifier("pair-add-alternate")
        } footer: {
            Text("Moonship tries it where the first one does not answer.").foregroundStyle(Ink.secondary)
        }
    }

    @ViewBuilder private func foot(_ match: Fleet.PairingMatch) -> some View {
        if case .differentIdentity(let host) = match {
            MainAction("Open Computer") { fleet.leaveAdding(for: host) }
        } else if adding.spent {
            MainAction("Use Another Code") { adding.anew() }
        } else {
            MainAction(reached(match) ? "Open Computer" : "Connect") { adding.agree(in: fleet) }
        }
    }

    /// It is connected already: its code has nothing to add but an address.
    private func reached(_ match: Fleet.PairingMatch) -> Bool {
        guard case .saved(let host) = match, case .card = adding.found else { return false }
        return host.state == .online
    }
}

// MARK: - The six digits

extension VerticalAlignment {
    /// A little over the middle, where the eye looks for it.
    fileprivate static let inSight = VerticalAlignment(InSight.self)

    private enum InSight: AlignmentID {
        static func defaultValue(in context: ViewDimensions) -> CGFloat { context.height * 0.36 }
    }
}

/// The digits that both sides show, to be compared on the computer; before
/// them that it is being reached, and in their place why it did not come about.
struct ConfirmStep: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.openURL) private var openURL
    @ScaledMetric(relativeTo: .largeTitle) private var size: CGFloat = 56
    /// From the page's bar to its foot.
    @State private var room: CGFloat = 0
    /// What the page says while it goes.
    @State private var last: Adding.Joining?
    @AccessibilityFocusState private var hearing: Bool

    private var adding: Adding { fleet.adding }
    private var stand: Adding.Joining? { adding.joining ?? last }
    private var name: String { adding.found?.name ?? "" }
    private var asks: Bool { if case .asks = adding.joining { true } else { false } }

    var body: some View {
        ScrollView {
            VStack(spacing: 20) {
                switch stand {
                case .reaching, nil: waiting(Text("Connecting to \(name)"))
                case .asks(let digits):
                    Text(verbatim: "\(digits.prefix(3)) \(digits.suffix(3))")
                        .font(.system(size: size, weight: .semibold, design: .rounded)).monospacedDigit()
                        .lineLimit(1).minimumScaleFactor(0.4)
                        // One by one, as they are compared.
                        .accessibilityLabel(Text(verbatim: digits.map(String.init).joined(separator: " ")))
                        .accessibilityFocused($hearing).accessibilityIdentifier("pair-code")
                    Text("Allow it on the computer only if it shows the same digits.")
                        .foregroundStyle(Ink.secondary)
                    waiting(Text("Waiting for \(name)"))
                case .failed(let why, _, let silent): failed(why, silent: silent)
                }
            }
            .multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: 440).frame(maxWidth: .infinity)
            .padding(.horizontal, Measure.margin).padding(.vertical, 24)
            // Not by the scroll view's anchor: words that are longer than the
            // page, after short ones, would begin above it.
            .frame(minHeight: room, alignment: Alignment(horizontal: .center, vertical: .inSight))
        }
        .onGeometryChange(for: CGFloat.self) {
            $0.size.height
        } action: {
            room = $0
        }
        .scrollBounceBehavior(.basedOnSize)
        .pageFoot {
            if case .failed(_, let again, _) = stand {
                MainAction(again ? "Try Again" : "Use Another Code") {
                    if again { adding.again(in: fleet) } else { adding.anew() }
                }
                .accessibilityIdentifier("pair-again")
            }
        }
        .navigationTitle("Do both show the same digits?").navigationBarTitleDisplayMode(.inline)
        .onChange(of: adding.joining, initial: true) { _, now in
            if let now { last = now }
            hearing = now != nil && now != .reaching
        }
        // Signed in to Tailscale from here, it goes on by itself.
        .onChange(of: PhoneTailnet.shared.stand.state) { _, now in
            if now == .on, case .failed(_, again: true, silent: true) = stand { adding.again(in: fleet) }
        }
        // They are compared on two screens: this one stays lit meanwhile.
        .task(id: asks) {
            guard asks, !UIApplication.shared.isIdleTimerDisabled else { return }
            UIApplication.shared.isIdleTimerDisabled = true
            defer { UIApplication.shared.isIdleTimerDisabled = false }
            try? await Task.sleep(for: .seconds(130))
        }
    }

    private func waiting(_ words: Text) -> some View {
        HStack(spacing: Measure.gap) {
            ProgressView().controlSize(.small)
            words.font(.subheadline).foregroundStyle(Ink.secondary)
        }
        .accessibilityElement(children: .combine).accessibilityIdentifier("pair-waiting")
    }

    @ViewBuilder private func failed(_ why: String, silent: Bool) -> some View {
        Text(verbatim: why).font(.title3.weight(.semibold)).accessibilityFocused($hearing)
            .accessibilityIdentifier("pair-error")
        if silent {
            TailnetOffer(hosts: adding.found?.hosts ?? [])
            Text(
                "The phone and the computer must be on one network, or both on Tailscale, and Moonship must be allowed the local network."
            )
            .foregroundStyle(Ink.secondary)
            Button("Open Settings") {
                if let url = URL(string: UIApplication.openSettingsURLString) { openURL(url) }
            }
            .quietWay().accessibilityIdentifier("pair-settings")
        }
    }
}
