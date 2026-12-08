// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Osko",
    platforms: [.macOS(.v14)],
    products: [.executable(name: "Osko", targets: ["Osko"])],
    targets: [
        .executableTarget(
            name: "Osko",
            linkerSettings: [
                .linkedFramework("AppKit"),
                .linkedLibrary("sqlite3")
            ]
        ),
        .testTarget(
            name: "OskoTests",
            dependencies: ["Osko"]
        )
    ]
)
