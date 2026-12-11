import Foundation

/// Rules for trusting what the release feed says. Kept free of UI and networking so each rule is easy to read.
enum UpdateVerifier {
    static let owner = "muchhugo"
    static let repository = "AllClean"
    static let feedURL = URL(string: "https://api.github.com/repos/\(owner)/\(repository)/releases/latest")!
    static let maxFeedBytes = 2_000_000

    /// Only a release page of this repository on github.com is ever opened.
    static func isTrustedReleasePage(_ url: URL) -> Bool {
        guard url.scheme == "https", url.host?.lowercased() == "github.com",
              url.user == nil, url.password == nil, url.port == nil, !url.path.contains("..") else { return false }
        return url.path.lowercased().hasPrefix("/\(owner)/\(repository)/releases/".lowercased())
    }

    /// "v1.2.3" or "1.2.3" to [1, 2, 3]. Anything else is not a release we suggest.
    static func version(fromTag tag: String) -> [Int]? {
        let text = tag.hasPrefix("v") ? String(tag.dropFirst()) : tag
        let parts = text.split(separator: ".", omittingEmptySubsequences: false)
        guard parts.count == 3 else { return nil }
        let numbers = parts.compactMap { part -> Int? in
            guard !part.isEmpty, part.count <= 6, part.allSatisfy({ $0.isASCII && $0.isNumber }) else { return nil }
            return Int(part)
        }
        return numbers.count == 3 ? numbers : nil
    }

    static func isNewer(_ candidate: [Int], than current: [Int]) -> Bool {
        candidate != current && !candidate.lexicographicallyPrecedes(current)
    }
}
