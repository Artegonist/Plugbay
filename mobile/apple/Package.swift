// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "PlugbayBridge",
    platforms: [.iOS(.v17), .macOS(.v14)],
    products: [.library(name: "PlugbayBridgeKit", targets: ["PlugbayBridgeKit"])],
    targets: [
        .target(name: "PlugbayBridgeCore"),
        .target(name: "PlugbayBridgeKit", dependencies: ["PlugbayBridgeCore"]),
        .testTarget(name: "PlugbayBridgeCoreTests", dependencies: ["PlugbayBridgeCore"], resources: [.copy("Fixtures")]),
    ]
)
