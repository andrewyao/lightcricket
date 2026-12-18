import XCTest

@MainActor
final class PlayTests: XCTestCase {
    private let app = XCUIApplication()

    func testAGameIsPlayedAndRemembered() {
        continueAfterFailure = false
        open()
        app.buttons["Easy"].firstMatch.tap()
        app.buttons["2"].firstMatch.tap()
        snap("1 menu")

        app.buttons["Play"].firstMatch.tap()
        let hit = app.buttons["Hit"].firstMatch
        XCTAssertTrue(hit.waitForExistence(timeout: 15), "the touch pad shows")
        snap("2 play")
        // Any tap swings or skips a replay, so tapping on ends the game.
        let over = app.staticTexts["Stumps"].firstMatch
        let deadline = Date(timeIntervalSinceNow: 400)
        while !over.exists, Date() < deadline {
            if hit.exists, hit.isHittable { hit.tap() }
        }
        XCTAssertTrue(over.exists, "the game ends")
        XCTAssertTrue(text("Best on Easy, 2 overs").waitForExistence(timeout: 5), "the result card has the best")
        snap("3 result")

        app.terminate()
        open()
        XCTAssertTrue(text("Best on Easy, 2 overs").waitForExistence(timeout: 5), "the best survives a relaunch")
        snap("4 relaunched")

        app.buttons["Hard"].firstMatch.tap()
        app.buttons["5"].firstMatch.tap()
        sleep(1)
        app.terminate()
        open()
        app.buttons["Play"].firstMatch.tap()
        XCTAssertTrue(text("/5 ov").waitForExistence(timeout: 15), "the length survives a relaunch")
        snap("5 hard")
        app.buttons["Pause"].firstMatch.tap()
        XCTAssertTrue(text("Hard").waitForExistence(timeout: 5), "the level survives a relaunch")
        snap("6 paused")
    }

    func testPlayWorksStraightAfterALaunch() {
        var ignored = 0
        for _ in 0..<12 {
            open()
            app.buttons["Easy"].firstMatch.tap()
            app.buttons["2"].firstMatch.tap()
            app.buttons["Play"].firstMatch.tap()
            if !app.buttons["Hit"].firstMatch.waitForExistence(timeout: 8) { ignored += 1 }
            app.terminate()
        }
        XCTAssertEqual(ignored, 0, "taps on Play ignored over 12 launches")
    }

    func testPullingBackAndLettingGoPlaysAShot() {
        continueAfterFailure = false
        open()
        app.buttons["Easy"].firstMatch.tap()
        app.buttons["Pull (Advanced)"].firstMatch.tap()
        snap("1 pull menu")
        app.buttons["Play"].firstMatch.tap()
        XCTAssertTrue(app.buttons["Pause"].firstMatch.waitForExistence(timeout: 15), "play starts")
        XCTAssertFalse(app.buttons["Hit"].firstMatch.exists, "no Hit button when pulling")

        let from = app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
        let to = from.withOffset(CGVector(dx: 0, dy: 110))
        // Only a shot's caption says how the bat met the ball.
        let met = NSPredicate(format: "label CONTAINS 'middled' OR label CONTAINS ' edge' OR label CONTAINS 'beaten'")
        let shot = app.staticTexts.matching(met).firstMatch
        let deadline = Date(timeIntervalSinceNow: 120)
        while !shot.exists, Date() < deadline {
            from.press(forDuration: 0.05, thenDragTo: to)
        }
        XCTAssertTrue(shot.exists, "letting go swings")
        snap("2 pulled shot")

        app.terminate()
        open()
        XCTAssertTrue(text("Pull down, let go").waitForExistence(timeout: 5), "the choice survives a relaunch")
    }

    private func open() {
        app.launch()
        XCTAssertTrue(app.buttons["Play"].firstMatch.waitForExistence(timeout: 60), "the menu loads")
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
