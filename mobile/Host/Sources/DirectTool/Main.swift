import MoonshipHost

@main
enum DirectTool {
    static func main() async {
        await HostCommand.main()
    }
}
