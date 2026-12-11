import AppKit

/// What is installed and running right now, used to tell leftovers from live data.
struct InstalledApps {
    let bundleIDs: Set<String>
    let names: Set<String>
    let runningIDs: Set<String>
    let runningNames: Set<String>
    let binaries: Set<String>

    static func normalize(_ s: String) -> String {
        s.lowercased().filter { $0.isLetter || $0.isNumber }
    }

    static func looksLikeBundleID(_ s: String) -> Bool {
        let parts = s.split(separator: ".", omittingEmptySubsequences: false)
        guard parts.count >= 3, !s.contains(" ") else { return false }
        return parts.allSatisfy { part in
            !part.isEmpty && part.allSatisfy { $0.isLetter || $0.isNumber || $0 == "-" || $0 == "_" }
        }
    }

    static func load() -> InstalledApps {
        let fm = FileManager.default
        let home = fm.homeDirectoryForCurrentUser
        var ids = Set<String>()
        var names = Set<String>()

        func visit(_ dir: URL, depth: Int) {
            guard let children = try? fm.contentsOfDirectory(at: dir, includingPropertiesForKeys: [.isDirectoryKey],
                                                             options: [.skipsHiddenFiles]) else { return }
            for url in children {
                if url.pathExtension == "app" {
                    names.insert(normalize(url.deletingPathExtension().lastPathComponent))
                    if let bundle = Bundle(url: url) {
                        if let id = bundle.bundleIdentifier { ids.insert(id.lowercased()) }
                        if let n = bundle.object(forInfoDictionaryKey: "CFBundleName") as? String {
                            names.insert(normalize(n))
                        }
                    }
                } else if depth > 0, (try? url.resourceValues(forKeys: [.isDirectoryKey]))?.isDirectory == true {
                    visit(url, depth: depth - 1)
                }
            }
        }

        let roots = ["/Applications", "/System/Applications", home.appendingPathComponent("Applications").path]
        for root in roots { visit(URL(fileURLWithPath: root), depth: 2) }

        let running = NSWorkspace.shared.runningApplications
        let runningIDs = Set(running.compactMap { $0.bundleIdentifier?.lowercased() })
        let runningNames = Set(running.compactMap { $0.localizedName.map(normalize) })
        ids.formUnion(runningIDs)
        names.formUnion(runningNames)

        var bins = Set<String>()
        for dir in ["/opt/homebrew/bin", "/usr/local/bin", home.appendingPathComponent(".local/bin").path,
                    home.appendingPathComponent(".bun/bin").path, home.appendingPathComponent(".npm-global/bin").path] {
            if let list = try? fm.contentsOfDirectory(atPath: dir) {
                bins.formUnion(list.map { $0.lowercased() })
            }
        }
        return InstalledApps(bundleIDs: ids, names: names, runningIDs: runningIDs,
                             runningNames: runningNames, binaries: bins)
    }

    /// `key` is an app name ("Cursor"), a bundle id ("com.todesktop.x") or a command line tool ("bin:ollama").
    func has(_ key: String) -> Bool {
        if key.hasPrefix("bin:") { return binaries.contains(String(key.dropFirst(4)).lowercased()) }
        if Self.looksLikeBundleID(key) { return hasBundleID(key) }
        return names.contains(Self.normalize(key))
    }

    func hasBundleID(_ id: String) -> Bool {
        Self.matches(id.lowercased(), in: bundleIDs)
    }

    func isRunning(_ key: String) -> Bool {
        if key.hasPrefix("bin:") { return false }
        if Self.looksLikeBundleID(key) { return Self.matches(key.lowercased(), in: runningIDs) }
        return runningNames.contains(Self.normalize(key))
    }

    private static func matches(_ id: String, in set: Set<String>) -> Bool {
        if set.contains(id) { return true }
        for known in set where id.hasPrefix(known + ".") || known.hasPrefix(id + ".") {
            return true
        }
        return false
    }
}
