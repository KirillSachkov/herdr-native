import Foundation
import XCTest

// A UI test bundle with no host app. Only the newly created simulator is targeted.
final class Phone: XCTestCase {
    @MainActor
    private func waitFor(_ phase: String) async throws {
        let request = URLRequest(url: URL(string: endpoint + "/__progress")!,
                                 cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 5)
        let deadline = Date().addingTimeInterval(30)
        var progress = ""
        repeat {
            let (response, _) = try await URLSession.shared.data(for: request)
            progress = String(decoding: response, as: UTF8.self)
            if progress.split(separator: " ").contains(Substring(phase)) { return }
            try await Task.sleep(nanoseconds: 300_000_000)
        } while Date() < deadline
        XCTFail("Waiting for \(phase). Reached: \(progress)")
    }

    @MainActor
    private func tap(_ element: XCUIElement) {
        XCTAssertTrue(element.waitForExistence(timeout: 12))
        XCTAssertTrue(element.isHittable)
        element.tap()
    }

    @MainActor
    private func row(_ label: String, in app: XCUIApplication) -> XCUIElement {
        let query = NSPredicate(format: "label == %@ OR identifier == %@", label, label)
        return app.descendants(matching: .any).matching(query).firstMatch
    }

    @MainActor
    private func reduceMotion() {
        let settings = XCUIApplication(bundleIdentifier: "com.apple.Preferences")
        settings.launch()
        for name in ["Accessibility", "Motion"] {
            let item = row(name, in: settings)
            for _ in 0..<4 {
                if item.waitForExistence(timeout: 2), item.isHittable { break }
                settings.swipeUp()
            }
            tap(item)
        }
        let toggle = settings.switches["Reduce Motion"].firstMatch
        XCTAssertTrue(toggle.waitForExistence(timeout: 8))
        if toggle.value as? String == "0" { tap(toggle) }
        XCTAssertEqual(toggle.value as? String, "1")
    }

    @MainActor
    private func shareAction(_ label: String, in safari: XCUIApplication,
                             springboard: XCUIApplication, scroll: Bool) throws {
        for attempt in 0..<5 {
            for app in [safari, springboard] {
                let item = row(label, in: app)
                if item.waitForExistence(timeout: 1), item.isHittable {
                    item.tap()
                    return
                }
            }
            if scroll && attempt < 4 {
                let start = safari.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.86))
                let end = safari.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.4))
                start.press(forDuration: 0.05, thenDragTo: end)
            }
        }
        XCTFail("Cannot reach \(label) in Safari Share sheet")
    }

    @MainActor
    func testInstalledCompanion() async throws {
        continueAfterFailure = false
        let device = XCUIDevice.shared
        device.orientation = .portrait
        reduceMotion()
        let safari = XCUIApplication(bundleIdentifier: "com.apple.mobilesafari")
        safari.activate()
        try await waitFor("safari")
        tap(safari.webViews.buttons["Settings"].firstMatch)
        tap(safari.webViews.buttons["System theme"].firstMatch)
        try await waitFor("dark")
        try await waitFor("light")

        let springboard = XCUIApplication(bundleIdentifier: "com.apple.springboard")
        let share = safari.buttons["Share"].firstMatch
        if share.waitForExistence(timeout: 2), share.isHittable {
            tap(share)
        } else {
            // Compact Safari puts Share in the page menu.
            tap(safari.buttons["More"].firstMatch)
            try shareAction("Share", in: safari, springboard: springboard, scroll: false)
        }
        try shareAction("Add to Home Screen", in: safari, springboard: springboard, scroll: true)
        for app in [safari, springboard] {
            let toggle = app.switches["Open as Web App"].firstMatch
            if toggle.waitForExistence(timeout: 1), toggle.value as? String == "0" {
                tap(toggle)
                XCTAssertEqual(toggle.value as? String, "1")
            }
        }
        try shareAction("Add", in: safari, springboard: springboard, scroll: false)
        let icon = springboard.icons["Herdr Kit"].firstMatch
        if !icon.waitForExistence(timeout: 6) { device.press(.home) }
        for _ in 0..<2 {
            if icon.waitForExistence(timeout: 3), icon.isHittable { break }
            springboard.swipeLeft()
        }
        tap(icon)
        try await waitFor("portrait")
        device.orientation = .landscapeLeft
        try await waitFor("landscape")
        device.orientation = .portrait
        try await waitFor("offline")
    }
}
