import SwiftUI

@main
struct MacApp: App {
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
