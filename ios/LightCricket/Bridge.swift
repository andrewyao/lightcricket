import CoreHaptics
import UIKit
import WebKit

/// Hears the page: `crates/client/src/native.rs` sends these lines.
final class Bridge: NSObject, WKScriptMessageHandler {
    static let name = "cricket"

    private let bat = UIImpactFeedbackGenerator(style: .rigid)
    private let pads = UIImpactFeedbackGenerator(style: .soft)
    private let stumps = UINotificationFeedbackGenerator()
    private let four = UIImpactFeedbackGenerator(style: .light)
    private lazy var engine: CHHapticEngine? = {
        guard CHHapticEngine.capabilitiesForHardware().supportsHaptics else { return nil }
        let engine = try? CHHapticEngine()
        engine?.playsHapticsOnly = true
        engine?.isAutoShutdownEnabled = true
        return engine
    }()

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
        case "four":
            four.impactOccurred()
        case "six":
            six()
        case "awake":
            UIApplication.shared.isIdleTimerDisabled = true
            bat.prepare()
        case "idle":
            UIApplication.shared.isIdleTimerDisabled = false
        default:
            break
        }
    }

    /// A thump, then a long strong rumble that dies away.
    private func six() {
        let full = CHHapticEventParameter(parameterID: .hapticIntensity, value: 1)
        let events = [
            CHHapticEvent(
                eventType: .hapticTransient,
                parameters: [full, CHHapticEventParameter(parameterID: .hapticSharpness, value: 0.7)],
                relativeTime: 0),
            CHHapticEvent(
                eventType: .hapticContinuous,
                parameters: [full, CHHapticEventParameter(parameterID: .hapticSharpness, value: 0.3)],
                relativeTime: 0.05, duration: 1),
        ]
        let fade = CHHapticParameterCurve(
            parameterID: .hapticIntensityControl,
            controlPoints: [
                .init(relativeTime: 0, value: 1),
                .init(relativeTime: 0.6, value: 1),
                .init(relativeTime: 1.05, value: 0),
            ],
            relativeTime: 0)
        do {
            // It stops itself when idle, so start it each time.
            try engine?.start()
            let pattern = try CHHapticPattern(events: events, parameterCurves: [fade])
            try engine?.makePlayer(with: pattern).start(atTime: CHHapticTimeImmediate)
        } catch {
            stumps.notificationOccurred(.success)
        }
    }
}
