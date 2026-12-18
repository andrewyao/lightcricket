import UIKit
import WebKit

/// Hears the page: `crates/client/src/native.rs` sends these lines.
final class Bridge: NSObject, WKScriptMessageHandler {
    static let name = "cricket"

    private let bat = UIImpactFeedbackGenerator(style: .rigid)
    private let pads = UIImpactFeedbackGenerator(style: .soft)
    private let stumps = UINotificationFeedbackGenerator()

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        guard let words = (message.body as? String)?.split(separator: " ") else { return }
        switch words.first {
        case "bat":
            let sweet = words.dropFirst().first.flatMap { Double($0) } ?? 1
            bat.impactOccurred(intensity: 0.4 + 0.6 * min(max(sweet, 0), 1))
        case "pads":
            pads.impactOccurred()
        case "stumps":
            stumps.notificationOccurred(.error)
        case "awake":
            UIApplication.shared.isIdleTimerDisabled = true
            bat.prepare()
        case "idle":
            UIApplication.shared.isIdleTimerDisabled = false
        default:
            break
        }
    }
}
