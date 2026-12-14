import Darwin
import Foundation
import MoonshipLink

/// A second Moonship process must never compete for the same QUIC
/// datagrams, including during a desktop update.
final class HostLease {
    private let fd: Int32
    private init(_ fd: Int32) { self.fd = fd }
    deinit { Darwin.close(fd) }

    static func acquire(store: HostStore) throws -> HostLease? {
        let path = store.home.appending(path: "listener.lock").path
        let fd = open(path, O_CREAT | O_RDWR | O_CLOEXEC | O_NOFOLLOW, 0o600)
        guard fd >= 0 else { throw LinkFailure.unavailable }
        guard flock(fd, LOCK_EX | LOCK_NB) == 0 else {
            let busy = errno == EWOULDBLOCK
            Darwin.close(fd)
            if busy { return nil }
            throw LinkFailure.unavailable
        }
        return HostLease(fd)
    }
}
