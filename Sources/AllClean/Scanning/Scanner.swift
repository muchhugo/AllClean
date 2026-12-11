import Foundation

/// Walks the disk and lists things the person may want to delete.
/// It only reads. Nothing here moves or deletes a file.
final class Scanner {
    private let options: ScanOptions
    private let apps: InstalledApps
    private let fm = FileManager.default
    private let home: URL
    private let progress: (String) -> Void
    private let minSize: Int64 = 1_000_000
    private let now = Date()

    private var claimed = Set<String>()
    private var items: [FoundItem] = []

    init(options: ScanOptions, progress: @escaping (String) -> Void) {
        self.options = options
        self.progress = progress
        self.home = FileManager.default.homeDirectoryForCurrentUser
        self.apps = InstalledApps.load()
    }

    func run() -> [FoundItem] {
        scanCatalog()
        scanDeveloperFolders()
        scanOrphans()
        scanSystemJunk()
        scanDownloads()
        return dedupe(items).sorted { $0.size > $1.size }
    }

    /// Full Disk Access is needed for Safari, Mail and app containers.
    static func hasFullDiskAccess() -> Bool {
        let home = FileManager.default.homeDirectoryForCurrentUser
        let probe = home.appendingPathComponent("Library/Safari").path
        return (try? FileManager.default.contentsOfDirectory(atPath: probe)) != nil
    }

    // MARK: - Helpers

    private func url(_ path: String) -> URL { Fmt.expand(path) }

    private func days(since date: Date?) -> Int {
        guard let date else { return 9999 }
        return max(0, Int(now.timeIntervalSince(date) / 86_400))
    }

    /// Total size on disk and the newest change inside.
    private func measure(_ target: URL) -> (Int64, Date?) {
        let keys: Set<URLResourceKey> = [.isRegularFileKey, .isDirectoryKey, .totalFileAllocatedSizeKey,
                                         .fileAllocatedSizeKey, .contentModificationDateKey]
        guard let top = try? target.resourceValues(forKeys: keys) else { return (0, nil) }
        if top.isDirectory != true {
            return (Int64(top.totalFileAllocatedSize ?? top.fileAllocatedSize ?? 0), top.contentModificationDate)
        }
        var total: Int64 = 0
        var newest = top.contentModificationDate
        guard let walker = fm.enumerator(at: target, includingPropertiesForKeys: Array(keys), options: [],
                                         errorHandler: { _, _ in true }) else { return (0, newest) }
        for case let file as URL in walker {
            guard let v = try? file.resourceValues(forKeys: keys) else { continue }
            if v.isRegularFile == true {
                total += Int64(v.totalFileAllocatedSize ?? v.fileAllocatedSize ?? 0)
            }
            if let d = v.contentModificationDate, newest == nil || d > newest! { newest = d }
        }
        return (total, newest)
    }

    private func overlapsClaimed(_ path: String) -> Bool {
        claimed.contains { $0 == path || $0.hasPrefix(path + "/") || path.hasPrefix($0 + "/") }
    }

    private func add(_ target: URL,
                     name: String,
                     category: CleanCategory,
                     isCache: Bool,
                     appGone: Bool = false,
                     customTag: String? = nil,
                     minDays: Int = 0,
                     preselect: Bool? = nil,
                     gitRepo: URL? = nil) {
        let target = target.standardizedFileURL
        let key = target.path
        guard !overlapsClaimed(key), !options.isExcluded(target), fm.fileExists(atPath: key) else { return }
        claimed.insert(key)
        progress(Fmt.tildePath(key))

        let (size, newest) = measure(target)
        guard size >= minSize else { return }
        let age = days(since: newest)
        if age < minDays { return }
        // Recent changes are left alone, except caches the app recreates anyway.
        if !isCache, !appGone, options.skipRecentDays > 0, age < options.skipRecentDays { return }

        let tag: String
        let kind: TagKind
        if appGone {
            tag = tr("App removido", "App removed"); kind = .gone
        } else if let customTag {
            tag = customTag; kind = age >= 90 ? .old : .info
        } else if isCache {
            tag = "Cache"; kind = .cache
        } else if age >= 30 {
            tag = Fmt.age(days: age); kind = .old
        } else {
            tag = tr("Em uso", "In use"); kind = .info
        }

        items.append(FoundItem(url: target,
                               name: name,
                               category: category,
                               size: size,
                               lastModified: newest,
                               tag: tag,
                               tagKind: kind,
                               isSafeCache: isCache,
                               preselect: preselect ?? (isCache || appGone || age >= 90),
                               gitRepo: gitRepo))
    }

