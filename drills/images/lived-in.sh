#!/bin/sh
# Build the lived-in drill image, inside the guest and nowhere else.
#
# Most real-world scenarios want a Mac somebody has already used: the
# Command Line Tools in place, a package manager, a few formulae. Only
# the two installer scenarios pay Apple's servers for that, and they
# pay it on the factory-new image instead.
#
# The image is built once, by hand:
#
#   tart clone ghcr.io/cirruslabs/macos-sequoia-vanilla@<digest> \
#       niwa-lived-in-sequoia
#   tart run niwa-lived-in-sequoia
#   # in the guest, over ssh or at the window:
#   sudo -v
#   sh lived-in.sh "$(drills doctor --stamp lived-in)"
#   # then shut the guest down from inside it
#
# The one argument is the stamp: the digest of this file and the digest
# of the base it was cloned from. drills/images.luau is what that stamp
# is compared against, and drills/runner/src/images.rs computes it.
#
# Nothing here is run by a gate. `make check` never builds an image.

set -eu

fail() {
	printf '✗ building the lived-in drill image\n' >&2
	printf '  %s\n' "$1" >&2
	printf '  %s\n' "$2" >&2
	printf '  nothing was changed on this machine\n' >&2
	exit 1
}

# This recipe installs a package manager, relaxes sudo and reads the
# login window's settings. All three would be damage on a person's own
# Mac, so it refuses to run anywhere but inside a guest.
[ "$(sysctl -n kern.hv_vmm_present 2>/dev/null || echo 0)" = "1" ] ||
	fail "this is not a virtual machine" \
		"run this inside the guest you cloned, never on the host"

[ "$#" -eq 1 ] && [ -n "$1" ] ||
	fail "the stamp was not given" \
		"run drills doctor --stamp lived-in on the host and pass what it printed"
STAMP="$1"

# Every elevation below is passwordless because the operator granted
# it for this session. Asking here would be a password prompt inside a
# script, which is the one thing a recipe must not have.
sudo -n true 2>/dev/null ||
	fail "this shell may not elevate without a password" \
		"run sudo -v in this guest, then run the recipe again"

# --- the Command Line Tools -----------------------------------------
#
# Homebrew needs them, and so does every config repository: git is in
# there. The wait is the person at the window on the first build.
if ! xcode-select -p >/dev/null 2>&1; then
	printf 'the Command Line Tools are needed first; macOS will ask\n'
	xcode-select --install >/dev/null 2>&1 || true
	waited=0
	until xcode-select -p >/dev/null 2>&1; do
		sleep 10
		waited=$((waited + 10))
		# One hour covers any real install. A dialog somebody
		# cancelled must not poll forever.
		[ "$waited" -ge 3600 ] &&
			fail "the Command Line Tools did not finish installing" \
				"finish the install in the guest, then run the recipe again"
	done
fi

# --- the package manager --------------------------------------------
if [ ! -x /opt/homebrew/bin/brew ]; then
	NONINTERACTIVE=1 /bin/bash -c \
		"$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)" ||
		fail "Homebrew did not install" \
			"read what its installer printed, then run the recipe again"
fi
eval "$(/opt/homebrew/bin/brew shellenv)"

# A few formulae, so `brew list` and `brew outdated` answer about a
# machine somebody has used rather than an empty prefix. They are
# small, they build nothing from source, and no scenario declares any
# of them: a scenario that did would be reading the image instead of
# its own config.
brew install jq ripgrep tree ||
	fail "the formulae did not install" \
		"read what brew printed, then run the recipe again"

# --- what the runner's setup is allowed to do -----------------------
#
# The setup phase of a scenario writes /etc/hosts, grants preference
# domains and renames the machine, and it does that with sudo. niwa
# itself has no elevation at this version and never runs any of this:
# the scenario that proves the negative grants nothing at all.
sudo tee /etc/sudoers.d/niwa-drill-setup >/dev/null <<'SUDOERS'
# The drill runner's setup phase, and nothing else. niwa has no
# elevation at this version; a scenario that needed one would be
# claiming something this version does not do.
admin ALL=(ALL) NOPASSWD: ALL
SUDOERS
sudo chmod 440 /etc/sudoers.d/niwa-drill-setup
sudo visudo -cf /etc/sudoers.d/niwa-drill-setup >/dev/null ||
	fail "the sudoers file this recipe wrote does not parse" \
		"remove /etc/sudoers.d/niwa-drill-setup in the guest, then run the recipe again"

# --- the login session ----------------------------------------------
#
# Some real-world scenarios rest on there being a live GUI session:
# launchctl print gui/501 answers only inside one. The vanilla image
# logs its admin in automatically, and this recipe changes nothing
# about that. It reads the setting instead, because an image that
# stopped logging in would take those scenarios down one boot later
# with no other sign.
defaults read /Library/Preferences/com.apple.loginwindow autoLoginUser >/dev/null 2>&1 ||
	fail "this image does not log a user in automatically" \
		"turn auto-login on for admin in the guest, then run the recipe again"

# --- what the build itself left -------------------------------------
#
# This recipe is run over a connection, and a connection leaves a key
# behind. A key baked into an image is a credential every clone of it
# would take, and every clone is a machine a scenario reaches. The
# runner puts a key of its own into each guest it boots, so the image
# needs none at all. known_hosts goes with it: it is a record of the
# machines this build talked to, and no clone's business.
rm -f "$HOME/.ssh/authorized_keys" "$HOME/.ssh/known_hosts"

# --- the stamp ------------------------------------------------------
#
# It goes last. A build that stopped half-way leaves no stamp, and an
# image with no stamp is one doctor refuses rather than one it trusts.
#
# Every byte of this file is in the stamp. Editing the recipe makes a
# different machine, so `drills doctor` refuses the image built by the
# recipe as it was until it is built again.
printf '%s' "$STAMP" | sudo tee /etc/niwa-drill-image >/dev/null
sudo chmod 444 /etc/niwa-drill-image

printf 'the lived-in image is built · shut the guest down, then it is ready\n'
