import SwiftUI
import WebKit

/// The game: the web client, served from the app's own bundle.
struct MacGameView: NSViewRepresentable {
    func makeNSView(context: Context) -> Pitch { Pitch() }
    func updateNSView(_ view: Pitch, context: Context) {}
}

/// Holds the page and takes the keys it has no use for, which would
/// otherwise beep.
final class Pitch: NSView, WKNavigationDelegate {
    let web: GameWebView

    init() {
        let config = WKWebViewConfiguration()
        config.setURLSchemeHandler(BundleScheme(), forURLScheme: BundleScheme.name)
        config.userContentController.add(MacBridge(), name: MacBridge.name)
        config.mediaTypesRequiringUserActionForPlayback = []
        web = GameWebView(frame: .zero, configuration: config)
        super.init(frame: .zero)

        web.navigationDelegate = self
        web.underPageBackgroundColor = NSColor(named: "Launch")
        web.allowsLinkPreview = false
        #if DEBUG
        web.isInspectable = true
        #endif
        web.autoresizingMask = [.width, .height]
        addSubview(web)
        web.load(URLRequest(url: BundleScheme.home))

        NotificationCenter.default.addObserver(
            self, selector: #selector(pause), name: NSApplication.didResignActiveNotification, object: nil)
    }

    required init?(coder: NSCoder) { fatalError("made in code only") }

    override func viewDidMoveToWindow() {
        window?.makeFirstResponder(web)
    }

    override func keyDown(with event: NSEvent) {}

    /// The window can stay in view behind another app, so the page does not
    /// know to pause itself.
    @objc private func pause() {
        web.evaluateJavaScript("document.querySelector('#pause:not(.hidden)')?.click()")
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        // Not at once, lest a page that dies at launch spins.
        DispatchQueue.main.asyncAfter(deadline: .now() + 1) {
            webView.load(URLRequest(url: BundleScheme.home))
        }
    }
}

final class GameWebView: WKWebView {
    /// Command shortcuts are the menu bar's: the page would take the Q of
    /// Command-Q for its own.
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        event.modifierFlags.contains(.command) ? false : super.performKeyEquivalent(with: event)
    }

    override func keyDown(with event: NSEvent) {
        if !event.modifierFlags.contains(.command) { super.keyDown(with: event) }
    }

    /// Reload and the like have no place in a game.
    override func willOpenMenu(_ menu: NSMenu, with event: NSEvent) {
        menu.removeAllItems()
    }
}
