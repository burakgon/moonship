import Foundation

public enum FileEditIssue: Error, LocalizedError, Sendable, Equatable {
    case notRegular, tooLarge, changed, permissions, unsupported
    public var errorDescription: String? {
        switch self {
        case .notRegular: String(localized: "Choose a regular file, not a link.")
        case .tooLarge: String(localized: "Editing is limited to 512 KB.")
        case .changed:
            String(localized: "The remote file has changed. Your draft is intact. Save a copy or reload the original.")
        case .permissions: String(localized: "Can’t preserve the file permissions. Save a copy instead.")
        case .unsupported: String(localized: "This SFTP server can’t replace a file atomically. Save a copy instead.")
        }
    }
}

public struct RemoteRevision: Sendable {
    public static let limit = 512 * 1024
    public let file: RemoteFile
    public let bytes: Data
    let account: SSHSession.Account
    public func matches(_ session: any FileSession) -> Bool { session.account == account }
}
