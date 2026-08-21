#!/usr/bin/env bash
# File what a nightly found red, once per scenario and machine.
#
# Every job of a nightly writes one ledger line per case, in both
# worlds, green or red. This reads them and joins the two worlds by
# scenario id. Three joins are news and get filed: red in the real
# world and green in the stub one, red in both, and green in the real
# world and red in the stub one. A case both worlds hold for is the
# one nothing is said about, because a green nightly is not news.
#
# Filing is idempotent. An open issue for the same scenario and the
# same machine gets a comment, so five red nights are one issue with
# five comments rather than five issues nobody closes. The scenario is
# named by its id, which is its file's stem. Renaming a scenario file
# files a fresh issue and leaves the old one open, so a rename leaves
# an issue for somebody to close by hand.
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

# One backtick. It is made rather than written: a literal one inside a
# format string reads as a command substitution to a shell linter.
tick="$(printf '\140')"
# Three of them open and close a fenced block in an issue body.
fence="$tick$tick$tick"

# The fence a block of arbitrary text needs: one backtick longer than
# the longest run of backticks inside it, and never shorter than three.
# A generated case is quoted whole, and a case holding a fence of its
# own would otherwise close the block early.
fencing() {
	local longest built
	longest="$(printf '%s\n' "$1" | awk -v t="$tick" '
		{
			run = 0
			for (i = 1; i <= length($0); i++) {
				if (substr($0, i, 1) == t) { run++; if (run > most) most = run }
				else { run = 0 }
			}
		}
		END { print most + 0 }
	')"
	built=""
	# One longer than the longest run inside, and three at the least,
	# because three backticks is what opens a fenced block at all.
	while [ "${#built}" -le "$longest" ] || [ "${#built}" -lt 3 ]; do
		built="$built$tick"
	done
	printf '%s' "$built"
}

# What each world said about each scenario. A ledger line is one JSON
# object, so the two files are read with jq and joined by id.
stub="$(find "$night" -name ran.json -path '*stub*' -print0 | xargs -0 cat 2>/dev/null || true)"

filed=0

# Every real-world ledger line the run left.
held_lines="$(find "$night" -name ran.json -not -path '*stub*' -exec cat {} +)"

# How many cases the deadline stopped before they started. They are not
# reds and they are not greens: nothing was proved and nothing was
# disproved, and a night that quietly reached half its batch would read
# as a night that reached all of it.
unstarted="$(printf '%s\n' "$held_lines" |
	jq -rs 'map(select(.started == false)) | length')"

