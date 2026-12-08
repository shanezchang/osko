import AppKit
import SwiftUI

@MainActor
final class WindowDelegate: NSObject, NSApplicationDelegate {
    var reopenMainWindow: (() -> Void)?

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        // Keep Osko quietly alive in the menu bar when the main window is closed
        let menuBarEnabled = UserDefaults.standard.object(forKey: "osko.showMenuBarExtra") as? Bool ?? true
        return !menuBarEnabled
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        if !flag {
            reopenMainWindow?()
        }
        return true
    }
}

struct OskoApp: App {
    @NSApplicationDelegateAdaptor(WindowDelegate.self) private var delegate
    @State private var store = WorkbenchStore()
    @AppStorage("osko.showMenuBarExtra") private var showMenuBarExtra: Bool = true
    @Environment(\.openWindow) private var openWindow

    var body: some Scene {
        Window("Osko", id: "workbench") {
            WorkbenchShellView(store: store)
                .frame(minWidth: 960, minHeight: 620)
                .containerBackground(.thinMaterial, for: .window)
                .onAppear {
                    delegate.reopenMainWindow = { [openWindow] in
                        openWindow(id: "workbench")
                        NSApp.activate(ignoringOtherApps: true)
                    }
                }
        }
        .defaultSize(width: 1220, height: 800)

        MenuBarExtra(isInserted: $showMenuBarExtra) {
            MenuBarPopoverView(store: store) {
                openWindow(id: "workbench")
                NSApp.activate(ignoringOtherApps: true)
            }
        } label: {
            MenuBarLabelView(store: store)
        }
        .menuBarExtraStyle(.window)
    }
}
