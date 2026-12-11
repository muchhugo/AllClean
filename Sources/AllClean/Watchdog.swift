import Foundation

/// Writes a line to the system log whenever the main thread stops answering for more than a
/// second, with how long it took. A person can find these lines in Console, and the build's
/// smoke test fails when one shows up.
enum Watchdog {
    private static let limit: TimeInterval = 1

    static func start() {
        let thread = Thread {
            while true {
                let sent = Date()
                let answered = DispatchSemaphore(value: 0)
                DispatchQueue.main.async { answered.signal() }
                if answered.wait(timeout: .now() + limit) == .timedOut {
                    answered.wait()
                    NSLog("AllClean main thread blocked for %.1f s", Date().timeIntervalSince(sent))
                }
                Thread.sleep(forTimeInterval: 0.5)
            }
        }
        thread.name = "AllClean watchdog"
        thread.qualityOfService = .utility
        thread.start()
    }
}
