import Foundation

/// Writes a line to the system log whenever the main thread stops answering for more than a
/// second, with how long it took. A person can find these lines in Console, and the build's
/// smoke test fails when one shows up.
///
/// Under the smoke test (`ALLCLEAN_TEST_SAMPLES` names a folder), a pause also starts the
/// system's `sample` tool, so the test can show where the main thread was stuck.
enum Watchdog {
    private static let limit: TimeInterval = 1
    /// Early enough that the sample still catches the main thread in the middle of a pause.
    private static let sampleAfter: TimeInterval = 0.4

    static func start() {
        let samples = ProcessInfo.processInfo.environment["ALLCLEAN_TEST_SAMPLES"]
        let thread = Thread {
            var count = 0
            while true {
                let sent = Date()
                let answered = DispatchSemaphore(value: 0)
                DispatchQueue.main.async { answered.signal() }
                if let samples, answered.wait(timeout: .now() + sampleAfter) == .timedOut {
                    count += 1
                    sampleMainThread(into: "\(samples)/pause-\(count).txt")
                    answered.wait()
                } else if samples == nil, answered.wait(timeout: .now() + limit) == .timedOut {
                    answered.wait()
                }
                let took = Date().timeIntervalSince(sent)
                if took > limit {
                    NSLog("AllClean main thread blocked for %.1f s", took)
                }
                Thread.sleep(forTimeInterval: 0.5)
            }
        }
        thread.name = "AllClean watchdog"
        thread.qualityOfService = .utility
        thread.start()
    }

    private static func sampleMainThread(into path: String) {
        let tool = Process()
        tool.executableURL = URL(fileURLWithPath: "/usr/bin/sample")
        tool.arguments = [String(ProcessInfo.processInfo.processIdentifier), "1", "1", "-mayDie", "-file", path]
        tool.standardOutput = FileHandle.nullDevice
        tool.standardError = FileHandle.nullDevice
        try? tool.run()
    }
}
