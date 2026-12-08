import AppKit
import SwiftUI

@MainActor
final class WindowDelegate: NSObject, NSApplicationDelegate {
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}

struct OskoApp: App {
    @NSApplicationDelegateAdaptor(WindowDelegate.self) private var delegate
    @State private var store = WorkbenchStore()

    var body: some Scene {
        Window("Osko", id: "workbench") {
            WorkbenchShellView(store: store)
                .frame(minWidth: 960, minHeight: 620)
                .containerBackground(.thinMaterial, for: .window)
        }
        .defaultSize(width: 1220, height: 800)
    }
}
