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
