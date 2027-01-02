#!/usr/bin/env bash
# Writes THIRD-PARTY-LICENSES: the licences of the crates linked into the
# kloggr app (not build or dev dependencies), with their texts, for the
# packages to ship next to LICENSE. Fails when a crate's licence can't be
# read or isn't in about.toml's accepted list (CI runs it on each PR).
#
# Needs cargo-about (MIT OR Apache-2.0, a build tool only):
#   cargo install --locked --features cli cargo-about --version 0.9.3
#
# Usage: scripts/third-party-licenses.sh [OUTPUT] [TARGET...]
#   OUTPUT defaults to target/THIRD-PARTY-LICENSES, TARGET to the host's
#   (the macOS package passes both of its targets).
set -euo pipefail

cd "$(dirname "$0")/.."

out=${1:-target/THIRD-PARTY-LICENSES}
shift || true
targets=("$@")
if [[ ${#targets[@]} == 0 ]]; then
    targets=("$(rustc -vV | sed -n 's/^host: //p')")
fi
args=()
for t in "${targets[@]}"; do args+=(--target "$t"); done

command -v cargo-about >/dev/null || {
    echo "cargo-about not found: cargo install --locked --features cli cargo-about --version 0.9.3" >&2
    exit 1
}
mkdir -p "$(dirname "$out")"
# The default threshold (0.8), not deny.toml's 0.9: it only decides which
# licence files' texts are reproduced, and at 0.9 some files with their own
# copyright lines (ring's ISC notices) would be left out.
cargo about generate --locked --fail -m crates/kloggr-app/Cargo.toml "${args[@]}" \
    about.hbs -o "$out"
echo "wrote $out"
