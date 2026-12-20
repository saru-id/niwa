#!/usr/bin/env bash
# One pass of niwa's day one on an Intel Mac.
#
# Usage: .github/scripts/intel-smoke.sh <directory>
#
# The universal binary is built on Apple silicon and never executed
# there: `lipo` says which machine each half is for and nothing runs
# the x86_64 one. This is where it runs. It is not a drill and not a
# scenario: the drill world answers for what niwa does, and what this
# answers for is that the x86_64 build works at all.
#
# So it is a raw script. It builds the release, packages it the way a
# release is packaged, serves it on the loopback, installs from that
# address the way a person does, applies a config, undoes it,
# uninstalls, and asserts that what was laid is gone. Every step goes
# into a transcript the job uploads, and the transcript names the
# architecture it was read on.
#
# It writes a real home: it installs niwa into $HOME/.local/bin, lays a
# config in $HOME/.config/niwa and applies it. So it runs only on a
# machine something attests can be thrown away, and the attestation
# here is the same two facts the drill runner's own marker reads. On
# anybody's Mac this refuses before it builds anything.
set -euo pipefail

# The four questions, for a machine this must not run on.
undisposable() {
	printf '✗ reading the machine this smoke would run on\n' >&2
	printf '  %s\n' "$1" >&2
	printf '  run this inside a GitHub-hosted macOS job, and nowhere else\n' >&2
	printf '  nothing was touched\n' >&2
	exit 1
}

[ "${RUNNER_ENVIRONMENT:-}" = "github-hosted" ] ||
	undisposable "RUNNER_ENVIRONMENT is \"${RUNNER_ENVIRONMENT:-unset}\", and a hosted runner sets it to \"github-hosted\""
# This one is what keeps the install out of a person's own home: the
# smoke writes into $HOME, and only one account's home may be written.
[ "${HOME:-}" = "/Users/runner" ] ||
	undisposable "the process home is ${HOME:-unset}, and a hosted macOS runner's is /Users/runner"
# The account itself, read from the account database rather than from
# the environment around it. RUNNER_ENVIRONMENT and HOME are exported
# and a laptop can set them; the account named runner and its home in
# the database are what such a laptop does not have. These are the same
# facts the drill runner's Rust marker reads.
[ "$(id -un)" = "runner" ] ||
	undisposable "the account this runs as is $(id -un), and a hosted runner's is runner"
[ "$(dscl . -read /Users/runner NFSHomeDirectory 2>/dev/null | awk '{ print $2 }')" = "/Users/runner" ] ||
	undisposable "the account database gives runner no home at /Users/runner, and a hosted runner's does"

work="${1:?name the directory this runs in}"
mkdir -p "$work"
work="$(cd "$work" && pwd)"

transcript="$work/transcript"
mkdir -p "$transcript"
journal="$transcript/journal.txt"

say() { printf '%s\n' "$*" | tee -a "$journal"; }
fail() {
	printf 'intel-smoke: %s\n' "$*" | tee -a "$journal" >&2
	exit 1
}

[ "$(uname -s)" = "Darwin" ] || fail "this is a macOS smoke and the machine is $(uname -s)"
# The whole point of the job. An arm64 runner would prove the thing
# that is already proved every day.
[ "$(uname -m)" = "x86_64" ] || fail "this proves the x86_64 build, and this machine is $(uname -m)"

say "machine · $(uname -m) · $(sw_vers -productVersion) ($(sw_vers -buildVersion))"

version="$(cargo metadata --no-deps --format-version 1 | jq -r '.packages[0].version')"
say "version · $version"

# The same script the release workflow runs. A smoke that packaged the
# binary its own way would be proving its own packaging. It is asked
# for one architecture: the arm64 half could be built here and never
# run, and running it is how that script proves what it built.
release="$work/release"
say "packaging the release"
sh .github/scripts/release-package.sh "$version" "$release" x86_64 >>"$journal" 2>&1

archive="$release/niwa-$version-macos-x86_64.tar.gz"
[ -f "$archive" ] || fail "the packaging left no $archive"

# Served on the loopback and nowhere else. A port on every interface
# would be a port on GitHub's network, which no part of this needs.
port=8117
say "serving the release on 127.0.0.1:$port"
(cd "$release" && python3 -m http.server "$port" --bind 127.0.0.1 >>"$journal" 2>&1) &
served=$!
trap 'kill "$served" 2>/dev/null || true' EXIT
# The server is a Python process starting, not a network round trip.
# Ten one-second knocks is far past it and ends a server that never
# came up.
knocked=0
until curl -fsS --max-time 5 "http://127.0.0.1:$port/niwa-$version-macos-x86_64.tar.gz.sha256" -o /dev/null; do
	knocked=$((knocked + 1))
	[ "$knocked" -lt 10 ] || fail "nothing answered on 127.0.0.1:$port"
	sleep 1
done

# The installer walks on when a config is in place and a terminal
# opens. This job has no terminal, so it lays the binary, wires PATH
# and prints the steps, which is the shape being proved here.
say "installing the way a person does"
NIWA_RELEASE_BASE="http://127.0.0.1:$port" NIWA_VERSION="$version" sh install.sh >>"$journal" 2>&1

niwa="$HOME/.local/bin/niwa"
[ -x "$niwa" ] || fail "the installer laid no binary at $niwa"

# The assertion the whole job exists for. A universal binary would
# report both; what is installed here must be the x86_64 half.
held="$(file "$niwa")"
say "binary · $held"
case "$held" in
*x86_64*) ;;
*) fail "the installed binary is not x86_64" ;;
esac
say "version · $("$niwa" --version)"

# A config small enough to read in one look, declaring one file inside
# the home and nothing else. What is being proved is that the verbs
# run on this machine, not what they can do.
config="$HOME/.config/niwa"
mkdir -p "$config"
cat >"$config/init.luau" <<'LUAU'
local niwa = require("@niwa")

niwa.file("~/.niwa-intel-smoke", { content = "the intel smoke wrote this\n" })
LUAU

say "applying"
"$niwa" apply --yes >>"$journal" 2>&1
[ -f "$HOME/.niwa-intel-smoke" ] || fail "the apply laid no ~/.niwa-intel-smoke"

say "doctor"
"$niwa" doctor >>"$journal" 2>&1

say "undoing"
"$niwa" undo --yes >>"$journal" 2>&1
[ ! -e "$HOME/.niwa-intel-smoke" ] || fail "the undo left ~/.niwa-intel-smoke standing"

say "uninstalling"
# Uninstall takes only --purge and asks for no confirmation, so it
# runs bare: a --yes it does not know would exit 2 under set -e and
# kill the job on its last real step.
"$niwa" uninstall >>"$journal" 2>&1
[ ! -e "$niwa" ] || fail "the uninstall left the binary standing"
[ ! -e "$HOME/.local/share/niwa" ] || fail "the uninstall left ~/.local/share/niwa standing"

say "the x86_64 build installs, applies, undoes and uninstalls"