    private func children(of dir: URL) -> [URL] {
        (try? fm.contentsOfDirectory(at: dir, includingPropertiesForKeys: [.isDirectoryKey, .isSymbolicLinkKey],
                                     options: [])) ?? []
    }

    private func isDirectory(_ u: URL) -> Bool {
        let v = try? u.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey])
        return v?.isDirectory == true && v?.isSymbolicLink != true
    }

    private func friendlyName(forBundleID id: String) -> String {
        let parts = id.split(separator: ".")
        return parts.count >= 2 ? String(parts[parts.count - 1]) : id
    }

    // MARK: - Known places

    private func scanCatalog() {
        for loc in Catalog.locations {
            let target = url(loc.path)
            guard fm.fileExists(atPath: target.path) else { continue }
            if options.skipRunningApps, loc.isCache, loc.apps.contains(where: { apps.isRunning($0) }) {
                claimed.insert(target.path)
                continue
            }
            let gone = !loc.apps.isEmpty && !loc.apps.contains { apps.has($0) }
            add(target, name: loc.name, category: loc.category, isCache: loc.isCache, appGone: gone)
        }
    }

    // MARK: - Apps that are gone

    private func scanOrphans() {
        let places: [(String, String, Bool)] = [
            ("~/Library/Application Support", tr("dados", "data"), false),
            ("~/Library/Containers", tr("contêiner", "container"), false),
            ("~/Library/Caches", "cache", true),
            ("~/Library/Saved Application State", tr("estado salvo", "saved state"), true),
            ("~/Library/HTTPStorages", tr("dados de rede", "network data"), true),
            ("~/Library/WebKit", "WebKit", true),
            ("~/Library/Logs", "logs", true),
        ]
        // Reading other apps' containers without Full Disk Access makes macOS ask again and again.
        let canReadContainers = Scanner.hasFullDiskAccess()
        for (path, label, safe) in places {
            if path.hasSuffix("Containers") && !canReadContainers { continue }
            for child in children(of: url(path)) {
                var base = child.lastPathComponent
                if base.hasSuffix(".savedState") { base = String(base.dropLast(".savedState".count)) }
                let lower = base.lowercased()
                if lower.hasPrefix("com.apple.") || lower.hasPrefix("group.") || lower.hasPrefix(".") { continue }

                var gone = false
                if InstalledApps.looksLikeBundleID(base) {
                    gone = !apps.hasBundleID(base)
                } else if path.hasSuffix("Application Support"), let owners = Catalog.appSupportOwners[base] {
                    gone = !owners.contains { apps.has($0) }
                }
                guard gone else { continue }
                let display = InstalledApps.looksLikeBundleID(base) ? friendlyName(forBundleID: base) : base
                add(child, name: "\(display) (\(label))", category: .orphans, isCache: safe, appGone: true,
                    preselect: safe)
            }
        }
    }

    // MARK: - System junk

    private func scanSystemJunk() {
        for child in children(of: url("~/Library/Caches")) {
            let name = child.lastPathComponent
            if name.hasPrefix(".") || name.lowercased().hasPrefix("com.apple.") { continue }
            if options.skipRunningApps, InstalledApps.looksLikeBundleID(name), apps.isRunning(name) { continue }
            let display = InstalledApps.looksLikeBundleID(name) ? friendlyName(forBundleID: name) : name
            add(child, name: tr("Cache: ", "Cache: ") + display, category: .system, isCache: true)
        }
        for child in children(of: url("~/Library/Logs")) {
            let name = child.lastPathComponent
            if name.hasPrefix(".") { continue }
            add(child, name: "Logs: " + name, category: .system, isCache: true, customTag: "Logs")
        }
        // The per-user temporary folder ($TMPDIR). Only things untouched for 3+ days.
        for child in children(of: fm.temporaryDirectory) {
            let name = child.lastPathComponent
            if name.hasPrefix(".") || name.hasPrefix("com.apple") { continue }
            add(child, name: tr("Temporário: ", "Temporary: ") + name, category: .system, isCache: true,
                customTag: tr("Temporário", "Temporary"), minDays: 3)
        }
    }

    // MARK: - Developer folders

    private func scanDeveloperFolders() {
        var roots: [URL] = []
        for raw in options.devRoots {
            let u = url(raw)
            if isDirectory(u), !roots.contains(u) { roots.append(u) }
        }
        var repos: [URL] = []
        var nodeModules: [URL] = []
        for root in roots {
            progress(Fmt.tildePath(root.path))
            walk(root, depth: 4, repos: &repos, nodeModules: &nodeModules)
        }

        if Git.isAvailable {
            for repo in repos {
                for wt in Git.worktrees(of: repo) where !wt.isMain {
                    guard !wt.isPrunable, fm.fileExists(atPath: wt.path.path) else { continue }
                    if options.skipDirtyWorktrees, Git.hasUncommittedChanges(wt.path) {
                        claimed.insert(wt.path.path)
                        continue
                    }
                    let branch = wt.branch.map { " · \($0)" } ?? ""
                    add(wt.path, name: "Worktree \(wt.path.lastPathComponent)\(branch) (\(repo.lastPathComponent))",
                        category: .developer, isCache: false, gitRepo: repo)
                }
            }
        }

        for nm in nodeModules {
            let project = nm.deletingLastPathComponent().lastPathComponent
            add(nm, name: "node_modules · \(project)", category: .developer, isCache: false, minDays: 60)
        }
    }

    private func walk(_ dir: URL, depth: Int, repos: inout [URL], nodeModules: inout [URL]) {
        if options.isInsideExcluded(dir) { return }
        let list = children(of: dir)
        if list.contains(where: { $0.lastPathComponent == ".git" && isDirectory($0) }) {
            repos.append(dir)
        }
        for child in list where isDirectory(child) {
            let name = child.lastPathComponent
            if name == "node_modules" {
                nodeModules.append(child)
                continue
            }
            if name.hasPrefix(".") && name != ".claude" && name != ".worktrees" { continue }
            if name == "Library" || name.hasSuffix(".app") { continue }
            if depth > 0 { walk(child, depth: depth - 1, repos: &repos, nodeModules: &nodeModules) }
        }
    }

    // MARK: - Downloads

    private func scanDownloads() {
        let installers: Set<String> = ["dmg", "pkg", "mpkg", "iso", "xip"]
        for child in children(of: url("~/Downloads")) {
            let name = child.lastPathComponent
            if name.hasPrefix(".") { continue }
            if installers.contains(child.pathExtension.lowercased()) {
                add(child, name: name, category: .oldFiles, isCache: false,
                    customTag: tr("Instalador antigo", "Old installer"), minDays: 14, preselect: true)
            } else {
                let (size, _) = quickSize(child)
                guard size >= 100_000_000 else { continue }
                add(child, name: name, category: .oldFiles, isCache: false, minDays: 180, preselect: false)
            }
        }
    }

    private func quickSize(_ u: URL) -> (Int64, Date?) {
        let v = try? u.resourceValues(forKeys: [.isDirectoryKey, .totalFileAllocatedSizeKey])
        if v?.isDirectory == true { return measure(u) }
        return (Int64(v?.totalFileAllocatedSize ?? 0), nil)
    }

    // MARK: - Clean up the list

    /// If both a folder and something inside it were found, keep only the folder.
    private func dedupe(_ list: [FoundItem]) -> [FoundItem] {
        let sorted = list.sorted { $0.url.path < $1.url.path }
        var kept: [FoundItem] = []
        for item in sorted {
            if let last = kept.last, item.url.path.hasPrefix(last.url.path + "/") { continue }
            kept.append(item)
        }
        return kept
    }
}
