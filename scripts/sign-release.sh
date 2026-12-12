#!/usr/bin/env bash
# Signs files with the project's minisign key and checks each signature against the
# public key published in README.md.
#
# Usage: scripts/sign-release.sh <list-file> [label]
#   Run it from the directory that holds the files. <list-file> names one file per line.
#   Writes <file>.minisig2 next to each file and prints the signature names, one per line,
#   to standard output.
#
# Environment:
#   MINISIGN_SECRET_KEY  the whole secret key file (both lines). Required.
#   MINISIGN_PASSWORD    the key's password; empty for a key made with -W.
#
# Exit codes: 0 signed, 3 no secret key set, anything else is a failure.
set -euo pipefail

readonly MINISIGN_VERSION="2.0.1"
# SHA-256 of minisign-2.0.1-linux.tar.gz from github.com/jedisct1/minisign/releases.
# It was checked against the author's Ed25519 release key
# RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3, which the project's README lists.
readonly MINISIGN_SHA256="a6e6f0eb5affcd13b730fcd04acc0537c9260ef03eee0b510af2c35255c4273d"

list_file="${1:?usage: sign-release.sh <list-file> [label]}"
label="${2:-AllClean}"
repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

if [ -z "${MINISIGN_SECRET_KEY:-}" ]; then
  echo "MINISIGN_SECRET_KEY is not set." >&2
  exit 3
fi

work="$(mktemp -d "${RUNNER_TEMP:-/tmp}/minisign.XXXXXX")"
chmod 700 "$work"
trap 'rm -rf "$work"' EXIT

install_minisign() {
  local tarball="$work/minisign.tar.gz"
  curl -fsSL --retry 3 -o "$tarball" \
    "https://github.com/jedisct1/minisign/releases/download/$MINISIGN_VERSION/minisign-$MINISIGN_VERSION-linux.tar.gz"
  echo "$MINISIGN_SHA256  $tarball" | sha256sum -c --quiet - >&2
  tar -xzf "$tarball" -C "$work" minisign-linux/x86_64/minisign 2>/dev/null
  minisign="$work/minisign-linux/x86_64/minisign"
  chmod 755 "$minisign"
}

# The key people check against: the one after -P in README.md's verify command.
readme_public_key() {
  grep -oE -- '-P U0[A-Za-z0-9+/=]+' "$repo_root/README.md" | head -n 1 | cut -c4-
}

install_minisign
expected_key="$(readme_public_key)"
[ -n "$expected_key" ] || { echo "README.md has no minisign public key after -P." >&2; exit 1; }

umask 077
key="$work/allclean.key"
printf '%s\n' "$MINISIGN_SECRET_KEY" > "$key"
unset MINISIGN_SECRET_KEY

# minisign reads the password from standard input. A here-string, not a pipe, so an
# unread password (a key made with -W) can't end the script with a broken pipe.
password="${MINISIGN_PASSWORD:-}"
unset MINISIGN_PASSWORD

"$minisign" -R -s "$key" -p "$work/allclean.pub" <<<"$password" >/dev/null
actual_key="$(tail -n 1 "$work/allclean.pub")"
if [ "$actual_key" != "$expected_key" ]; then
  echo "The secret key does not match the public key in README.md." >&2
  echo "Secret key's public key: $actual_key" >&2
  exit 1
fi

while IFS= read -r file; do
  [ -n "$file" ] || continue
  "$minisign" -S -s "$key" -m "$file" -x "$file.minisig2" \
    -t "$label: $file" <<<"$password" >/dev/null
  "$minisign" -V -q -P "$expected_key" -m "$file" -x "$file.minisig2" </dev/null
  echo "signed $file" >&2
  echo "$file.minisig2"
done < "$list_file"
