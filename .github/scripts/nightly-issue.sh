#!/usr/bin/env bash
# File what a nightly found red, once per scenario and machine.
#
# Every job of a nightly writes one ledger line per case, in both
# worlds, green or red. This reads them, joins the two worlds by
# scenario id, and files what is red. A night where nothing is red
# exits 0 and says nothing: a green nightly is not news.
#
# Filing is idempotent. An open issue for the same scenario and the
# same machine gets a comment, so five red nights are one issue with
# five comments rather than five issues nobody closes.
#
# It is never run by hand against a person's own machine: a local red
# is printed by the drills and read there. Without a token and a run to
# name, this refuses.
set -euo pipefail

night="${1:-}"

if [ -z "$night" ] || [ ! -d "$night" ]; then
	printf '✗ reading what the nightly left\n' >&2
	printf '  %s\n' "this takes the directory the run's artifacts were downloaded into, and \"$night\" is not one" >&2
	printf '  run it as .github/scripts/nightly-issue.sh <directory>\n' >&2
	printf '  nothing was touched\n' >&2
	exit 1
fi

unrun() {
	printf '✗ filing what the nightly found\n' >&2
	printf '  %s\n' "$1" >&2
	printf '  %s\n' "this runs inside the nightly workflow, where the job holds a token and a run to name" >&2
	printf '  nothing was filed\n' >&2
	exit 1
}

[ -n "${GH_TOKEN:-}" ] || unrun "GH_TOKEN is not set, and filing an issue needs one"
[ -n "${GITHUB_RUN_ID:-}" ] || unrun "GITHUB_RUN_ID is not set, and the report links the run it read"
[ -n "${GITHUB_REPOSITORY:-}" ] || unrun "GITHUB_REPOSITORY is not set, and the issue is filed on it"

server="${GITHUB_SERVER_URL:-https://github.com}"
run="$server/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID"
sha="${GITHUB_SHA:-main}"
seed="${NIGHT_SEED:-}"

# Three backticks, which open and close a fenced block in an issue
# body. They are made rather than written: a literal one inside a
# format string reads as a command substitution to a shell linter.
fence="$(printf '\140\140\140')"

# What each world said about each scenario. A ledger line is one JSON
# object, so the two files are read with jq and joined by id.
stub="$(find "$night" -name ran.json -path '*stub*' -print0 | xargs -0 cat 2>/dev/null || true)"

filed=0

# Every real-world ledger line, each one carrying the file it came out
# of. awk puts the name in front rather than a loop reading each file,
# so nothing here is a shell loop behind a pipe: one of those runs in a
# shell of its own and what it counted would not come back.
held_lines="$(find "$night" -name ran.json -not -path '*stub*' -exec \
	awk '{ printf "%s\t%s\n", FILENAME, $0 }' {} +)"

# One ledger line at a time, from every real-world ledger the run left.
# The label is the artifact directory the line came out of, which is
# how a line knows which machine it was written on.
while IFS= read -r line; do
	[ -n "$line" ] || continue
	held="$(dirname "${line%%	*}")"
	held_line="${line#*	}"
	green="$(printf '%s' "$held_line" | jq -r '.green')"
	[ "$green" = "false" ] || continue
	scenario="$(printf '%s' "$held_line" | jq -r '.scenario')"
	image="$(printf '%s' "$held_line" | jq -r '.image // "an image it did not name"')"
	version="$(printf '%s' "$held_line" | jq -r '.version // "a version it did not name"')"
	drift="$(printf '%s' "$held_line" | jq -r '.drift // empty')"
	# The artifact directory a line came out of names the machine it
	# was written on and which slot of it: `drills-written-macos-15-0`.
	# The issue is per scenario and machine, so the slot is said in the
	# body rather than in the title.
	held_name="$(basename "$held")"
	held_name="${held_name#drills-written-}"
	held_name="${held_name#drills-generated-}"
	label="${held_name%-*}"
	slot="${held_name##*-}"

	# Which world diverged. The stub half is a ledger of its own, and
	# the join is what tells a real-world failure from a broken
	# scenario: green in the stub world and red here is the real world
	# diverging, red in both is broken outright, and a scenario the
	# stub world never ran says so rather than guessing.
	stubbed="$(printf '%s' "$stub" | jq -r --arg id "$scenario" 'select(.scenario == $id) | .green' | head -1)"
	case "$stubbed" in
	true) diverged="the stub world holds and the real one does not, so the real world diverged" ;;
	false) diverged="both worlds are red, so this is broken outright rather than a difference between them" ;;
	*) diverged="the stub world did not run this scenario, so there is nothing to join it against" ;;
	esac

	# The case itself. A generated case lives under target/ and is
	# quoted whole, because nobody can open a file that is not in the
	# tree. A hand-written one is linked at the commit the night ran.
	case_file="$(find "$night" -name "$scenario.luau" -print | head -1)"
	if [ -n "$case_file" ] && [ ! -f "drills/scenarios/$scenario.luau" ]; then
		body_case="$(printf 'The case, as the seed drew it:\n\n%sluau\n%s\n%s\n' \
			"$fence" "$(cat "$case_file")" "$fence")"
		repro="$(printf 'drills generate --seed %s\ndrills replay target/drills/generated/%s/%s.luau --world real' \
			"$seed" "$seed" "$scenario")"
	else
		body_case="$(printf 'The case: [drills/scenarios/%s.luau](%s/%s/blob/%s/drills/scenarios/%s.luau)\n' \
			"$scenario" "$server" "$GITHUB_REPOSITORY" "$sha" "$scenario")"
		repro="$(printf 'drills replay drills/scenarios/%s.luau --world real' "$scenario")"
	fi

	title="nightly: $scenario is red on $label"
	body="$(
		printf '%s\n\n' "$body_case"
		printf 'Machine: %s · %s %s\n' "$label" "$image" "$version"
		[ -z "$drift" ] || printf 'Churn drift: %s\n' "$drift"
		printf '\n%s\n' "$diverged"
		printf '\nReproduce it:\n\n%s\n%s\n%s\n' "$fence" "$repro" "$fence"
		printf '\nThe case ran in slot %s, which is a sequence of cases on one machine. What ran\n' "$slot"
		printf 'before it on that machine is part of what it met, so the slot is the unit to\n'
		printf 'reproduce and not the case alone.\n'
		printf '\nWhat the night left: %s\n' "$run"
	)"

	# Search first. An open issue for this scenario on this machine is
	# the same failure happening again, and it gets a comment.
	open="$(gh issue list --repo "$GITHUB_REPOSITORY" --state open --search "$title in:title" \
		--json number,title --jq ".[] | select(.title == \"$title\") | .number" | head -1)"
	if [ -n "$open" ]; then
		printf '%s\n' "$body" | gh issue comment "$open" --repo "$GITHUB_REPOSITORY" --body-file -
	else
		printf '%s\n' "$body" | gh issue create --repo "$GITHUB_REPOSITORY" --title "$title" --body-file -
	fi
	filed=$((filed + 1))
done <<<"$held_lines"

if [ "$filed" -eq 0 ]; then
	exit 0
fi
printf '%s red case%s filed\n' "$filed" "$([ "$filed" -eq 1 ] || printf 's')"