# One ledger line at a time, from every real-world ledger the run left.
# The line says which machine and which slot wrote it, so nothing here
# reads the name of the artifact directory it arrived in.
while IFS= read -r held_line; do
	[ -n "$held_line" ] || continue
	green="$(printf '%s' "$held_line" | jq -r '.green')"
	scenario="$(printf '%s' "$held_line" | jq -r '.scenario')"
	image="$(printf '%s' "$held_line" | jq -r '.image // "an image it did not name"')"
	version="$(printf '%s' "$held_line" | jq -r '.version // "a version it did not name"')"
	drift="$(printf '%s' "$held_line" | jq -r '.drift // empty')"
	tries="$(printf '%s' "$held_line" | jq -r '.tries // 1')"
	# The line says which machine wrote it and which slot of that
	# machine it is. The issue is per scenario and machine, so the slot
	# is said in the body rather than in the title.
	label="$(printf '%s' "$held_line" | jq -r '.label // "a machine it did not name"')"
	slot="$(printf '%s' "$held_line" | jq -r '.slot // 0')"

	# Which world diverged. The stub half is a ledger of its own, and
	# the join is what tells a real-world failure from a broken
	# scenario. A case both worlds hold for is the only one nothing is
	# filed about.
	stubbed="$(printf '%s' "$stub" | jq -r --arg id "$scenario" 'select(.scenario == $id) | .green' | head -1)"
	case "$green/$stubbed" in
	false/true)
		subject="is red on $label"
		diverged="the stub world holds and the real one does not, so the real world diverged"
		;;
	false/false)
		subject="is red on $label"
		diverged="both worlds are red, so this is broken outright rather than a difference between them"
		;;
	false/*)
		subject="is red on $label"
		diverged="the stub world did not run this scenario, so there is nothing to join it against"
		;;
	true/false)
		subject="is red in the stub world and green on $label"
		diverged="the real world holds and the stub one does not, so a shim or a contract is lying"
		;;
	*) continue ;;
	esac

	# The case itself. A generated case lives under target/ and is
	# quoted whole, because nobody can open a file that is not in the
	# tree. A hand-written one is linked at the commit the night ran.
	case_file="$(find "$night" -name "$scenario.luau" -print | head -1)"
	if [ -n "$case_file" ] && [ ! -f "drills/scenarios/$scenario.luau" ]; then
		case_text="$(cat "$case_file")"
		case_fence="$(fencing "$case_text")"
		body_case="$(printf 'The case, as the seed drew it:\n\n%sluau\n%s\n%s\n' \
			"$case_fence" "$case_text" "$case_fence")"
		repro="$(printf 'drills generate --seed %s\ndrills replay target/drills/generated/%s/%s.luau --world real' \
			"$seed" "$seed" "$scenario")"
	else
		body_case="$(printf 'The case: [drills/scenarios/%s.luau](%s/%s/blob/%s/drills/scenarios/%s.luau)\n' \
			"$scenario" "$server" "$GITHUB_REPOSITORY" "$sha" "$scenario")"
		repro="$(printf 'drills replay drills/scenarios/%s.luau --world real' "$scenario")"
	fi

	title="nightly: $scenario $subject"
	body="$(
		printf '%s\n\n' "$body_case"
		printf 'Machine: %s · %s %s\n' "$label" "$image" "$version"
		[ -z "$drift" ] || printf 'Churn drift: %s\n' "$drift"
		# Two machines said the same thing, which is a stronger claim
		# than one machine saying it once.
		[ "$tries" -lt 2 ] || printf 'It was judged twice on that machine and failed twice.\n'
		printf '\n%s\n' "$diverged"
		printf '\nReproduce it:\n\n%s\n%s\n%s\n' "$fence" "$repro" "$fence"
		printf '\nThe case ran in slot %s, which is a sequence of cases on one machine. What ran\n' "$slot"
		printf 'before it on that machine is part of what it met, so the slot is the unit to\n'
		printf 'reproduce and not the case alone.\n'
		printf '\nWhat the night left: %s\n' "$run"
	)"

	# Search first. An open issue for this scenario on this machine is
	# the same failure happening again, and it gets a comment.
	# The title is handed to jq as a value and never spliced into the
	# filter: a scenario id is a file stem, and a filter built by
	# quoting is a filter that breaks on the first odd character.
	open="$(gh issue list --repo "$GITHUB_REPOSITORY" --state open --search "$title in:title" \
		--json number,title |
		jq -r --arg title "$title" '.[] | select(.title == $title) | .number' | head -1)"
	if [ -n "$open" ]; then
		printf '%s\n' "$body" | gh issue comment "$open" --repo "$GITHUB_REPOSITORY" --body-file -
	else
		printf '%s\n' "$body" | gh issue create --repo "$GITHUB_REPOSITORY" --title "$title" --body-file -
	fi
	filed=$((filed + 1))
done <<<"$held_lines"

# What the night did not reach is said whether or not anything was
# filed. It is not news of a failure, so it never becomes an issue.
if [ "$unstarted" -gt 0 ]; then
	printf 'not started before the deadline: %s\n' "$unstarted"
	[ -z "${GITHUB_STEP_SUMMARY:-}" ] ||
		printf 'not started before the deadline: %s\n' \
			"$unstarted" >>"$GITHUB_STEP_SUMMARY"
fi

if [ "$filed" -eq 0 ]; then
	exit 0
fi
printf '%s case%s filed\n' "$filed" "$([ "$filed" -eq 1 ] || printf 's')"
