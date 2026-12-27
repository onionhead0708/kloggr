# Version check against GitHub releases

**klogg:** when "check for new versions" is on (the default), downloads a version file from klogg's site at most once every 7 days and announces a newer version with its changes.

**kloggr:**
- Same option (on by default, Options > General) and the same 7-day interval, saved in `version_check.toml`. A failed check also waits a week.
- Asks GitHub's API for the latest release of github.com/onionhead0708/kloggr, on a worker thread with a 20 s timeout. The request carries only a `kloggr/<version>` user agent.
- A newer version shows its version, the start of the release notes and "Open download page".
- HTTPS uses rustls with the system's certificate store (`rustls-platform-verifier`), not a bundled CA list.
- Debug builds read `KLOGGR_RELEASE_URL` to try the notice against another repository.

**Why:** GitHub releases are where the packages are published, so no separate version file is needed.

**Code:** `kloggr_core::version_check`, `crate::update_check`.
