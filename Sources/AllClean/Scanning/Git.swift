import Foundation

enum Git {
    /// A real git binary. We never call /usr/bin/git directly, because on a Mac
    /// without the developer tools it pops up an install prompt.
    static let path: String? = [
        "/opt/homebrew/bin/git",
        "/usr/local/bin/git",
        "/Library/Developer/CommandLineTools/usr/bin/git",
        "/Applications/Xcode.app/Contents/Developer/usr/bin/git",
    ].first { FileManager.default.isExecutableFile(atPath: $0) }

    static var isAvailable: Bool { path != nil }

    @discardableResult
    static func run(_ args: [String]) -> String? {
        guard let path else { return nil }
        let process = Process()
        process.executableURL = URL(fileURLWithPath: path)
        process.arguments = args
        let out = Pipe()
        process.standardOutput = out
        process.standardError = FileHandle.nullDevice
        do { try process.run() } catch { return nil }
        let data = out.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        guard process.terminationStatus == 0 else { return nil }
        return String(data: data, encoding: .utf8)
    }

    struct Worktree {
        let path: URL
        let branch: String?
        let isMain: Bool
        let isPrunable: Bool
    }

    static func worktrees(of repo: URL) -> [Worktree] {
        guard let text = run(["-C", repo.path, "worktree", "list", "--porcelain"]) else { return [] }
        var result: [Worktree] = []
        let blocks = text.components(separatedBy: "\n\n")
        for (index, block) in blocks.enumerated() {
            var path: String?
            var branch: String?
            var prunable = false
            for line in block.split(separator: "\n") {
                if line.hasPrefix("worktree ") { path = String(line.dropFirst("worktree ".count)) }
                if line.hasPrefix("branch ") {
                    branch = String(line.dropFirst("branch ".count)).replacingOccurrences(of: "refs/heads/", with: "")
                }
                if line.hasPrefix("prunable") { prunable = true }
            }
            if let path {
                result.append(Worktree(path: URL(fileURLWithPath: path).standardizedFileURL, branch: branch,
                                       isMain: index == 0, isPrunable: prunable))
            }
        }
        return result
    }

    static func hasUncommittedChanges(_ worktree: URL) -> Bool {
        guard let out = run(["-C", worktree.path, "status", "--porcelain"]) else { return true }
        return !out.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    static func prune(_ repo: URL) {
        run(["-C", repo.path, "worktree", "prune"])
    }
}
