// swift-tools-version:5.9
import PackageDescription

// The phone's UI library: tokens, styles, components and bot faces. It never uses the core's bindings.
let package = Package(
    name: "MousseUI",
    platforms: [.iOS(.v15)],
    products: [.library(name: "MousseUI", targets: ["MousseUI"])],
    targets: [.target(name: "MousseUI")]
)
