# SHA256SUMS with each release

**klogg:** CI packages come without checksums or signatures (klogg issue #590).

**kloggr:** the release workflow adds a `SHA256SUMS` file covering every package. Packages are still not signed: signing needs a key kept as a repository secret and a decision on GPG or minisign, left for later.

**Why:** a checksum file costs one step and lets users check a download.

**Code:** `.github/workflows/release.yml` (Checksums).
