import Foundation

public enum UpdateChecker {
    public static let repoSlug = "jblee58/tetherkitrustarm"
    public static let latestReleaseAPIURL = URL(string: "https://api.github.com/repos/\(repoSlug)/releases/latest")!
    public static let releasesPageURL = URL(string: "https://github.com/\(repoSlug)/releases")!

    private struct GitHubReleaseDTO: Decodable {
        let tagName: String
        let name: String?
        let body: String?
        let htmlUrl: String
        let publishedAt: String?

        enum CodingKeys: String, CodingKey {
            case tagName = "tag_name"
            case name
            case body
            case htmlUrl = "html_url"
            case publishedAt = "published_at"
        }
    }

    /// Queries GitHub public Releases API (`releases/latest`) with a strict 4s timeout.
    /// Read-only: never downloads or replaces binaries silently (Gatekeeper-safe).
    public static func checkLatest(currentVersion: String, timeoutSeconds: TimeInterval = 4.0) async -> UpdateCheckState {
        var req = URLRequest(url: latestReleaseAPIURL)
        req.timeoutInterval = timeoutSeconds
        req.cachePolicy = .reloadIgnoringLocalCacheData
        req.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        req.setValue("TetherKitRustARM/\(currentVersion)", forHTTPHeaderField: "User-Agent")

        let cfg = URLSessionConfiguration.ephemeral
        cfg.timeoutIntervalForRequest = timeoutSeconds
        cfg.timeoutIntervalForResource = timeoutSeconds
        let session = URLSession(configuration: cfg)

        do {
            let (data, response) = try await session.data(for: req)
            guard let http = response as? HTTPURLResponse else {
                return .failed("Réponse réseau invalide.")
            }
            if http.statusCode == 404 {
                return .noReleasePublished
            }
            guard (200...299).contains(http.statusCode) else {
                return .failed("GitHub API HTTP \(http.statusCode)")
            }
            let dto = try JSONDecoder().decode(GitHubReleaseDTO.self, from: data)
            let url = URL(string: dto.htmlUrl) ?? releasesPageURL
            let info = GitHubReleaseInfo(
                tagName: dto.tagName,
                name: dto.name ?? dto.tagName,
                body: (dto.body ?? "").trimmingCharacters(in: .whitespacesAndNewlines),
                htmlURL: url,
                publishedAt: dto.publishedAt
            )
            if isRemoteNewer(remote: dto.tagName, current: currentVersion) {
                return .updateAvailable(info)
            } else {
                return .upToDate(current: currentVersion, latest: dto.tagName)
            }
        } catch {
            return .failed(error.localizedDescription)
        }
    }

    public static func isRemoteNewer(remote: String, current: String) -> Bool {
        let r = parseSemver(remote)
        let c = parseSemver(current)
        for i in 0..<3 {
            if r[i] != c[i] { return r[i] > c[i] }
        }
        return false
    }

    private static func parseSemver(_ raw: String) -> [Int] {
        let cleaned = raw
            .trimmingCharacters(in: .whitespacesAndNewlines)
            .lowercased()
            .drop(while: { $0 == "v" })
            .split(separator: "-").first.map(String.init) ?? ""
        let parts = cleaned.split(separator: ".").compactMap { Int($0) }
        return [
            parts.count > 0 ? parts[0] : 0,
            parts.count > 1 ? parts[1] : 0,
            parts.count > 2 ? parts[2] : 0,
        ]
    }
}
