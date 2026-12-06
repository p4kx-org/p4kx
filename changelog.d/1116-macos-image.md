### Fixed

- Both macOS test hosts verify the signed disk image on fresh runners. Release
  assembly requires their checksums to match the distributed image. Standalone
  builds still verify locally. Temporary access failures report visible open
  handles for the affected file.
