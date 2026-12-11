import AppKit
import Foundation

struct Release: Equatable {
    let version: String
    let page: URL
}

/// Looks for a newer version in the repository's GitHub releases and suggests downloading it.
/// It never downloads or installs anything: the button opens the release page in the browser.
@MainActor
final class Updater: ObservableObject {
    static let shared = Updater()

    enum State: Equatable { case idle, checking, upToDate, available, failed }

    @Published private(set) var state: State = .idle
    @Published private(set) var availableRelease: Release?
    @Published private(set) var lastCheck: Date?

    private var timer: Timer?
    private let session = URLSession(configuration: .ephemeral)

    static let currentVersion =
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0.0.0"

    private init() {}

    func start() {
        Task { await checkIfEnabled() }
        timer = Timer.scheduledTimer(withTimeInterval: 6 * 3600, repeats: true) { _ in
            Task { @MainActor in await Updater.shared.checkIfEnabled() }
        }
    }

    private func checkIfEnabled() async {
        guard SettingsStore.shared.checkForUpdates else { return }
        await check()
    }

    func check() async {
        guard state != .checking else { return }
        state = .checking
        defer { lastCheck = Date() }
        do {
            let release = try await fetchLatest()
            guard let current = UpdateVerifier.version(fromTag: Self.currentVersion),
                  let latest = UpdateVerifier.version(fromTag: release.version),
                  UpdateVerifier.isNewer(latest, than: current) else {
                availableRelease = nil
                state = .upToDate
                return
            }
            availableRelease = release
            state = .available
        } catch {
            state = .failed
        }
    }

    func openReleasePage() {
        guard let page = availableRelease?.page, UpdateVerifier.isTrustedReleasePage(page) else { return }
        NSWorkspace.shared.open(page)
    }

    private struct GitHubRelease: Decodable {
        let tagName: String
        let htmlUrl: URL
        let draft: Bool
        let prerelease: Bool
    }

    private enum FeedError: Error { case unusable }

    private func fetchLatest() async throws -> Release {
        var request = URLRequest(url: UpdateVerifier.feedURL, timeoutInterval: 20)
        request.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        request.setValue("AllClean/\(Self.currentVersion)", forHTTPHeaderField: "User-Agent")
        let (data, response) = try await session.data(for: request)
        guard let http = response as? HTTPURLResponse, http.statusCode == 200,
              http.url?.host == UpdateVerifier.feedURL.host, data.count <= UpdateVerifier.maxFeedBytes else {
            throw FeedError.unusable
        }
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        let info = try decoder.decode(GitHubRelease.self, from: data)
        guard !info.draft, !info.prerelease,
              let numbers = UpdateVerifier.version(fromTag: info.tagName),
              UpdateVerifier.isTrustedReleasePage(info.htmlUrl) else {
            throw FeedError.unusable
        }
        return Release(version: numbers.map(String.init).joined(separator: "."), page: info.htmlUrl)
    }
}
