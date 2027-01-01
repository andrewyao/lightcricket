import XCTest

@MainActor
final class PlayTests: XCTestCase {
    private let app = XCUIApplication()

    func testAGameAndSavedSettings() {
        continueAfterFailure = false
        open()
        app.buttons["1 Player"].firstMatch.tap()
        app.buttons["Easy"].firstMatch.tap()
        app.buttons["2"].firstMatch.tap()
        snap("1 menu")

        startPlay()
        snap("1b openers")
        app.buttons["Start batting"].firstMatch.tap()
        let hit = app.buttons["Hit"].firstMatch
        XCTAssertTrue(hit.waitForExistence(timeout: 15), "the touch pad shows")
        XCTAssertTrue(text("FROM 12 BALLS").exists)
        for direction in ["left", "up", "down", "right"] {
            let step = app.buttons["Step \(direction)"].firstMatch
            XCTAssertTrue(step.isHittable)
            step.tap()
        }
        snap("2 play")
        // Any tap swings or skips a replay, and the next batter is sent in as
        // they are, so tapping on ends the game.
        let takeGuard = app.buttons["Take guard"].firstMatch
        let over = app.buttons["Quit to Menu"].firstMatch
        let deadline = Date(timeIntervalSinceNow: 400)
        while !over.exists, Date() < deadline {
            // The pad goes when a batter is out, so it is looked at only once.
            if let pad = try? hit.snapshot() {
                app.coordinate(withNormalizedOffset: .zero)
                    .withOffset(CGVector(dx: pad.frame.midX, dy: pad.frame.midY)).tap()
            } else if takeGuard.exists, takeGuard.isHittable { takeGuard.tap() }
        }
        XCTAssertTrue(over.exists, "the game ends")
        XCTAssertFalse(text("Best on").exists)
        snap("3 result")
        // The buttons take no tap meant for the last ball.
        sleep(2)
        app.buttons["Quit to Menu"].firstMatch.tap()
        XCTAssertTrue(play.waitForExistence(timeout: 5))
        XCTAssertFalse(text("Best on").exists)
        snap("4 menu")

        app.buttons["Hard"].firstMatch.tap()
        app.buttons["5"].firstMatch.tap()
        sleep(1)
        app.terminate()
        open()
        startPlay()
        app.buttons["Start batting"].firstMatch.tap()
        XCTAssertTrue(text("/5 OV").waitForExistence(timeout: 15), "the length survives a relaunch")
        snap("5 hard")
        app.buttons["Pause"].firstMatch.tap()
        XCTAssertTrue(text("Hard").waitForExistence(timeout: 5), "the level survives a relaunch")
        snap("6 paused")
    }

    func testTheHitButtonHitsToTheSideItIsTapped() {
        continueAfterFailure = false
        open()
        let left = ["On drive", "Flick", "Pull", "Hook", "Sweep"]
        let right = ["Off drive", "Cover drive", "Square drive", "Square cut"]
        app.buttons["1 Player"].firstMatch.tap()
        for (level, x) in [("Medium", 0.25), ("Hard", 0.75)] {
            app.buttons[level].firstMatch.tap()
            startPlay()
            app.buttons["Right-handed"].firstMatch.tap()
            app.buttons["Start batting"].firstMatch.tap()
            let pause = app.buttons["Pause"].firstMatch
            XCTAssertTrue(pause.waitForExistence(timeout: 10))
            XCTAssertTrue(pause.isHittable)
            let hit = app.buttons["Hit"].firstMatch
            XCTAssertTrue(hit.isHittable)

            // Tap through the run-up until a swing registers.
            let side = hit.coordinate(withNormalizedOffset: CGVector(dx: x, dy: 0.5))
            let shot = app.staticTexts.matching(NSPredicate(
                format: "label MATCHES %@", "(\((left + right + ["Straight drive"]).joined(separator: "|"))), .*")).firstMatch
            let deadline = Date(timeIntervalSinceNow: 20)
            while !shot.exists, Date() < deadline { side.tap() }
            XCTAssertTrue(shot.exists)
            let strokes = x < 0.5 ? left : right
            let caption = shot.label
            XCTAssertTrue((strokes + ["Straight drive"]).contains { caption.hasPrefix($0 + ",") }, caption)
            pause.tap()
            app.buttons["Quit to menu"].firstMatch.tap()
            XCTAssertTrue(play.waitForExistence(timeout: 5))
        }
    }

    func testPlayWorksStraightAfterALaunch() {
        var ignored = 0
        for _ in 0..<12 {
            open()
            app.buttons["Easy"].firstMatch.tap()
            app.buttons["2"].firstMatch.tap()
            play.tap()
            if !app.buttons["Start batting"].firstMatch.waitForExistence(timeout: 8) { ignored += 1 }
            app.terminate()
        }
        XCTAssertEqual(ignored, 0, "taps on Start ignored over 12 launches")
    }

    /// It starts a new game.
    private var play: XCUIElement {
        app.buttons.matching(NSPredicate(format: "label MATCHES 'Start *'")).firstMatch
    }

    private func open() {
        app.launch()
        // With a match kept there is nothing to choose until a new one is asked for.
        let either = app.buttons.matching(NSPredicate(format: "label MATCHES 'Start *' OR label == 'New game'")).firstMatch
        XCTAssertTrue(either.waitForExistence(timeout: 60), "the menu loads")
        let anew = app.buttons["New game"].firstMatch
        if anew.exists { anew.tap() }
        XCTAssertTrue(play.waitForExistence(timeout: 5), "a new game can be started")
    }

    /// Presses Start, and waits until the openers' card takes a press.
    private func startPlay() {
        play.tap()
        XCTAssertTrue(app.buttons["Start batting"].firstMatch.waitForExistence(timeout: 15), "the openers are asked for")
        sleep(1)
    }

    private func text(_ part: String) -> XCUIElement {
        app.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", part)).firstMatch
    }

    private func snap(_ name: String) {
        let shot = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        shot.name = name
        shot.lifetime = .keepAlways
        add(shot)
    }
}
