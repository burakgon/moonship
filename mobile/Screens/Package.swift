// swift-tools-version: 6.4
import PackageDescription

// Only pointer and trackpad input for Moonship Direct.
let package = Package(
    name: "OpenScreensKit", platforms: [.iOS("27.1"), .macOS(.v26)],
    products: [.library(name: "OpenScreensCore", targets: ["OpenScreensCore"])],
    targets: [.target(name: "OpenScreensCore", path: "Input")])
