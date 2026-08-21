# Testing

The goal is meaningful full coverage of everything reachable without
mutating a real machine, measured with `cargo llvm-cov`. Every
carve-out is documented here.

## The tiers

- **Unit tests** live beside the code they prove.
- **Integration tests** (`tests/`) drive the real binary in a
  throwaway home. They never touch the developer machine: `HOME`
  points at a temporary directory, the environment is cleared, and
  stub executables stand in for system tools.
- **Drills** (`drills/`) are
  hermetic end-to-end scenarios with numbered, self-checking steps.
  They assert on files first, and on captured output where the screen is the contract.
- **Scenarios** (`drills/scenarios/`) are drills written as Luau
  files and run by the development binary in `drills/runner`. The
  runner gives each scenario a throwaway home, clears the environment
  and points it at that sandbox, drives niwa through a real
  pseudo-terminal, and holds what the terminal showed against a
  snapshot. `make drills` runs them after the shell drills.
- **Contracts** (`drills/contracts/`) say what a scenario's machine
  offers. One Luau file per tool lists every invocation niwa makes of
  it, the niwa code that makes it, and the answer it gets. The runner
  compiles them onto each machine and links every named tool to one
  shim binary, so an argv shape no contract holds is a refusal rather
  than a fall-through to the developer's own tools. `scutil` answers
  with a fixed host name and `tput` with a fixed width, so a snapshot
  carries neither the developer's machine nor its terminal. An entry
  may also change the machine: a brew install writes the receipt niwa
  goes looking for afterwards, because niwa reads receipts and never
  a tool's exit code.
- **Snapshots** cover every screen the design mocks, through the one
  output layer.
- **Simulations** run property-based converge, drift, and undo cycles
  against the model's invariants.

Anything that genuinely needs a real machine goes in a clearly named
manual tier that no gate runs.

## Wounded worlds

A scenario says how its machine misbehaves, and for how long.

```lua
world = stub {
    brew = on_install { behavior.hold_lock(), during = step(3) },
},
```

`on_<verb>` binds every entry of that tool whose shape starts with
the verb, and `on_any` binds the whole tool. The behaviors are
`slow`, `hold_lock`, `garbage`, `deny` and `hang`. `during` is not
optional. A world that never heals proves nothing about recovery, so
a behavior covers one step and the machine is whole again on the
next. The words a wounded tool says come from `refusals` in that
tool's own contract, so no scenario spells out one tool's phrasing.

After the last step the runner holds every behavior a scenario
declared to having taken at least one call. A world nothing reached
is a scenario proving whatever it would have proved anyway, and
saying so on a green line.

The scenarios that wound their machines are `brew-lock-held`,
`brew-hangs`, `brew-garbage`, `keychain-denied` and
`slow-run-progress`. `partial-apply-failure` wounds nothing: which
formulae a machine can build is the contract's own fixture, because a
per-item outcome is a fact about the machine and not damage to it.

## Harvesting the contracts

`drills harvest <dir>` writes the contracts' raw material. It runs
every shell drill with the shim standing in for each tool on that
drill's own PATH, records what niwa asked for, and writes a summary
and one `<tool>.luau.proposed` per tool into the directory named. A
proposal is not a contract: a person names each entry, cites the niwa
code that makes the call, and decides which words are placeholders.

Harvest names any drill that recorded nothing, because an empty trace
is how a broken interposition looks. It also names every entry the
drills never reached, because dead inventory is a claim about niwa
that nothing holds up any more.

A shim only answers for the tools the contracts name. A tool nothing
inventories is still resolved on the sandbox `PATH`, so it reaches the
real binary in `/usr/bin` or `/bin` when there is one. Re-running the
harvest after a change to what niwa spawns is what keeps that hole
shut.

A command a config runs is no exception. `src/exec.rs` spawns
`/bin/sh` by absolute path, so the shell itself never reaches a shim,
but every tool the command names inside resolves on `PATH` and does.
The drills reach `cat`, `touch` and `mkdir` that way in drill 13, and
`nvim`, `ssh-keygen` and `rustup` twice in drill 10. No mechanism
excuses a tool reached that way from having a contract, so a harvest
reports each of those shapes as new.

## Time knobs

Two environment variables shorten niwa's clock for a test. Neither is
part of the tool's interface, and nothing outside the testing tiers
sets one.

- `NIWA_DEADLINE_CAP` holds every child process to at most the
  duration it names, for example `5s`. A batch install is allowed
  thirty minutes and an editor session a day, so a test that proves
  niwa survives a wedged tool needs a shorter clock. The cap only
  ever shortens a deadline. One path is out of its reach: the `stty`
  call that gives a terminal its echo back. A cap that killed it
  would leave the person typing blind in their own shell, which is
  damage to the machine rather than a timeout. `src/util/proc.rs`
  reads the variable.
- `NIWA_PROGRESS_EVERY` sets the seconds between progress lines on a
  run whose output is not a terminal. `src/verbs/apply.rs` reads it.

A release binary reads both variables too. Nothing keeps them out of
a shipped build. They are named nowhere but here, and nothing outside
the testing tiers sets one.

`drills/contracts/knobs.luau` names both, with the code that reads
each and the value a scenario machine sets. The runner reads that
file for the environment it builds, so the list and the machines
cannot disagree, and a cite that stops resolving is a red gate.

## Subprocess coverage

Integration tests clear the environment before spawning the binary.
The helpers pass `LLVM_PROFILE_FILE` back through, so an instrumented
child writes its profile where `cargo llvm-cov` expects it instead of
littering `default_*.profraw` into the working directory, and the
coverage report sees the code that only the spawned binary exercises.
Drills inherit the variable from the calling shell for the same
reason, and the scenario runner passes it to every niwa it spawns.

## Coverage, and what stays uncovered on purpose

`make coverage` merges the testing tiers — the cargo tests, the drills
and the scenarios — over one instrumented binary; drills carry most of
the verb coverage, so a report without them reads falsely thin. The
runner's own lines are left out of the report: they measure the
harness, not niwa.

Some territory is uncovered by design, not by neglect. The list, so
nobody re-derives it:

- **Interactive walks (residue).** The scenarios drive the key paths
  through a pseudo-terminal: the apply walk's answers
  (`interactive-apply-walk`, `interactive-diff`, `four-answers`), the
  pull review's four answers (`four-answers`), and every key the
  dashboard prints (`dashboard-keys`). What stays manual is the feel
  of it, and the one round-trip that leaves niwa. `[e]dit` hands a
  proposed line to `$EDITOR`, and only for settings flips and
  unmanaged packages. The sandbox cannot build that fixture at this
  version.
- **The real machine's providers.** Password prompts under
  privileged apply, the real keychain, the real launchd, and the
  real package managers stay out of every gate by law. Drills prove
  the same code against stubs and receipts.
- **`self update`.** There is no release channel at this version;
  the verb's one honest refusal is tested, the fetch-verify-swap it
  will grow is not written.
- **Narrow-terminal reflow.** Truncation keeps the tail of a path and
  wide characters count by columns (both unit-tested); reflowing prose
  to a narrow width is not implemented at this version, so there is
  nothing further to cover.
- **`once` under interruption.** The marker lands after the body, so
  a run killed between the two repeats the body on the next apply:
  at-least-once, stated in the API docs. Driving a kill into that
  window is timing-dependent; the manual tier carries it.
- **Custom `reverse` through undo.** Validated at definition,
  journaled irreversible by name; driving the handler from undo
  is not driven at this version: undo runs without a Lua VM.
