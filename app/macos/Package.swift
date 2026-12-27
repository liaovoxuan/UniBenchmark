// swift-tools-version:5.9
import PackageDescription
import Foundation

let coreLibDir = URL(fileURLWithPath: #filePath)
    .deletingLastPathComponent()          // app/macos
    .deletingLastPathComponent()          // app
    .deletingLastPathComponent()          // repo root
    .appendingPathComponent("core/target/release").path

let package = Package(
    name: "UniversalBenchmark",
    platforms: [.macOS(.v14)],
    targets: [
        .target(
            name: "CUBCore",
            path: "Sources/CUBCore"
        ),
        .executableTarget(
            name: "UniversalBenchmark",
            dependencies: ["CUBCore"],
            path: "Sources/UniversalBenchmark",
            linkerSettings: [
                .unsafeFlags([
                    "-L", coreLibDir,
                    "-lub_core",
                    "-Xlinker", "-rpath", "-Xlinker", "@executable_path",
                    "-Xlinker", "-rpath", "-Xlinker", "@executable_path/../Frameworks",
                ])
            ]
        ),
    ],
    swiftLanguageVersions: [.v5]
)