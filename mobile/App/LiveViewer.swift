import MoonshipLink
import SwiftUI

/// Observe frequent render and input measurements here so an open
/// options menu is never replaced because the frame rate changed.
private struct LiveStatistics: View {
    let playback: LivePlayback
    private var stats: String {
        var parts = [String]()
        if let header = playback.header { parts.append("\(header.width) × \(header.height)") }
        if let rate = playback.framesPerSecond { parts.append("\(rate) fps") }
        if let time = playback.controlMs { parts.append(TimingSamples.time(time)) }
        return parts.joined(separator: "  ·  ")
    }

    var body: some View {
        if !stats.isEmpty {
            Text(verbatim: stats).font(.system(.caption, design: .monospaced))
                .foregroundStyle(Color(white: 0.79)).lineLimit(2).accessibilityIdentifier("live-stats")
        }
    }
}

private struct LiveOptions: View {
    let playback: LivePlayback
    @Binding var quality: LiveQuality
    @Binding var fit: LiveFraming
    let hideControls: () -> Void

    var body: some View {
        Menu {
            Picker("Video quality", selection: $quality) {
                Text("Adaptive").tag(LiveQuality.adaptive)
                Text("High detail").tag(LiveQuality.sharp)
                Text("Low data").tag(LiveQuality.lowData)
            }
            if let time = playback.firstPicture {
                Text("First frame · \(time) ms")
            }
            #if DEBUG && targetEnvironment(simulator)
                if ProcessInfo.processInfo.arguments.contains("-MoonshipTestHost") {
                    Button("Interrupt test video") { playback.interruptFixture() }.accessibilityIdentifier(
                        "cut-fixture-video")
                }
            #endif
            Button("Fit screen", systemImage: "arrow.down.right.and.arrow.up.left") { fit = LiveFraming() }
            Button("Fill screen", systemImage: "arrow.up.left.and.arrow.down.right") {
                fit = LiveFraming(fill: true)
            }.accessibilityIdentifier("live-fill")
            Button("Hide controls", systemImage: "rectangle") {
                hideControls()
            }
        } label: {
            Image(systemName: "ellipsis").frame(width: 44, height: 44).contentShape(.rect).glassEffect()
        }.accessibilityLabel("Live view options").accessibilityIdentifier("live-options")
    }
}

