// swift-tools-version: 6.4
import PackageDescription

let package = Package(
    name: "MoonshipHost",
    platforms: [.macOS(.v26)],
    products: [.executable(name: "moonship-direct", targets: ["MoonshipHost"])],
    dependencies: [
        .package(path: "../Bridge"),
        .package(url: "https://github.com/apple/swift-certificates.git", exact: "1.22.0"),
    ],
    targets: [
        .executableTarget(
            name: "MoonshipHost",
            dependencies: [
                .product(name: "MoonshipLink", package: "Bridge"),
                .product(name: "X509", package: "swift-certificates"),
            ]),
        .testTarget(
            name: "HostTests", dependencies: ["MoonshipHost", .product(name: "MoonshipBridge", package: "Bridge")]),
    ]
)
