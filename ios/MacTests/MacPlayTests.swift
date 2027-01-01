import WebKit
import XCTest

@testable import LightCricketMac

/// Runs inside the app, and plays by sending its window key presses.
@MainActor
final class MacPlayTests: XCTestCase {
    private enum Key: UInt16 {
        case space = 49, escape = 53, x = 7, q = 12
        var text: String {
            switch self {
            case .space: " "
            case .escape: "\u{1b}"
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
        // A covered page neither draws nor plays, so the window stays on top of
        // whatever else is in use. The app keeps it from being seen.
        window.level = .floating
        window.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        window.orderFrontRegardless()
        // Whoever is at the Mac clicks through it: a stray click would play a
        // shot, pause the game, or close the window and quit the app.
        window.ignoresMouseEvents = true
        // Each test starts at the menu.
        try await reload()
    }

    func testAGameReturnsToTheMenu() async throws {
        try await level("easy")
        _ = try await js("document.querySelector('[data-overs=\"2\"]').click(), true")
        try await Task.sleep(for: .seconds(1))
        try await snap("1 menu")
        try await startPlay()
        let score = try await text("score")
        XCTAssertTrue(score.contains("FROM 12 BALLS"), score)
        let stakes = try await text("stakes")
        XCTAssertTrue(stakes.contains("Easy"), stakes)
        let frames = try await pitch.web.callAsyncJavaScript(
            """
            const gpu = !!(navigator.gpu && await navigator.gpu.requestAdapter().catch(() => null));
            let n = 0; const t = performance.now();
            while (performance.now() - t < 4000) { await new Promise(requestAnimationFrame); n++; }
            return `${(n / 4).toFixed(0)} frames a second, WebGPU ${gpu}, ${innerWidth}x${innerHeight} at ${devicePixelRatio}x`;
            """, contentWorld: .page)
        print("SPEED", frames ?? "none")
        try await snap("2 play")

        // Space swings, skips a replay or sends in the next batter, so pressing on ends the game.
        let deadline = Date(timeIntervalSinceNow: 400)
        while try await hidden("over"), Date() < deadline {
            press(.space)
            try await Task.sleep(for: .milliseconds(150))
        }
        try await shows("over")
        try await snap("3 result")
        let finish = try await text("finish")
        XCTAssertTrue(finish.contains("Quit to Menu"))
        press(.escape)
        try await shows("menu")
        let noBest = try await js("!document.getElementById('menu').innerText.includes('Best on')")
        XCTAssertTrue(noBest)
    }

    func testKeysAndShortcuts() async throws {
        try await level("easy")
        try await startPlay()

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

    /// The left button hits left and the right one right.
    func testEachButtonHitsItsOwnWayWhereverItIsPressed() async throws {
        let left = ["On drive", "Flick", "Pull", "Hook", "Sweep"]
        let right = ["Off drive", "Cover drive", "Square drive", "Square cut", "Cut"]
        for (across, second, way) in [(0.3, false, left), (0.7, false, left), (0.3, true, right)] {
            try await reload()
            try await level("medium")
            try await startPlay()
            // A straight drive can come from either side, so bat on until
            // one goes to a side.
            var shot = "Straight drive"
            var leftHanded = false
            while shot.contains("Straight drive") {
                try await until("the marker is on the green") {
                    if try await self.js("!!document.querySelector('#replay-tag:not(.hidden), #paused:not(.hidden), #next-batter:not(.hidden)')") { self.press(.space) }
                    return try await self.js(
                        """
                        document.getElementById('caption').textContent.includes('km/h')
                            && parseFloat(document.getElementById('meter-mark').style.top) > 71
                        """)
                }
                leftHanded = try await text("facing").contains("Left")
                click(across: across, second: second)
                try await until("a shot is played") {
                    shot = try await self.text("caption")
                    return shot.contains(", ") && !shot.contains("km/h")
                }
                print("SAVED shot", across, second ? "second button" : "main button", leftHanded ? "left-hander" : "right-hander", shot)
            }
            // A left-hander's sides are the other way round.
            let way = leftHanded ? (way == left ? right : left) : way
            XCTAssertTrue(way.contains { shot.localizedCaseInsensitiveContains($0) }, "\(across), \(second), left-hander \(leftHanded): \(shot)")
        }
        try await reload()
        try await level("easy")
    }

    func testRightClicksBringUpNoMenu() async throws {
        for place in ["stage", "menu", "play", "nation"] {
            let held = try await js(
                "!document.getElementById('\(place)').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, button: 2 }))")
            XCTAssertTrue(held, "no menu over \(place)")
        }
    }

    func testTheSmallestWindowFitsTheMenu() async throws {
        let was = window.frame
        defer { window.setFrame(was, display: true) }
        window.setContentSize(window.contentMinSize)
        // The tallest menu there is.
        try await level("medium")
        _ = try await js("document.querySelector('[data-players=\"2\"]').click(), true")
        try await until("Medium and two players are chosen") {
            try await self.js(
                "!!document.querySelector('#menu.two [data-difficulty=\"medium\"].on') && innerHeight === \(Int(self.window.contentLayoutRect.height))")
        }
        let fits = try await js(
            "(() => { const r = document.getElementById('play').getBoundingClientRect(); return r.top >= 0 && r.bottom <= innerHeight; })()")
        try await snap("5 smallest")
        try await level("easy")
        _ = try await js("document.querySelector('[data-players=\"1\"]').click(), true")
        try await Task.sleep(for: .milliseconds(200))
        XCTAssertTrue(fits, "Start is in view at \(window.contentMinSize)")
    }

    private func event(_ key: Key, _ flags: NSEvent.ModifierFlags = [], up: Bool = false) -> NSEvent {
        NSEvent.keyEvent(
            with: up ? .keyUp : .keyDown, location: .zero, modifierFlags: flags,
            timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil,
            characters: key.text, charactersIgnoringModifiers: key.text, isARepeat: false, keyCode: key.rawValue)!
    }

    private func level(_ name: String) async throws {
        _ = try await js("document.querySelector('[data-difficulty=\"\(name)\"]').click(), true")
    }

    /// From the menu to the first ball: Space, and again once the openers'
    /// card takes it.
    private func startPlay() async throws {
        // With a match kept, Space goes back to that.
        if try await hidden("go-on") {
            press(.space)
        } else {
            // Once for the choices, and again to start.
            _ = try await js("document.getElementById('play').click(), true")
            try await shows("go-back")
            _ = try await js("document.getElementById('play').click(), true")
        }
        try await shows("openers")
        try await until("the openers go out") {
            self.press(.space)
            return try await self.hidden("openers")
        }
        try await shows("help")
    }

    private func press(_ key: Key) {
        window.sendEvent(event(key))
        window.sendEvent(event(key, up: true))
    }

    /// Straight to the page: a window behind another app spends its first
    /// click on coming forward.
    private func click(across: Double, second: Bool) {
        let at = CGPoint(x: window.contentLayoutRect.width * across, y: window.contentLayoutRect.height * 0.4)
        let event = { (type: NSEvent.EventType) in
            NSEvent.mouseEvent(
                with: type, location: at, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                windowNumber: self.window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
        }
        if second {
            pitch.web.rightMouseDown(with: event(.rightMouseDown))
            pitch.web.rightMouseUp(with: event(.rightMouseUp))
        } else {
            pitch.web.mouseDown(with: event(.leftMouseDown))
            pitch.web.mouseUp(with: event(.leftMouseUp))
        }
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
            try await Task.sleep(for: .milliseconds(10))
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