struct LiveViewer: View {
    let dismiss: () -> Void
    @Environment(\.scenePhase) private var phase
    @Environment(\.dynamicTypeSize) private var type
    let host: Computer
    let source: SharedSurface
    let origin: UUID
    let initial: DirectDestination
    @State private var playback = LivePlayback()
    @State private var quality: LiveQuality = .adaptive
    @State private var viewer = UUID()
    @State private var fit = LiveFraming()
    @State private var revision = UUID()
    @State private var drag = false
    @State private var pointer = LivePointer()
    @State private var usePad: Bool?
    @State private var minimal = false
    @State private var typing = false
    @State private var draft = ""
    @FocusState private var focus: Bool
    private struct Run: Equatable {
        let revision: UUID
        let quality: LiveQuality
        let active: Bool
        let alternate: String?
    }
    private var routes: VideoRoutes? { VideoRoutes(host: host, selection: initial, origin: origin) }
    private var active: Bool { phase == .active && routes != nil }
    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            GeometryReader { proxy in
                let division = DisplayDivision.active(in: proxy, minimum: CGSize(width: 228, height: 170))
                let layout = LiveDeckLayout(
                    size: proxy.size, division: minimal || playback.header == nil || !playback.live ? nil : division,
                    enabled: !minimal && playback.controlling && playback.live && playback.header != nil
                        && active,
                    preference: usePad, typing: typing)
                VStack(spacing: 0) {
                    if !minimal || !playback.live { top.dynamicTypeSize(...DynamicTypeSize.xxLarge) }
                    Group {
                        if phase != .active {
                            Color.black
                        } else if routes == nil || playback.ended {
                            ContentUnavailableView {
                                Label("Live view paused", systemImage: "pause.circle")
                            } description: {
                                Text("Check the Mac or choose an open window again. Control is off.")
                            } actions: {
                                if routes != nil {
                                    Button("Resume live view") { revision = UUID() }.buttonStyle(.bordered)
                                }
                                Button("Choose another window") { dismiss() }
                            }
                        } else if let renderer = playback.renderer, let header = playback.header {
                            LiveCanvas(
                                renderer: renderer, header: header, controlling: playback.controlling, drag: drag,
                                fit: fit, pointer: layout.pad == nil ? nil : pointer, send: playback.send,
                                tapped: { minimal.toggle() }
                            )
                            .overlay(alignment: .bottom) {
                                if !playback.live {
                                    Label("Screen paused", systemImage: "pause.circle.fill").font(
                                        .caption.weight(.medium)
                                    )
                                    .padding(10).background(.regularMaterial, in: .capsule).padding()
                                }
                            }
                        } else {
                            ProgressView()
                        }
                    }.frame(maxWidth: .infinity, maxHeight: .infinity)
                    if !minimal && playback.header != nil && layout.pad == nil && layout.input == nil
                        && layout.inspector == nil
                    {
                        if typing && playback.controlling { keyboard }
                        tools(pad: false)
                    }
                }
                .frame(width: layout.picture.width, height: layout.picture.height)
                .position(x: layout.picture.midX, y: layout.picture.midY)
                if let pane = layout.inspector {
                    inspector(pane.size)
                        .frame(width: pane.width, height: pane.height)
                        .position(x: pane.midX, y: pane.midY)
                }
                if let input = layout.input {
                    VStack(spacing: 0) {
                        if input.height >= 250 && !type.isAccessibilitySize {
                            Label("Type on Mac", systemImage: "keyboard").font(.headline)
                                .foregroundStyle(.secondary).padding(.bottom, 10)
                        }
                        keyboard
                        tools(pad: false)
                    }
                    .frame(width: input.width, height: input.height)
                    .position(x: input.midX, y: input.midY)
                }
                if let pane = layout.pad, let header = playback.header {
                    VStack(spacing: 0) {
                        LiveDeck(pointer: pointer, header: header, send: playback.send)
                        tools(pad: true)
                    }
                    .frame(width: pane.width, height: pane.height)
                    .position(x: pane.midX, y: pane.midY)
                }
            }
            .fullScreenSurface(
                minimal && playback.live,
                source: playback.header.map {
                    CGSize(width: CGFloat($0.width), height: CGFloat($0.height))
                })
            if minimal && playback.live {
                FloatingControls {
                    HStack(spacing: 6) {
                        if playback.controlling {
                            Button("Stop control", systemImage: "stop.circle.fill", action: playback.turnOffInput)
                                .buttonStyle(IconAction()).foregroundStyle(.white)
                                .background(.black.opacity(0.72), in: .circle)
                        }
                        RestoreControls { minimal = false }
                    }.labelStyle(.iconOnly)
                }
            }
        }
        .preferredColorScheme(.dark).tint(Theme.dark.interfaceTint)
        .persistentSystemOverlays(minimal ? .hidden : .automatic)
        .statusBarHidden(minimal)
        .task(id: Run(revision: revision, quality: quality, active: active, alternate: routes?.other?.host)) {
            guard active, let routes else {
                playback.stop()
                return
            }
            await playback.run(
                .init(source: source.id, quality: quality, idleSignals: true, viewer: viewer), on: routes,
                constrained: host.constrainedPath)
        }
        .onDisappear {
            playback.stop()
            draft = ""
        }
        .onChange(of: playback.controlling) {
            if !playback.controlling {
                typing = false
                draft = ""
                drag = false
                pointer.cancel()
            }
        }
        .onChange(of: phase) {
            guard phase != .active else { return }
            playback.stop()
            typing = false
            draft = ""
            minimal = false
        }
        .onChange(of: playback.controlNotice) {
            if playback.controlNotice != nil { minimal = false }
        }
    }

    /// In book and tabletop postures the other surface remains usable
    /// even before the viewer opts into remote input.
    private func inspector(_ size: CGSize) -> some View {
        VStack(spacing: 4) {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    if size.height > 320 {
                        Label {
                            Text(verbatim: source.title.isEmpty ? source.name : source.title)
                                .font(.headline).lineLimit(3)
                        } icon: {
                            Image(systemName: source.kind.icon).font(.title2).foregroundStyle(.tint)
                        }
                    }
                    if size.height > 245 {
                        HStack {
                            Text("Video quality").font(.subheadline)
                            Spacer()
                            Picker("Video quality", selection: $quality) {
                                Text("Adaptive").tag(LiveQuality.adaptive)
                                Text("High detail").tag(LiveQuality.sharp)
                                Text("Low data").tag(LiveQuality.lowData)
                            }.labelsHidden().pickerStyle(.menu).accessibilityIdentifier("live-quality")
                        }.frame(minHeight: 44)
                    }
                    let row = size.width > 350 && !type.isAccessibilitySize
                    let axis = row ? AnyLayout(HStackLayout(spacing: 10)) : AnyLayout(VStackLayout(spacing: 10))
                    axis {
                        Button {
                            fit = LiveFraming()
                        } label: {
                            Label("Fit screen", systemImage: "arrow.down.right.and.arrow.up.left")
                                .frame(maxWidth: .infinity, minHeight: 44)
                        }.accessibilityIdentifier("live-fit")
                        Button {
                            hideControls()
                        } label: {
                            Label("Hide controls", systemImage: "arrow.up.left.and.arrow.down.right")
                                .frame(maxWidth: .infinity, minHeight: 44)
                        }.accessibilityIdentifier("live-immersive")
                    }.font(.subheadline.weight(.medium)).buttonStyle(.bordered)
                }
                .padding(15)
                .background(.white.opacity(0.085), in: .rect(cornerRadius: 22))
                .padding(.horizontal, 10)
            }
            .scrollBounceBehavior(.basedOnSize).defaultScrollAnchor(.center, for: .alignment)
            tools(pad: false)
        }.frame(maxWidth: 500).dynamicTypeSize(...DynamicTypeSize.xxxLarge)
    }

    private func hideControls() {
        typing = false
        focus = false
        minimal = true
    }

    private var top: some View {
        HStack(spacing: 8) {
            Button("Close", systemImage: "xmark") { dismiss() }
                .labelStyle(.iconOnly).buttonStyle(IconAction()).glassEffect().accessibilityIdentifier("live-close")
            VStack(spacing: 3) {
                Text(verbatim: source.name).font(.headline).lineLimit(1)
                LiveStatistics(playback: playback)
            }.frame(maxWidth: .infinity)
            LiveOptions(playback: playback, quality: $quality, fit: $fit, hideControls: hideControls)
        }.padding(.horizontal, 12).padding(.vertical, 6)
    }

    @ViewBuilder private func controlStatus(_ notice: LivePlayback.ControlNotice) -> some View {
        HStack(spacing: 8) {
            Image(systemName: notice == .stopped ? "eye" : "exclamationmark.triangle")
                .foregroundStyle(notice == .stopped ? Theme.dark.interfaceTint : StatusInk.waiting.color)
                .accessibilityHidden(true)
            Group {
                switch notice {
                case .stopped: Text("Control stopped. View only.")
                case .window: Text("Control stopped. Make sure the shared window is visible and in front on the Mac.")
                case .unconfirmed: Text("Input wasn’t confirmed. Check the shared window before repeating it.")
                }
            }.font(.footnote.weight(.medium)).multilineTextAlignment(.leading)
                .accessibilityIdentifier("live-notice")
            Button("Dismiss", systemImage: "xmark") { playback.controlNotice = nil }
                .labelStyle(.iconOnly).buttonStyle(IconAction()).accessibilityIdentifier("live-notice-dismiss")
        }
        .padding(.leading, 12).padding(.trailing, 3)
        .background(Color.white.opacity(0.11), in: .rect(cornerRadius: 16))
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge).padding(.horizontal, 10)
    }

    @ViewBuilder private func tools(pad: Bool) -> some View {
        if let notice = playback.controlNotice, !playback.controlling && playback.live {
            controlStatus(notice)
        }
        if playback.header?.allowsInput != true {
            Label("View only", systemImage: "eye").font(.subheadline).foregroundStyle(.secondary).padding(12)
        } else if !playback.controlling {
            Button("Take control", systemImage: "cursorarrow.click") {
                playback.turnOnInput()
            }.prominentAction().controlSize(.large).disabled(playback.requesting || !playback.live)
                .accessibilityIdentifier("live-control").padding(.vertical, 8)
        } else {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 5) {
                    Label("Control on", systemImage: "cursorarrow.click").labelStyle(.titleAndIcon).font(
                        .subheadline.weight(.medium)
                    )
                    .foregroundStyle(StatusInk.finished.color).fixedSize()
                    Spacer(minLength: 6)
                    toolbar(pad: pad)
                }
                HStack(spacing: 3) { toolbar(pad: pad) }.fixedSize(horizontal: true, vertical: false)
                ScrollView(.horizontal) { HStack(spacing: 4) { toolbar(pad: pad) } }
            }.labelStyle(.iconOnly).font(.body.weight(.medium)).dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                .padding(.horizontal, 9).padding(.vertical, 4).background(
                    Color.white.opacity(0.09), in: .rect(cornerRadius: 20)
                )
                .padding(.horizontal, 7).padding(.vertical, 4)
        }
    }

    @ViewBuilder private func toolbar(pad: Bool) -> some View {
        Button {
            typing = false
            focus = false
            drag = false
            pointer.cancel()
            usePad = !pad
        } label: {
            Image(systemName: pad ? "hand.tap" : "rectangle.and.hand.point.up.left")
                .frame(width: 44, height: 44).contentShape(.rect)
        }
        .accessibilityLabel(pad ? "Use direct touch" : "Show trackpad")
        .accessibilityIdentifier("live-toggle-pad")
        Button {
            drag.toggle()
            if drag && pad { usePad = false }
        } label: {
            Image(systemName: drag ? "hand.draw.fill" : "arrow.up.and.down").frame(width: 44, height: 44)
                .background(.tint.opacity(drag ? 0.18 : 0), in: .circle).contentShape(.rect)
        }.accessibilityLabel(drag ? "Switch to scrolling" : "Switch to dragging")
        Button {
            typing.toggle()
            focus = typing
        } label: {
            Image(systemName: typing ? "keyboard.chevron.compact.down" : "keyboard").frame(width: 44, height: 44)
                .contentShape(.rect)
        }.accessibilityLabel(typing ? "Hide keyboard" : "Type on Mac").accessibilityIdentifier("live-keyboard")
        Menu {
            Button("Return") { playback.send(.init(.key, key: .enter)) }
            Button("Escape") { playback.send(.init(.key, key: .escape)) }
            Button("Tab") { playback.send(.init(.key, key: .tab)) }
            Button("Delete") { playback.send(.init(.key, key: .delete)) }
            Divider()
            Button("Select all") { playback.send(.init(.key, key: .selectAll)) }
            Button("Copy") { playback.send(.init(.key, key: .copy)) }
            Button("Paste on Mac") { playback.send(.init(.key, key: .paste)) }
            Button("Undo") { playback.send(.init(.key, key: .undo)) }
            Divider()
            Button("Left", systemImage: "arrow.left") { playback.send(.init(.key, key: .left)) }
            Button("Right", systemImage: "arrow.right") { playback.send(.init(.key, key: .right)) }
            Button("Up", systemImage: "arrow.up") { playback.send(.init(.key, key: .up)) }
            Button("Down", systemImage: "arrow.down") { playback.send(.init(.key, key: .down)) }
        } label: {
            Image(systemName: "command").frame(width: 44, height: 44).contentShape(.rect)
        }.accessibilityLabel("Mac keys")
        Button("Stop control", systemImage: "stop.circle.fill", action: playback.turnOffInput)
            .foregroundStyle(StatusInk.error.color).buttonStyle(IconAction()).accessibilityIdentifier("live-release")
    }

    private var keyboard: some View {
        HStack {
            TextField(
                "Text for the Mac", text: $draft, prompt: Text("Text for the Mac").foregroundStyle(Color(white: 0.7))
            )
            .literalInput().textFieldStyle(.plain).padding(.horizontal, 14).padding(.vertical, 10)
            .background(Color.white.opacity(0.12), in: .rect(cornerRadius: 15)).focused($focus)
            .onSubmit { submit() }.submitLabel(.send)
            .accessibilityIdentifier("live-input")
            .dynamicTypeSize(...DynamicTypeSize.accessibility2)
            Button("Send", systemImage: "arrow.up.circle.fill", action: submit)
                .labelStyle(.iconOnly).font(.title).buttonStyle(IconAction())
                .disabled(!ControlPacket(.type, text: draft).valid)
                .accessibilityIdentifier("live-send")
        }.padding(.horizontal, 10).padding(.top, 5).onAppear { focus = true }
    }

    private func submit() {
        let packet = ControlPacket(.type, text: draft)
        guard packet.valid, playback.controlling else { return }
        playback.send(packet)
        draft = ""
        focus = true
    }
}
