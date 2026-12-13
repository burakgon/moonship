// swift-tools-version: 6.4
import PackageDescription

// This manifest is copied next to the selected OpenScreens sources in
// target/OpenScreensKit. The application links only Core and UI.
let code = "Packages/OpenScreensKit/Sources/"
let package = Package(
    name: "OpenScreensKit",
    defaultLocalization: "en",
    platforms: [.iOS("27.1"), .macOS(.v26)],
    products: [
        .library(name: "OpenScreensCore", targets: ["OpenScreensCore"]),
        .library(name: "OpenScreensUI", targets: ["OpenScreensUI"]),
        .library(name: "RFBTestServer", targets: ["RFBTestServer"]),
        .executable(name: "openscreens-demo-server", targets: ["openscreens-demo-server"]),
    ],
    dependencies: [
        .package(path: "Vendor/rootshell-vnc"),
        .package(path: "Packages/RDP"),
        .package(url: "https://github.com/apple/swift-nio-ssh.git", from: "0.15.4"),
        .package(url: "https://github.com/apple/swift-nio.git", from: "2.106.0"),
        .package(url: "https://github.com/apple/swift-nio-transport-services.git", from: "1.28.0"),
    ],
    targets: [
        .target(
            name: "OpenScreensCore",
            dependencies: [
                .product(name: "RFBProtocol", package: "rootshell-vnc"),
                .product(name: "RFBTransport", package: "rootshell-vnc"),
                .product(name: "RDP", package: "RDP"),
                .product(name: "NIOSSH", package: "swift-nio-ssh"),
                .product(name: "NIOCore", package: "swift-nio"),
                .product(name: "NIOPosix", package: "swift-nio"),
                .product(name: "NIOTransportServices", package: "swift-nio-transport-services"),
            ], path: code + "OpenScreensCore"),
        .target(
            name: "OpenScreensUI",
            dependencies: [
                "OpenScreensCore",
                .product(name: "rootshellVNC", package: "rootshell-vnc"),
                .product(name: "RFBProtocol", package: "rootshell-vnc"),
                .product(name: "RFBTransport", package: "rootshell-vnc"),
            ], path: code + "OpenScreensUI", resources: [.process("Resources")],
            swiftSettings: [.defaultIsolation(MainActor.self)]),
        .target(name: "RFBTestServer", path: code + "RFBTestServer"),
        .executableTarget(name: "openscreens-demo-server", dependencies: ["RFBTestServer"], path: code + "DemoServer"),
    ])
