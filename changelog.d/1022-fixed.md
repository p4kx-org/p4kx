### Fixed

- Linux window, desktop, icon and Flatpak application identities use one reverse-DNS ID.
- A negative process scan inside Flatpak retains unknown status rather than claiming host
  process visibility.
- The Linux AppImage source bundle stages the pinned musl tarball from Alpine's official mirror
  and verifies it against the original recipe's checksum.
