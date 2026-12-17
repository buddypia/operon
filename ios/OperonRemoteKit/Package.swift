// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "OperonRemoteKit",
    platforms: [
        .iOS(.v17),
        .macOS(.v14),
    ],
    products: [
        .library(
            name: "OperonRemoteKit",
            targets: ["OperonRemoteKit"]
        ),
    ],
    targets: [
        .target(
            name: "OperonRemoteKit",
            path: "Sources/OperonRemoteKit"
        ),
        .testTarget(
            name: "OperonRemoteKitTests",
            dependencies: ["OperonRemoteKit"],
            path: "Tests/OperonRemoteKitTests"
        ),
    ]
)
