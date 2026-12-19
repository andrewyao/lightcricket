import WebKit
import XCTest

@testable import LightCricketMac

/// Runs inside the app, and plays by sending its window key presses.
@MainActor
final class MacPlayTests: XCTestCase {
    private enum Key: UInt16 {
        case space = 49, escape = 53, one = 18, two = 19, x = 7, q = 12
        var text: String {
            switch self {
            case .space: " "
            case .escape: "\u{1b}"
            case .one: "1"
            case .two: "2"
            case .x: "x"
            case .q: "q"
            }
        }
    }

    private var window: NSWindow!
    private var pitch: Pitch!

    override func setUp() async throws {
        continueAfterFailure = false
        try await until("the window opens") {
            self.window = NSApp.windows.first { self.find(in: $0.contentView) != nil }
            self.pitch = self.find(in: self.window?.contentView)
            return self.pitch != nil
        }
        // A covered page neither draws nor plays, so the window stays on top
        // of whatever else is in use, without taking the keyboard from it.
        window.level = .floating
        window.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        window.orderFrontRegardless()
        // Each test starts at the menu.
        try await reload()
    }

    func testAGameIsPlayedAndRemembered() async throws {
        press(.one)
        _ = try await js("document.querySelector('[data-overs=\"2\"]').click(), true")
        try await Task.sleep(for: .seconds(1))
        try await snap("1 menu")
        press(.space)
        try await shows("pause")
        let frames = try await pitch.web.callAsyncJavaScript(
            """
            const gpu = !!(navigator.gpu && await navigator.gpu.requestAdapter().catch(() => null));
            let n = 0; const t = performance.now();
            while (performance.now() - t < 4000) { await new Promise(requestAnimationFrame); n++; }
            return `${(n / 4).toFixed(0)} frames a second, WebGPU ${gpu}, ${innerWidth}x${innerHeight} at ${devicePixelRatio}x`;
            """, contentWorld: .page)
        print("SPEED", frames ?? "none")
        try await snap("2 play")

        // Space swings, or skips a replay, so pressing on ends the game.
        let deadline = Date(timeIntervalSinceNow: 400)
        while try await hidden("over"), Date() < deadline {
            press(.space)
            try await Task.sleep(for: .milliseconds(150))
        }
        try await shows("over")
        try await snap("3 result")
        let best = try await text("over-best")
        XCTAssertTrue(best.contains("Best on Easy, 2 overs"), best)

        try await reload()
        try await until("the menu has the best") { try await self.text("best") == best }
    }

    func testKeysAndShortcuts() async throws {
        press(.one)
        press(.space)
        try await shows("pause")

        press(.escape)
        try await shows("paused")
        XCTAssertFalse(pitch.web.performKeyEquivalent(with: event(.q, .command)), "Command-Q is left for the menu bar")
        pitch.web.keyDown(with: event(.q, .command))
        press(.x)
        try await Task.sleep(for: .milliseconds(500))
        let still = try await hidden("paused")
        XCTAssertFalse(still, "Command-Q does not quit to the menu")
        try await snap("4 paused")

        press(.space)
        try await until("play resumes") { try await self.hidden("paused") }
        NotificationCenter.default.post(name: NSApplication.didResignActiveNotification, object: NSApp)
        try await shows("paused")

        press(.q)
        try await shows("menu")
        let quit = NSApp.mainMenu?.items.compactMap(\.submenu).flatMap(\.items)
            .contains { $0.keyEquivalent == "q" && $0.keyEquivalentModifierMask == .command }
        XCTAssertEqual(quit, true, "the menu bar can quit")
    }

    func testTheSmallestWindowFitsTheMenu() async throws {
        let was = window.frame
        defer { window.setFrame(was, display: true) }
        window.setContentSize(window.contentMinSize)
        // The tallest menu there is.
        press(.two)
        _ = try await js("document.querySelector('[data-players=\"2\"]').click(), true")
        try await until("Medium and two players are chosen") {
            try await self.js(
                "!!document.querySelector('#menu.two [data-difficulty=\"medium\"].on') && innerHeight === \(Int(self.window.contentLayoutRect.height))")
        }
        let fits = try await js(
            "(() => { const r = document.getElementById('play').getBoundingClientRect(); return r.top >= 0 && r.bottom <= innerHeight; })()")
        try await snap("5 smallest")
        press(.one)
        _ = try await js("document.querySelector('[data-players=\"1\"]').click(), true")
        try await Task.sleep(for: .milliseconds(200))
        let saved = try await text("best")
        print("SAVED", saved)
        XCTAssertTrue(fits, "Play is in view at \(window.contentMinSize)")
    }

    private func event(_ key: Key, _ flags: NSEvent.ModifierFlags = [], up: Bool = false) -> NSEvent {
        NSEvent.keyEvent(
            with: up ? .keyUp : .keyDown, location: .zero, modifierFlags: flags,
            timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil,
            characters: key.text, charactersIgnoringModifiers: key.text, isARepeat: false, keyCode: key.rawValue)!
    }

    private func press(_ key: Key) {
        window.sendEvent(event(key))
        window.sendEvent(event(key, up: true))
    }

    private func find(in view: NSView?) -> Pitch? {
        (view as? Pitch) ?? view?.subviews.lazy.compactMap { self.find(in: $0) }.first
    }

    private func js(_ code: String) async throws -> Bool {
        (try? await pitch.web.evaluateJavaScript(code)) as? Bool ?? false
    }

    /// Starts the page over. The old one answers until the new one is in.
    private func reload() async throws {
        _ = try await js("window.old = true")
        pitch.web.load(URLRequest(url: BundleScheme.home))
        try await until("the page starts over") {
            try await self.js("!window.old && document.body?.classList.contains('native') === true")
        }
        try await shows("menu")
    }

    private func hidden(_ id: String) async throws -> Bool {
        try await js("document.getElementById('\(id)').classList.contains('hidden')")
    }

    private func text(_ id: String) async throws -> String {
        try await pitch.web.evaluateJavaScript("document.getElementById('\(id)').textContent") as? String ?? ""
    }

    private func shows(_ id: String) async throws {
        try await until("\(id) shows") {
            try await self.js("document.getElementById('\(id)')?.classList.contains('hidden') === false")
        }
    }

    private func until(_ what: String, _ done: () async throws -> Bool) async throws {
        let deadline = Date(timeIntervalSinceNow: 30)
        while Date() < deadline {
            if try await done() { return }
            try await Task.sleep(for: .milliseconds(50))
        }
        let seen = window?.occlusionState.contains(.visible) ?? false
        let page = try? await pitch?.web.evaluateJavaScript(
            "`hidden ${document.hidden}, ${document.getElementById('loading')?.className}: ${document.getElementById('loading')?.textContent}`")
        XCTFail("waited 30 s: \(what) (window in view \(seen), app active \(NSApp.isActive), page \(page ?? "silent"))")
    }

    private func snap(_ name: String) async throws {
        let shot = XCTAttachment(image: try await pitch.web.takeSnapshot(configuration: nil))
        shot.name = name
        shot.lifetime = .keepAlways
        add(shot)
    }
}
