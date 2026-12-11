// swift-tools-version:5.9
import Foundation
import PackageDescription

// The engine (scan, rules, Trash) is a Rust library. scripts/build-app.sh builds it
// for both Mac chips and puts the universal library here before Swift builds the app.
let packageRoot = URL(fileURLWithPath: #filePath).deletingLastPathComponent().path
let engineLibrary = packageRoot + "/engine/target/universal"

let package = Package(
    name: "AllClean",
    platforms: [.macOS(.v14)],
    targets: [
        .target(
            name: "CAllCleanEngine",
            path: "Sources/CAllCleanEngine",
            linkerSettings: [
                .unsafeFlags(["-L", engineLibrary]),
                .linkedLibrary("allclean_engine"),
                .linkedLibrary("iconv"),
                .linkedFramework("Foundation"),
            ]
        ),
        .executableTarget(
            name: "AllClean",
            dependencies: ["CAllCleanEngine"],
            path: "Sources/AllClean"
        ),
    ]
)
