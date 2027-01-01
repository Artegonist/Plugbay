// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "PlugbayMac",
    platforms: [.macOS("14.2")],
    products: [.executable(name: "PlugbayMenuBar", targets: ["PlugbayMenuBar"])],
    targets: [
        .target(name: "LDAC", path: "Vendor/BlueBloom/libldac",
                sources: ["src/ldacBT.c", "src/ldaclib.c", "abr/src/ldacBT_abr.c", "ldac_a2dp.c"],
                publicHeadersPath: "public",
                cSettings: [.headerSearchPath("."), .headerSearchPath("inc"), .headerSearchPath("abr/inc")]),
        .target(name: "LHDCV5", path: "Vendor/LHDCV5", sources: ["src", "lhdcv5_a2dp.c"],
                publicHeadersPath: "public",
                cSettings: [.headerSearchPath("."), .headerSearchPath("include"),
                            .unsafeFlags(["-std=c99", "-ffp-contract=off"])]),
        .target(name: "FreeAptX", path: "Vendor/BlueBloom/libfreeaptx", sources: ["freeaptx.c"],
                publicHeadersPath: "public", cSettings: [.headerSearchPath(".")]),
        .target(name: "SBC", path: "Vendor/BlueBloom/sbc", sources: ["encoder/srce", "sbc_a2dp.c"],
                publicHeadersPath: "public",
                cSettings: [.headerSearchPath("."), .headerSearchPath("encoder/include")]),
        .target(name: "BlueBloom", dependencies: ["LDAC", "LHDCV5", "FreeAptX", "SBC"],
                path: "Vendor/BlueBloom/Engine", publicHeadersPath: "include",
                cSettings: [.unsafeFlags(["-fobjc-arc"])],
                linkerSettings: [.linkedFramework("Foundation"), .linkedFramework("IOBluetooth"),
                    .linkedFramework("AVFoundation"), .linkedFramework("CoreAudio"),
                    .linkedFramework("AudioToolbox"), .linkedFramework("CoreWLAN"), .linkedFramework("IOKit")]),
        .target(name: "PlugbayMenuCore", dependencies: ["BlueBloom", "LHDCV5"]),
        .executableTarget(name: "PlugbayMenuBar", dependencies: ["PlugbayMenuCore", "BlueBloom"],
                          linkerSettings: [.unsafeFlags(["-Xlinker", "-ObjC"])]),
        .testTarget(name: "PlugbayMacTests", dependencies: ["PlugbayMenuCore", "BlueBloom", "LHDCV5", "LDAC"],
                    linkerSettings: [.unsafeFlags(["-Xlinker", "-ObjC"])]),
    ]
)
