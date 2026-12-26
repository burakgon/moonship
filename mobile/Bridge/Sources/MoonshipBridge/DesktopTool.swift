import MoonshipLink

#if DEBUG && targetEnvironment(simulator)
    import Foundation
#endif

/// The same executable as "bridge serve". Only fixed command names and
/// enumerated switches cross the shell boundary, and of what a computer told
/// the name of another one, and of what a page asks for a host, whose letters
/// mean nothing to any shell. No path
/// from status or the change preview is passed back to the command.
enum DesktopTool {
    case bridge
    /// Takes a question about this phone on its standard input.
    case network
    /// The way to another computer, for the phone with this id: signing in
    /// tells nobody which phone it is.
    case through(ThroughRequest, phone: String)

    var arguments: String {
        switch self {
        case .bridge: return "bridge serve"
        case .network: return "network phone"
        case .through(let request, let phone):
            var words = ["bridge through", request.computer]
            switch request.purpose {
            case .terminal: break
            case .files, .servers: words.append(request.what)
            case .web(let port): words += [request.what, String(port)]
            case .reach(let place): words += [request.what, place.host, String(place.port)]
            }
            return (words + ["--phone", phone]).joined(separator: " ")
        }
    }

    var command: String {
        #if DEBUG && targetEnvironment(simulator)
            // simulator.sh uses a disposable home. Exercise the corresponding
            // source build even when the previous release is installed.
            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestHost") {
                return
                    #"test "$MOONSHIP_RUNTIME_DIR" = "$HOME/run" && exec "$HOME/.local/bin/moonship" "# + arguments
            }
        #endif
        return
            #"exec /bin/sh -c 'for p in /Applications/Moonship.app/Contents/MacOS/moonship "$HOME/.local/bin/moonship" /usr/local/bin/moonship /usr/bin/moonship; do if test -x "$p"; then exec "$p" "$@"; fi; done; exec moonship "$@"' moonship "#
            + arguments
    }
}
