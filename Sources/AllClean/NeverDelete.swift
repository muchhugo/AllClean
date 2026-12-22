import Foundation

/// Checks paths against the "never delete" rules the way the engine does, so a rule added in
/// Settings or with the shield button takes effect on the lists at once, not at the next scan.
/// The engine still checks every path again before anything is removed; this only keeps the
/// screens honest in the meantime.
enum NeverDelete {
    /// True when a rule protects `path`, a folder above it, or something inside it, like the
    /// engine's `Exclusions::is_excluded`. Case and Unicode form don't matter, as on the engine.
    static func protects(_ rules: [ExclusionRule], _ path: String) -> Bool {
        let folded = fold(path)
        let name = fold((path as NSString).lastPathComponent)
        return rules.contains { rule in
            let value = rule.value.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !value.isEmpty else { return false }
            switch rule.kind {
            case .path:
                let protected = fold(Fmt.expand(value).path)
                return isSameOrInside(folded, protected) || isSameOrInside(protected, folded)
            case .pattern:
                return fnmatch(fold(value), name, 0) == 0
            }
        }
    }

    /// The rules in `new` that `old` didn't have, by kind and value. A note that changed language
    /// is not a new rule.
    static func added(from old: [ExclusionRule], to new: [ExclusionRule]) -> [ExclusionRule] {
        new.filter { rule in !old.contains { $0.kind == rule.kind && $0.value == rule.value } }
    }

    /// Takes what newly added rules protect off every list on screen: cleanup items and worktrees
    /// leave their lists, and large files, copies and places on the disk map show as protected,
    /// as the engine lists them. The apps are measured again, and the Dock badge follows.
    @MainActor
    static func apply(_ rules: [ExclusionRule]) {
        guard !rules.isEmpty else { return }
        let model = AppModel.shared
        let tools = ToolsModel.shared
        model.dropProtected(by: rules)
        tools.markProtected(by: rules)
        DuplicatesModel.shared.markProtected(by: rules)
        DiskMapModel.shared.markProtected(by: rules)
        BranchesModel.shared.dropProtected(by: rules)
        if !model.isBusy && tools.appsPhase == .loaded {
            tools.loadAppsQuietly(cancel: Engine.ToolCancel())
        }
        model.updateDockBadge()
    }

    /// Lower case in one Unicode form, like the engine's `fold`.
    private static func fold(_ text: String) -> String {
        text.precomposedStringWithCanonicalMapping.lowercased()
    }

    private static func isSameOrInside(_ path: String, _ folder: String) -> Bool {
        path == folder || path.hasPrefix(folder.hasSuffix("/") ? folder : folder + "/")
    }
}
