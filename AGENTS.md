# AGENTS.md

niwa is a configuration tool for macOS. One Luau script declares what a
machine should be. niwa makes it true, shows its work, and can undo it.

The specification is the niwa design document, maintained alongside
this repository and versioned separately. When code and design
disagree, stop and resolve the disagreement. Do not improvise.

## The gates

Run `make check` before and after your work: formatting, clippy, all
tests, snapshots, and dependency checks. It must pass with no warnings
before every commit. Run `make verify` before you call any work
finished: it adds the drills and the coverage report. Neither gate is
ever skipped.

A scenario file under `drills/scenarios/` is code, not data. The drill
runner reads it as Luau and runs its steps as the person who started
the run. `make check` never runs a scenario's steps, so reading a
branch is safe. A scenario's steps run only when a maintainer runs
`make drills` or `make verify`, or after a merge on the nightly. A
scenario from a pull request nobody has merged is code nobody has
reviewed, and running the drills is running it.

## CI

GitHub Actions runs `check` and `site-check` on every pull request and
every push to main. They run as separate jobs. The site job exists
because the site's gates read the tool's sources. Locally `check`
still never builds the site. CI does not run `verify`, the local gate
before you call any work finished.

CI also lints the workflow files, reviews new dependencies on a pull
request, and scans the code for security problems. A push to main
deploys the site when it touches the tool or the site. A version tag
builds the release artifacts, verifies them, and publishes them with a
record of how they were built.

A nightly workflow runs the drills against real macOS on runners
GitHub throws away, and smokes the x86_64 build on an Intel one. It is
the only workflow that files anything: the job that reports a red
night is the one job that may write issues, and every other job in the
tree can only read. A red is filed once per scenario and machine and
commented on after that, so a failure that lasts a week is one issue.
A green night says nothing.

Every third-party action is pinned to a full commit SHA, with a comment
naming the tag. Every tool CI installs is pinned to an exact version.
A tool a workflow downloads directly is checked against a recorded
checksum.

## Code rules

- Less code is better. If a simpler way exists, use it. Delete freely.
- Every abstraction must be needed by code that exists today.
- No `unsafe` code. No `unwrap` or `expect` outside tests.
- All user-visible text goes through the output module, follows the
  interface chapter of the design, and is covered by a snapshot test.
- Errors answer four questions, in order: what was being done, what
  happened, what to do next, and what state the machine is in.
- Tests and stub-world drills never touch the real home directory,
  real preferences, real services, or real package managers. They run
  in sandboxes. Every spawned process has a timeout.
- Real-world drills are the one exception. They run only on a machine
  something attests can be thrown away. `Disposal` in the drill runner
  is that attestation, and it holds two things today: a virtual
  machine the runner cloned and will delete, and a GitHub-hosted
  runner, which five facts read together identify and which GitHub
  deletes when the job ends. Four of those facts are in the
  environment and the fifth is in the machine's own account database,
  which is what a shell cannot export. The second is consulted only under an
  explicit flag. The runner refuses a real-world drill on any other
  machine, before it builds anything. Three
  things hold there as they hold everywhere: every spawned process
  has a timeout, no drill signs in with a real Apple ID, and no
  drill reaches a real remote. Such a drill reaches the network only
  where the claim is about the network, which is the release the
  installer fetches.

## Prose rules

These apply to the README, doc comments, help text, and error messages.

- Short sentences. One idea per sentence. Common words.
- Active voice. No idioms. No jokes. Write "for example", not "e.g.".
- Do not name or compare with other tools.

## Comments

- A comment states a constraint the code cannot show: a reason, a
  boundary, a consequence. Never a narration of the next line.
- Present tense, about the code as it stands. No milestones, no
  "for now", no "when it lands".
- Every hard-coded deadline or threshold carries the reason for its
  number.

## Commits

- Conventional Commits: `feat:`, `fix:`, `test:`, `docs:`, `refactor:`,
  `chore:`. Imperative subject under 65 characters, no trailing period.
- Body only when the why is not visible in the diff.
- Every commit passes `make check`. Every commit is public history.
- Do not push to any remote.

## Dependencies

- A new crate needs an entry in `docs/dependencies.md` first: what it
  does, why we did not write it ourselves, its maintenance state, and
  its license. `cargo deny check` must pass.
- A GitHub Action or a tool that CI installs needs the same entry
  first. Pin an action by its full commit SHA and a tool by its exact
  version. A pin refresh updates the entry in the same commit.

## Do not

- Do not add telemetry or any network call the user did not ask for.
- Do not commit process artifacts: plans, notes, and ledgers live
  outside this repository.

## The site

The documentation site lives in `site/` and is built with pnpm. Run
`make site-check` for its gate and `make site-dev` for its dev server.
Its packages are recorded in `docs/dependencies.md` like every other
dependency, and each one is pinned exactly.

`site-check` is separate from `check` on purpose: a tool commit must
never require building the site.

The site tells the truth about the tool and nothing else.

- Documentation never invents output. Every screen comes from a
  snapshot fixture in `tests/snapshots/` or from the real binary.
- Every Luau snippet type checks against the shipped types in
  `share/types/`.
- The reference pages are generated from typed data modules, and the
  build fails when they disagree with the code.
- The prose rules above apply to every word on the site.

`install.sh` at the repository root is the only copy. The site build
copies it into its output. Never add a second copy under `site/public/`.
