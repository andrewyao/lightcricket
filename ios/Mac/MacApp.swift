import SwiftUI

@main
struct MacApp: App {
    #if DEBUG
        @NSApplicationDelegateAdaptor private var unseen: Unseen
    #endif

    var body: some Scene {
        // One window; closing it quits.
        Window("Light Cricket", id: "game") {
            MacGameView()
                .frame(minWidth: 800, minHeight: 720)
                .preferredColorScheme(.dark)
        }
        .defaultSize(width: 1280, height: 800)
        .commands {
            CommandGroup(replacing: .help) {
                Link("Light Cricket Support", destination: URL(string: "https://andrewyao.app/cricket/app/")!)
            }
        }
    }
}

#if DEBUG
    /// Keeps the app out of the way of whoever is at the Mac while its tests
    /// run: no icon in the Dock, never in front, and a window nobody can see.
    private final class Unseen: NSObject, NSApplicationDelegate {
        private var watch: NSObjectProtocol?

        func applicationWillFinishLaunching(_: Notification) {
            guard ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] != nil else { return }
            NSApp.setActivationPolicy(.accessory)
            watch = NotificationCenter.default.addObserver(
                forName: NSWindow.didUpdateNotification, object: nil, queue: nil
            ) { ($0.object as? NSWindow)?.alphaValue = 0 }
        }
    }
#endif
