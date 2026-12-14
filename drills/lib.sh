# shellcheck shell=sh
# The sandbox and helpers for the shell drill: a throwaway home, the
# real binary, and numbered self-checking steps.
#
# A drill never touches the real home, real preferences, real services,
# or real package managers. Every spawned process has a deadline.

set -eu

: "${NIWA_BIN:?NIWA_BIN must point at the built niwa binary}"

# The host's environment never reaches a drill. Everything outside
# this allowlist is dropped, so no stray variable (ZDOTDIR, GIT_*,
# XDG_*, HOMEBREW_*) can point a tool at the real machine.
for var in $(env | sed -n 's/^\([A-Za-z_][A-Za-z0-9_]*\)=.*/\1/p'); do
    case "$var" in
    HOME | PATH | PWD | TERM | LANG | TMPDIR | SHLVL | _ | NIWA_BIN | LLVM_PROFILE_FILE) ;;
    *) unset "$var" 2>/dev/null || true ;;
    esac
done

SANDBOX="$(mktemp -d)"
export HOME="$SANDBOX/home"
mkdir -p "$HOME"

# An instrumented binary without a profile path drops default_*.profraw
# into the working directory; aim strays at the sandbox instead.
export LLVM_PROFILE_FILE="${LLVM_PROFILE_FILE:-$SANDBOX/%p-%m.profraw}"

# Managed preferences resolve into the sandbox too; the real
# machine's configuration profiles must never shape a drill.
export NIWA_MANAGED_PREFS="$SANDBOX/managed"
mkdir -p "$NIWA_MANAGED_PREFS"

# Homebrew resolves into the sandbox; the real Cellar must never
# answer a drill's survey.
export HOMEBREW_PREFIX="$SANDBOX/brew"
mkdir -p "$HOMEBREW_PREFIX/Cellar" "$HOMEBREW_PREFIX/Caskroom"

# Stubs for the tools that end a process or reach launchd, the window
# server, the keychain, the network, or the machine's name and hardware
# id. A call to one of these never reaches the real tool, except git,
# which passes local work through and refuses a remote clone. Every
# other tool is the real one, `defaults` among them: the drill's
# config declares only files, and its niwa reaches none of them that
# change the machine.
STUBS="$SANDBOX/stubs"
mkdir -p "$STUBS"
for tool in killall launchctl osascript ioreg; do
    printf '#!/bin/sh\necho "%s $*" >>"%s/system.log"\nexit 0\n' \
        "$tool" "$SANDBOX" >"$STUBS/$tool"
    chmod 755 "$STUBS/$tool"
done
# security answers "item not found"; the real keychain never hears
# from a drill.
printf '#!/bin/sh\necho "security $*" >>"%s/system.log"\nexit 44\n' \
    "$SANDBOX" >"$STUBS/security"
chmod 755 "$STUBS/security"
# curl fails fast: no drill reaches the network. git passes through to
# the real binary for local work but refuses remote clones the same
# way.
printf '#!/bin/sh\necho "curl $*" >>"%s/system.log"\nexit 22\n' \
    "$SANDBOX" >"$STUBS/curl"
chmod 755 "$STUBS/curl"
cat >"$STUBS/git" <<'GIT_STUB'
#!/bin/sh
if [ "$1" = "clone" ]; then
    for arg in "$@"; do
        case "$arg" in
        http://* | https://* | git@* | ssh://*)
            echo "drill git: remote clone refused: $arg" >&2
            exit 128
            ;;
        esac
    done
fi
exec /usr/bin/git "$@"
GIT_STUB
chmod 755 "$STUBS/git"
# scutil answers with a fixed name, so stamps and host files never
# carry the developer machine's real hostname.
printf '#!/bin/sh\necho "drillhost"\n' >"$STUBS/scutil"
chmod 755 "$STUBS/scutil"
export PATH="$STUBS:/usr/bin:/bin"

cleanup() { rm -rf "$SANDBOX"; }
trap cleanup EXIT

# niwa <args...>: run the binary against the sandbox with a hard
# deadline; the exit code lands in $STATUS without tripping set -e.
# The deadline is perl's alarm, because macOS ships no timeout tool.
# The drill that sources this file reads STATUS.
# shellcheck disable=SC2034
niwa() {
    STATUS=0
    /usr/bin/perl -e 'alarm shift; exec @ARGV or die "exec: $!"' 60 \
        "$NIWA_BIN" "$@" >"$SANDBOX/stdout" 2>"$SANDBOX/stderr" || STATUS=$?
}

# check <number> <description> <command...>: one numbered assertion.
check() {
    number="$1"; description="$2"; shift 2
    if "$@"; then
        echo "  ok $number · $description"
    else
        echo "  FAIL $number · $description" >&2
        echo "  --- stdout ---" >&2; cat "$SANDBOX/stdout" >&2 2>/dev/null || true
        echo "  --- stderr ---" >&2; cat "$SANDBOX/stderr" >&2 2>/dev/null || true
        exit 1
    fi
}

config() { mkdir -p "$HOME/.config/niwa"; }
