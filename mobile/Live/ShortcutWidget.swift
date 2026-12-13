import AppIntents
import SwiftUI
import WidgetKit

private struct StaticEntry: TimelineEntry {
    let date = Date()
}

private struct LauncherProvider: TimelineProvider {
    func placeholder(in context: Context) -> StaticEntry { StaticEntry() }
    func getSnapshot(in context: Context, completion: @escaping (StaticEntry) -> Void) { completion(StaticEntry()) }
    func getTimeline(in context: Context, completion: @escaping (Timeline<StaticEntry>) -> Void) {
        completion(Timeline(entries: [StaticEntry()], policy: .never))
    }
}

struct ShortcutWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "MoonshipLauncher", provider: LauncherProvider()) { _ in
            LauncherView().containerBackground(for: .widget) { ShortcutPanel.backdrop }
        }
        .configurationDisplayName("Moonship shortcuts")
        .description("Open terminals, activity or command search.")
        .supportedFamilies([.systemSmall, .systemMedium, .accessoryRectangular, .accessoryCircular, .accessoryInline])
    }
}

private struct LauncherView: View {
    @Environment(\.widgetFamily) private var family
    @Environment(\.widgetRenderingMode) private var mode
    @Environment(\.showsWidgetContainerBackground) private var showsBackground
    var body: some View {
        switch family {
        case .accessoryCircular:
            Image(systemName: "terminal").font(.title3.bold())
                .accessibilityLabel("Terminals")
                .widgetURL(LaunchScreen.terminals.link)
        case .accessoryInline:
            Label("Moonship", systemImage: "terminal").widgetURL(LaunchScreen.terminals.link)
        case .accessoryRectangular:
            HStack(spacing: 5) {
                ForEach(LaunchScreen.allCases, id: \.rawValue) { item in
                    if let url = item.link {
                        Link(destination: url) {
                            Image(systemName: item.symbol).font(.title3.weight(.medium))
                                .frame(maxWidth: .infinity, minHeight: 36)
                                .background(.quaternary, in: .circle)
                        }.accessibilityLabel(item.label)
                    }
                }
            }
        default:
            ShortcutPanel(wide: family == .systemMedium, fullColor: mode == .fullColor && showsBackground)
        }
    }
}

struct ControlDestination: ControlConfigurationIntent {
    static let title: LocalizedStringResource = "Open Moonship"
    @Parameter(title: "Screen", default: .terminals) var screen: LaunchScreen
}

struct OpenControl: ControlWidget {
    var body: some ControlWidgetConfiguration {
        AppIntentControlConfiguration(kind: "MoonshipOpen", intent: ControlDestination.self) { configuration in
            ControlWidgetButton(action: OpenScreen(configuration.screen)) {
                Label(configuration.screen.label, systemImage: configuration.screen.symbol)
            }
        }
        .displayName("Open Moonship")
        .description("Open terminals, activity or command search.")
    }
}
