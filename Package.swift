// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "AllClean",
    platforms: [.macOS(.v14)],
    targets: [
        .executableTarget(
            name: "AllClean",
            path: "Sources/AllClean"
        )
    ]
)
