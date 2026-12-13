// swift-tools-version: 6.4
import PackageDescription

let package = Package(
    name: "MoonshipBridge",
    platforms: [.iOS("27.1"), .macOS(.v26)],
    products: [
        .library(name: "MoonshipBridge", targets: ["MoonshipBridge"]),
        .library(name: "MoonshipLink", targets: ["MoonshipLink"]),
    ],
    dependencies: [
        // Includes the peer shutdown fix after 0.1.8.
        .package(
            url: "https://github.com/wiedymi/swift-mosh.git", revision: "966bd6fc9c7e4a7cf0ff514e313ca1e456e45494"),
        .package(url: "https://github.com/apple/swift-nio.git", from: "2.106.0"),
        .package(url: "https://github.com/apple/swift-nio-ssh.git", from: "0.15.4"),
        .package(url: "https://github.com/apple/swift-nio-transport-services.git", from: "1.28.0"),
    ],
    targets: [
        .target(name: "MoonshipLink"),
        .target(
            name: "MoonshipBridge",
            dependencies: [
                "MoonshipLink",
                .product(name: "MoshCore", package: "swift-mosh"),
                .product(name: "MoshBootstrap", package: "swift-mosh"),
                .product(name: "NIOCore", package: "swift-nio"),
                .product(name: "NIOSSH", package: "swift-nio-ssh"),
                .product(name: "NIOTransportServices", package: "swift-nio-transport-services"),
            ]),
        .testTarget(name: "BridgeTests", dependencies: ["MoonshipBridge", "MoonshipLink"]),
    ]
)
