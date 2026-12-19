import WebKit

/// Hears the page: `crates/client/src/native.rs` sends these lines. A Mac
/// has nothing to buzz, so only the display's sleep matters.
final class MacBridge: NSObject, WKScriptMessageHandler {
    static let name = "cricket"

    private(set) var awake: (any NSObjectProtocol)?

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        switch message.body as? String {
        case "awake" where awake == nil:
            awake = ProcessInfo.processInfo.beginActivity(
                options: [.userInitiated, .idleDisplaySleepDisabled], reason: "Playing")
        case "idle":
            awake.map(ProcessInfo.processInfo.endActivity)
            awake = nil
        default:
            break
        }
    }
}
