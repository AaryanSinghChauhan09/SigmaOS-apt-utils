# Changelog

## Unreleased

### Added

- ship changelog.Debian.gz in .deb payload (2026-12-20, `f8e5bcc`)
- add .deb packaging for the SigmaOS Debian overlay (2026-12-20, `7e99ebb`)
- real apt-utils CLI — pinning preferences query (2026-12-04, `11bf020`)

### Fixed

- strip ELF payload and repair changelog test (2026-12-20, `67a5b02`)
- reference common-licenses/GPL-3 in copyright (2026-12-20, `c85488d`)
- enforce forbid(unsafe_code) in bin, add SPDX, replace dummy test with AAA tests (2026-12-19, `a423447`)
- --help prints usage to stdout and exits 0 (2026-12-14, `d97aaf8`)

### Changed

- Refresh AI-AGENT-STATUS.md (2026-12-09, `f569492`)
- Model real apt pin semantics: Pin targets, candidate priority (2026-12-09, `a73e17f`)
- Remove wiki staging files (docs live in GitHub Wiki) (2026-11-21, `43fac68`)
