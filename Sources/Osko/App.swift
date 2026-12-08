import AppKit
import SwiftUI

@MainActor
final class WindowDelegate: NSObject, NSApplicationDelegate {
    private var reopenMainWindow: (() -> Void)?
    private var statusBarController: StatusBarController?

    func attach(store: WorkbenchStore, reopen: @escaping @MainActor () -> Void) {
        self.reopenMainWindow = reopen
        if statusBarController == nil {
            let controller = StatusBarController(store: store) { [weak self] in
                self?.reopenMainWindow?()
            }
            self.statusBarController = controller
            store.onLiveUpdate = { [weak controller] in
                controller?.refreshStatusButton()
            }
            controller.refreshStatusButton()
        }
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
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

/// Hosts `@Environment(\.openWindow)` inside a View (never directly on the `App` struct)
/// to avoid SwiftUI's `AppGraph.makeMainMenu` recursive invalidation loop on macOS 26/27.
private struct MainWindowRoot: View {
    let store: WorkbenchStore
    let delegate: WindowDelegate
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        WorkbenchShellView(store: store)
            .frame(minWidth: 960, minHeight: 620)
            .containerBackground(.thinMaterial, for: .window)
            .onAppear {
                delegate.attach(store: store) { [openWindow] in
                    openWindow(id: "workbench")
                    NSApp.activate(ignoringOtherApps: true)
                }
            }
    }
}

struct OskoApp: App {
    @NSApplicationDelegateAdaptor(WindowDelegate.self) private var delegate
    @State private var store = WorkbenchStore()

    var body: some Scene {
        Window("Osko", id: "workbench") {
            MainWindowRoot(store: store, delegate: delegate)
        }
        .defaultSize(width: 1220, height: 800)
    }
}
