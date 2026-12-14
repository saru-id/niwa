# Testing

Two goals stand side by side. Everything a gate can reach without
mutating a real machine is covered, measured with `cargo llvm-cov`. A
separate real-world tier does mutate real machines, disposable ones
nobody keeps, and it gates releases rather than commits. Every carve-out
from the first goal is documented here.

## The tiers

- **Unit tests** live beside the code they prove.
- **Integration tests** (`tests/`) drive the real binary in a
  throwaway home. They never touch the developer machine: `HOME`
  points at a temporary directory, the environment is cleared, and
  stub executables stand in for system tools.
- **The shell drill** (`drills/14-bench.sh`) is a hermetic end-to-end
  check with numbered, self-checking steps. It times a converged apply
  and plan of two hundred resources against the design's budget. It
  also reads piped progress for escape codes. The scenarios took over
  every other shell drill, and those drills were deleted.
- **Scenarios** (`drills/scenarios/`) are drills written as Luau
  files and run by the development binary in `drills/runner`. The
  runner gives each scenario a throwaway home, clears the environment
  and points it at that sandbox, drives niwa through a real
  pseudo-terminal, and holds what the terminal showed against a
  snapshot. A scenario about a run with no terminal asks for pipes
  instead. `make drills` runs them after the shell drill.
- **Real-world drills** are scenarios pinned to a real machine, with
  no stub in front of anything. They gate releases and not commits;
  [The two disposable machines](#the-two-disposable-machines) sets out
  the machines they run on and how a run reaches them.
- **Generated cases** are scenarios nobody wrote, drawn from a seed to
  run a shape nobody thought of. [Generated cases](#generated-cases)
  is the section on them.
- **Contracts** (`drills/contracts/`) say what a scenario's machine
  offers. One Luau file per tool lists every invocation niwa makes of
  it, the niwa code that makes it, and the answer it gets. The runner
  compiles them onto each machine and links every named tool to one
  shim binary, so an argv shape no contract holds is a refusal rather
  than a fall-through to the developer's own tools. `scutil` answers
  with the stub machine's host name and `tput` with a fixed width, so
  a snapshot carries neither the developer's machine nor its terminal. An entry
  may also change the machine: a brew install writes the receipt niwa
  goes looking for afterwards, because niwa reads receipts and never
  a tool's exit code, and the uninstall beside it takes that receipt
  away, because an undo is only as true as what the tool undid.
- **Snapshots** cover every screen the design mocks, through the one
  output layer.
- **Simulations** run property-based converge, drift, and undo cycles
  against the model's invariants.

The manual tier is the checks no gate runs, and
`drills/manual/README.md` holds them. Most are what no machine this
repository boots can check: a real App Store install, because no Apple
ID enters a disposable machine; a Settings pane opening from a deep
link; a notification visibly posted; a screen rendering in the
terminals a person uses. The rest are waiting for a scenario, and
the list shrinks one check at a time as one arrives.
The privileged-steps check went that way: what it asked a person to
read is what `privileged-prompt-once` and `no-privileged-skip` now
read on a machine of their own.

## What a scenario asserts

A scenario is a Luau file: a header that names it and the machine it
starts from, then the steps it drives and the assertions it makes.
`interactive-diff` is a whole one.

```lua
--!strict
-- The `d` answer and `plan --diff` are one renderer.
-- Both screens must answer the same four needles: the file's group
-- rule, then the three diff lines. If the walk ever grew a diff of
-- its own, one of them would go unanswered.
-- No expect demands that the two diff blocks match byte for byte.
-- The snapshots below hold that, and a reviewer reads them when the
-- renderer changes.
return scenario {
	name = "interactive-diff",
	cites = { "C07-03" },
	base = "lived-in",
	only = "stub",

	steps = {
		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.zshrc", { content = "export EDITOR=nvim\nalias ll=eza -l\n" })
		]],
		run "niwa apply --yes",

		given.config [[
			local niwa = require("@niwa")
			niwa.file("~/.zshrc", { content = "export EDITOR=hx\nalias ll=eza -l\n" })
		]],
		run "niwa plan --diff" {
			exit = 2,
			tty = {
				expect " ~/.zshrc ──────────────────────────",
				expect "- export EDITOR=nvim",
				expect "+ export EDITOR=hx",
				expect "  alias ll=eza -l",
			},
			snapshot = "plan-diff",
		},
		run "niwa apply --interactive" {
			tty = {
				expect "file:~/.zshrc · [y]es [s]kip [d]iff [a]ll [q]uit ",
				send "d",
				expect " ~/.zshrc ──────────────────────────",
				expect "- export EDITOR=nvim",
				expect "+ export EDITOR=hx",
				expect "  alias ll=eza -l",
				expect "file:~/.zshrc · [y]es [s]kip [d]iff [a]ll [q]uit ",
				send "y",
			},
			snapshot = "the-d-answer",
		},
		expect.file("~/.zshrc"):exists(),
	},
}
```

The header names the file's own stem, the claims matrix rows it answers
for, the base state its machine starts from, and the one world it runs
in. `given.config` writes the config the steps that follow read, and
`run` drives a verb: bare it asserts the verb exited 0, and with options
it holds the verb to what they say. `tty` drives a conversation on the
pseudo-terminal, `snapshot` holds the whole screen against a frozen one,
and `expect.file` asks about a path the run should have left. The rest
of this section is those assertions in full.

`given.fixture "name"` lays a whole config tree instead: every file
under `tests/fixtures/<name>` lands under `~/.config/niwa`, modules,
host files, lock and all. A config that is a repository a person
reads, such as the example, is tested as the files it is rather than
as a copy pasted into one `init.luau`. The guard below reads every
module of the tree when the scenario loads, as it reads a
`given.config`.

The tree is laid over what stands. A file of the fixture replaces the
file at its path, and a file already under `~/.config/niwa` that the
fixture does not hold stays where it is. File modes do not travel:
every file lands with the mode a new file gets on the machine, whatever
its mode in the repository. A fixture holds neither a link nor a file
that is not UTF-8 text, and a scenario laying one is refused when it
loads.

`expect.file(path)` answers five questions: `exists`, `absent`,
`mode(bits)`, `contains(text)` and `lacks(text)`. The last two read the
file's own bytes, so a scenario can hold a preference file to the value
it was drifted to, or a journal to the name it recorded. `mode` is the
permission bits as `stat` spells them, which is part of what a
declaration asked for: a rendered secret with the wrong bits on it is a
leak whatever the bytes say.

`expect.tree(dir)` asks the same of everything under a directory:
`holds(text)` when some file in it does, `lacks(text)` when none does.
An archive names its files by the digest of what is in them, so no
scenario can spell the path, and "the plaintext is nowhere in this
tree" is the claim a sealed archive makes.

A run step asks the same two of its screen. `contains` and `lacks`
are for a screen no snapshot can hold: two hundred progress lines,
each carrying a clock. A screen a person reads gets a snapshot
instead.

`~/` inside a needle is the machine's own home. niwa expands `~`
before it writes a path anywhere launchd runs it or a person reads it,
and the home is a fresh temporary directory the scenario cannot spell,
so the needle is expanded the same way before the search.

`[version]` inside a needle is the version this repository publishes.
The release workflow reads it from the package and names the artifacts
after it, refusing to publish unless `install.sh` and the site carry
the same number, so a scenario that installs the artifact a person
downloads holds what came down against that number rather than against
one written by hand.

`tty = false` runs the verb on plain pipes, so niwa takes the path it
takes in CI. Everything else runs on a real pseudo-terminal, which is
what a person has. It is the stub world's switch. A machine at the far
end is reached over ssh, which gives every command a terminal of its
own, so a real-world scenario that wants the pipe path has nothing to
ask for.

`stdin = [[value]]` hands the run its own input. `niwa add secret`
reads the value there rather than from an argument, because an argument
goes into the process list, and `seal-key` reads a passphrase the same
way. A run reads its input or a terminal and never both: niwa asks
whether stdin is a terminal before it decides how to read a passphrase,
so a run naming both would prove one path while looking like the other.

`install { … }` runs the repository's own `install.sh` on the machine.
`version` and `base` are the two variables a person can set, and
`args` is what follows `sh -s --` on the line they run, with a leading
`~/` the machine's home, as a shell expands it. `exit`, `contains`
and `lacks` hold the installer the way they hold a run, so a refusal
the scenario expects is no failure of the step. The installer decides
whether to walk on by opening `/dev/tty`. With `tty = false` a stub
machine runs it in a session of its own, with no controlling terminal,
which is what `curl | sh` gives a person in CI. Without that, a piped
installer would open the terminal the runner was started from, and
take one path at a desk and another in CI. A session that will not
drop fails the step as the runner's trouble, never as the installer's
exit. At the step's deadline the runner kills the installer's process
group, which leads that session. So a child the installer started in
the group does not outlive the step, and the installer moves no child
to another group. macOS's `mktemp` reads `TMPDIR` only when the
system names no temporary directory for the user. So the installer's work directory lands in the user's own
temporary directory, outside the machine. The installer's exit trap
removes it. A kill at the deadline skips that trap and leaves it
there. An install step carries no hand mark, so `expect.calls` counts every call the
installer made, and every call the niwa it started made.

## The scenario's own hand

`sh "command"` is a step like any other. The scenario runs one command
on its machine to make a declaration true, or to drift one that was.
The command runs under the machine's own environment, with no
terminal, and it reads no input. Its shell leads a process group of
its own. At the step's deadline the runner kills that whole group, so
a child the command waits on dies with the shell rather than holding
the step open. A step that ends in time kills nothing, so a process it
leaves running in the background, with its three streams sent
elsewhere, is still there for the next step. A process that leaves
the group, as the installer does when a hand step starts it in a
session of its own, is out of the runner's reach, and the hand step
bounds that session itself.

Before every step the runner writes a marker file, `drill/hand`, into
the machine's control directory. It holds a mark for a hand step and
nothing for any other step. A shim reads the file at each call. A call
made while the mark stands is marked in the ledger, whether the hand
command made it or a niwa the command started. `expect.calls` drops
every marked line, so the ledger answers for what niwa asked the
machine and never for what the scenario did to the machine around it.

## Two machines in one scenario

A claim about a config that two machines share needs two machines. A
scenario names them in its header, and wraps each step in `on` with
the machine it runs on:

```lua
machines = { "alpha", "beta" },

steps = {
	on "alpha" {
		run "niwa update",
	},
	on "beta" {
		run "niwa apply --yes",
	},
},
```

Each name is a whole stub machine: a root, a home, the shims, a
ledger and a journal of its own. Each answers to its own name and its
own hardware id, so niwa writes a stamp for each and tells them apart.
The machines share one thing, the remotes directory, which is upstream
to all of them. A hand step moves the config between them with `git`,
the way a person does.

The machines stand side by side in one directory, so a hand step can
still reach another machine's root through the parent of the remotes.
The runner checks for that. After every step it reads every other
machine again, everything under its root: the home, the bin, the brew
and the managed preferences as a mark reads them, and the ledger, the
control directory, the payload and the temporary directory read the
same way. A reading holds each path's kind and bits, and a file's
digest or a link's target. When any of that moved while the step ran,
the step fails. The report names the step, the machine it ran on, the
machine that changed and what changed.

The check compares two readings, so it sees what stands after a step
and not what happened during it. A change made and undone inside one
step is not seen, and neither is a file rewritten with the same bytes
and bits. Two readings also cannot say who made a change. A process an
earlier step started on a machine and left running can still write
into it while a step runs on another, so the report says the machine
changed while the step ran, and not that the step changed it. So a
scenario with two machines leaves no process writing behind a step.

A step counts across every `on`, so step numbers read as written. A
step runs in its machine's root, under that machine's environment, and
an `expect` inside it reads that machine. In a scenario that declares
two or more machines, every step stands inside an `on`, and a step
outside one is refused at load. A scenario that declares one machine
needs no `on`, because there is only one machine to run on.

Machines stand only in the stub world, so such a scenario says
`only = "stub"`. It wounds no tool and kills no run, because a wound
binds one machine's tools and a kill freezes one machine's calls by
number. Each of these is refused at load. A name is lower-case
letters, digits and dashes, starts with a letter, and is never
`remotes`. An `on` takes a list of one or more steps, and an `on`
handed a single step, an empty list or a step under a key is refused
at load. So is a step under a key in the scenario's own `steps`.

The laws judge each machine over its own readings. Nothing under this
machine's root moved while a step ran on another machine, because the
runner fails the step when it did, so two applies on either side of it
still stand adjacent. The green line names the laws that judged each machine,
machine by machine. A failure keeps the whole scenario's directory,
with every machine in it. The report prints that directory and names
the machine the step ran on.

## What a contract answers with

An entry answers for a whole invocation, or, for a batched one like
`brew install`, about each item in turn. `drills/contract.d.luau` sets
out that grammar; what matters to a test is what the answer may do to
the machine.

Either shape may carry an `effect`. `fs.write` lays a path and
`fs.remove` takes one away, so an install leaves the receipt niwa
reads and the uninstall beside it does not. A refusal carries none: a
wounded tool answers instead of the entry, and one that changed the
machine would be a scenario proving the opposite of what it declared.

A contract writes its answers from the machine's own facts rather
than from anything canned. The facts are `{home}`, `{uid}`,
`{brew_prefix}`, `{remotes}`, `{root}`, `{host}`, `{hardware}`, every
word a placeholder bound, and every fixture the tool names. `{root}`
is the directory the whole machine stands in. `{host}` is the name the
machine answers to and `{hardware}` is its hardware id. A machine the
scenario did not name answers to `drillhost`. A fixture that is one word stands for that word. One
that is a list stands for its words one per line, which is what a
tool answering with a list prints, and `fixture_holds` asks whether
such a list holds a word. `laid(path)` asks whether a path leads to
something when the call comes. A link counts only when what it points
at stands, so a dangling link answers no. The path may be one niwa
wrote earlier, so a tool answers for what niwa already did. It
may also be a marker a hand step lays, to put the machine in a state
the tool answers for differently. `ioreg` is one such tool: with its
marker laid it answers with no platform UUID, so a scenario can hold
the id niwa keeps in its own state directory.

An entry may also hand its call on. A contract that names a `forward`
program answers each `forwarded` entry with that program, and git is
the one tool that does: `/usr/bin/git` answers. A config repository is
files, and the stub world reads it with the program the real world
uses, so a dirty tree is dirty because git says so. A call niwa makes
outside a hand step must still match one entry, so that surface stays
closed and cited. While a hand step runs, the hand marker stands, and
every git call is handed on with any argv and no entry read. That
includes every call of a niwa the hand step starts.

The contract's environment does five things. Neither the system's git
config nor the person's is read. Every transport but a local file is
refused: a local path and a `file://` URL are allowed, and https, ssh
and the rest are refused in git's own words, before any connection. A
call made from the machine's root or from under it looks for a
repository no higher than the root, so it never answers for a
repository the root happens to stand in. `https://github.com/` is
rewritten to the remotes directory, `{remotes}`, so a repository
exists upstream when a hand step laid it there, and any other https
URL is refused. The remotes directory stands beside the root, and
every machine of one scenario shares it. The identity and the dates are pinned, so
a commit of the same bytes has the same hash on every run. `drills/contracts/README.md` sets the
environment out in full.

A `sh` step reaches the same git by the name `git`, with any argv,
and finds the remotes directory as `$NIWA_DRILL_REMOTES`. Its calls
carry the hand's mark like any other. The environment does not hold a
hand step back. A hand step can clone any local path, set its own
`protocol.<name>.allow` on git's command line, or export a `GIT_*`
variable the contract does not set. A scenario file is code a
maintainer reviews, and that review is what holds a hand step.

## Wounded worlds

A scenario says how its machine misbehaves, and for how long.

```lua
wounds = stub {
    brew = on_install { behavior.hold_lock(), during = step(3) },
},
```

`on_<verb>` binds every entry of that tool whose shape starts with
the verb, and every wound names one. The behaviors are `slow`,
`hold_lock`, `garbage`, `deny` and `hang`. `during` is not optional.
A world that never heals proves nothing about recovery, so a behavior
covers one step and the machine is whole again on the next. The words
a wounded tool says come from `refusals` in that tool's own contract,
so no scenario spells out one tool's phrasing.

After the last step the runner holds every behavior a scenario
declared to having taken at least one call. A world nothing reached
is a scenario proving whatever it would have proved anyway, and
saying so on a green line.

## Killing a run

A scenario can also stop a run in the middle of its work:

```lua
run "niwa apply --yes" { kill = at.step(8) },
```

`at.step(n)` is after the nth call the run makes to a tool the machine
inventories. That is the one place in a run's progress a scenario can
name and the machine itself can see. It is not the nth resource: the
resources are niwa's own bookkeeping, and reading them would mean
watching a clock. niwa reads the terminal's width and gathers the
machine's facts once per pass before it reaches any resource, and
those are calls like the rest.

The kill is a rendezvous. The runner arms the machine before the step,
every call the run makes takes the next number, and the call that
takes a number past the wound does none of its own work: it says it is
standing there and waits. niwa cannot reach a further call while one of
its own children stands still, so the runner takes as long as it likes
to notice. It kills the run, waits for it to die, and only then lets
the frozen call go. The ledger holds exactly n calls and the machine
exactly n calls' worth of effects, on every machine and every time.

A killed run stands alone in its step: no exit code, no snapshot, no
turns and no needles. A run that never ended has none of those to be
held to, and what it left on the machine is the whole of what it says.
Two endings are failures of the scenario: a run that finished never
reached the call the wound names, and a run still going at its
deadline never reached it either. That is the same rule a behavior a
world declares is held to.

The laws read a killed apply as an apply that stopped part-way, which
is what it is. It is no second apply for L1 and no first apply for a
pair, because the run after it has work left to do.

The scenarios that wound their machines are `brew-lock-held`,
`brew-hangs`, `brew-garbage`, `keychain-denied`, `slow-run-progress`
and `a-slow-install-does-not-kill-the-run`. `partial-apply-failure`
wounds nothing: which formulae a machine can build is the contract's
own fixture, because a per-item outcome is a fact about the machine
and not damage to it.

## The laws

A scenario asserts what it came to assert. A law asserts what every
machine owes, whatever the scenario was about. The runner judges the
six laws after the last step of every scenario that got through its
steps with every declared behavior fired. A scenario that failed
already has its report, so no law runs on it.

The machine is read after every step and once before the first, and
every law is a difference between two of those readings. A reading
holds each path's kind, its permission bits, and the digest of a
file's contents or the text a symlink points at. Timestamps and inode
numbers are left out: they move on their own, and rewriting a file
with the bytes it already held is not a change any row forbids. File
contents are hashed, never kept, so no diff the runner writes can
carry a secret's plaintext.

Before it judges, the pass winds the step counter back to zero, so no
`during = step(n)` binding matches and the verbs it injects meet a
healed world. It injects `niwa plan --json` and `niwa doctor`, and
nothing else. A law may read the machine and never change it.
`apply`, `undo` and `uninstall` are never injected, because injecting
one would fabricate behavior the scenario never asked for.

| law | what it says | rows |
| --- | --- | --- |
| L1 | applying twice changes almost nothing | C01-01, C05-30 |
| L2 | undo restores what it claims | C09-03, C09-05 |
| L3 | niwa's reading agrees with what is on disk | C03-04 |
| L4 | the plan predicts what apply then does | C07-01, C07-05 |
| L5 | doctor ends clean | C09-19 |
| L6 | uninstall leaves nothing beyond the documented survivors | C11-04, C13-02 |

Each law is bound to the claims matrix rows it comes from, and its
doc comment in `drills/runner/src/laws/mod.rs` quotes those rows word
for word. The rows are the boundary. A law that asked for more than
its rows say would fail a niwa that is behaving as designed. L3 holds
only the plan items whose identity is a file or a link, because a
package's presence is the package manager's own ledger. L4 claims
nothing per item, because the row says predictions past the first
change are approximate. L4 reads the pending direction only where the
plan promised a file or a link it would create, because that is the
one pending item whose absence afterwards a mark can see: a rendered
file pends on a drifted acknowledgement even where the render makes
the bytes already on disk. L5 does not run `--deep`, because the row
names the expensive checks separately, and it holds the ending to
exit 0, which is the row's own text.

A law does not always read every row it is bound to. L1 reads C01-01
and never C05-30. A config may declare a `niwa.once`, but its marker
lives in the journal, which is carved, and a correct niwa runs the
body once whatever the law reads. A `niwa.run` is different. It runs
again on every apply while its guard stays open, for example
`unless = false` or a `creates` path the command never makes. If it
moves the machine, L1 reads the second apply as a change and goes
red. L2 reads C09-03 and never C09-05. What a `run` or a `once` did
outlives the undo, as C09-05 says it must, and L2 would read it as
left over. So a scenario that declares one puts a step of its own
between the two applies L1 would pair, and between the apply and the
undo L2 would pair. That is a convention, and nothing checks it. A
scenario that leaves the step out can go red, never falsely green.
Such a scenario cites C05-30 and C09-05 by its own assertions: the
marker in the journal, a log the body appends to counted by hand, and
the undo's screen naming what it cannot take back. L4 reads C07-01 on every machine
that still has a binary, and C07-05 only where a plan and the apply
after it stood adjacent. What a run actually read is what the
citation block prints.

Every law scopes itself. L1 needs two applies of one config standing
adjacent, L2 an undo after an apply, L6 an uninstall in the steps;
where the precondition is absent the law reports that it does not
apply. L3, L4 and L5 read an injected verb, so they do not apply to a
scenario that uninstalled niwa: there is no binary left to ask. Such
a machine is judged by L6 alone. The green line names the laws that
judged each scenario, and on a scenario of named machines the laws
that judged each machine.

`drills/runner/src/laws/carve.rs` holds what no law reads as a change
to the machine, each entry with the row that allows it: niwa's own
per-machine state, and the two XDG directories it makes on the way
there. The stamp is carved for a diff that spans an apply and for no
other, because an apply is the one verb that writes it and it carries
the second that apply ran in. Too wide and a law can never fail; too
narrow and a law is stricter than its rows. Each law has a
negative-control test that makes it fail against a hand-built
machine.

A scenario that fails keeps its machine, and the runner writes two
files into it: `drill/laws/diff.txt` and `drill/laws/verdict.txt`.
The diff is everything that moved from before the first step to the
end, and then what each injected verb moved after that, so a law the
injected plan or doctor broke has its cause in the file. The verdict
is one line per law with the rows it is bound to.

After a whole green run, `drills run` prints a citation block: one
line per claims matrix row, naming the law that read it and every
scenario that answered for it, in the `drill:<scenario-id>` form the
matrix checker already resolves. A row nothing read is not printed. A
filtered run prints no block at all, because the tokens are a claim
about the suite and half a suite cannot make one.

## The two disposable machines

A real-world scenario runs with no stub in front of anything. The
shims still lead its `PATH`, but there they write the call down and
hand it to the tool standing behind them: curl fetches over the
network, brew reads the prefix the machine has, and the contracts hold
what was asked after the run rather than at the call. The same six laws
judge both worlds. A scenario that runs in one world names it, and a
run of the other one skips it out loud; a scenario that names none runs
in both, which is what a generated case does. `drills doctor` reads
this computer and `drills run --world real` runs the scenarios, both
started by hand.

There are two such machines, and both are somebody's promise to delete
them. One is a clone of a pinned macOS image, reached over ssh, which
is what a run gets by default. The other is the machine a GitHub job
holds. `--runner` consults five facts that say the job is on a hosted
runner: four in the environment and a fifth in the machine's own
account database, which is what a shell cannot export. It refuses by
naming the fact that fails, and runs the cases in a slot on that
machine. A slot is a sequence, and each case in it gets a home and a
corner of its own while the system under them stays shared. Nothing is
cloned or booted there, and nothing downgrades: a machine that fails a
fact is refused, not quietly run somewhere else.

A scenario says what it needs of its machine with `needs`. Naming
nothing is what every scenario in the tree says today, and it means a
clone of a pinned image. `dirty-ok` says the scenario holds on a
machine somebody else has lived on, which is the one thing a hosted
runner can offer. `drills matrix --for runner` turns the set of
scenarios into the jobs the nightly expands, and both worlds write a
ledger line per scenario so a nightly can join them: green in the stub
world and red in the real one is the real world diverging.

### What the image moves on its own

A law reads a real machine by marking it before the run and again
after, and calling the difference niwa's work. A Mac moves files on
its own, though. Its daemons rewrite caches and logs on their own
timers, and a diff that blamed those on niwa would fail a law on the
wrong machine's behavior. So each image carries a frozen list of what
it moves while nothing of ours is running, in
`drills/churn/<state>.luau`, and a path that moved and is in neither
that list nor `laws/carve.rs` is a red the run never retries: a machine
that moves under a law is a fact about the image, not a flake.

The list is harvested, not written. `drills doctor --churn <state>`
boots the pinned image, settles it, marks it, leaves it alone for five
minutes with one login shell opened and closed and niwa nowhere, then
marks it again; what moved is what goes in the list. macOS wakes its
background work on its own timers, so one five-minute window sees some
of it and not others, and the harvest reads window after window until
one reads nothing new. The list is frozen against the image's pin,
because another image moves other things, and a real-world run refuses
an image whose list nobody has harvested yet.

## Asking the call ledger

Every shim writes one line into the machine's ledger before it acts,
so the ledger is what niwa asked the machine for, in the order it
asked. A scenario queries it:

```lua
expect.calls("brew install broken"):count(1),
expect.calls("killall cfprefsd"):before("killall Dock"),
expect.calls("brew outdated"):unchanged_since(step(3)),
expect.calls():none_since(step(6)),
```

A query is a step like any other and reads the ledger as it stands
when its turn comes, so a query placed after step six sees step six's
calls and nothing later. The pass that judges the laws runs its
injected verbs at step zero, where no query can see them.

A pattern matches whole words from the start of `tool ++ argv`, so it
covers a longer invocation of the same shape. `brew install` covers
`brew install hello broken`, and `hello` covers nothing at all. No
pattern reaches across the boundary between two arguments: a script
passed as `osascript -e` holds its spaces inside one argument, and a
pattern reaches the arguments before it. A pattern whose first word
names no tool in `drills/contracts` is refused before the machine is
built, because a query that can never match asserts nothing. A line
the ledger's own size cap cut is named rather than answered, when it is
a line the query could have been about. The words it lost may be the
words the pattern wanted.

`unchanged_since` counts one pattern and needs one; `none_since` is
about every call and takes none. One predicate, two words, each bound
to its one legitimate reading.

Ordering rests on C11-01. Resource work is program-ordered, and the
only concurrency is the prefetch. An integration test spawns sixteen
shims against a planted machine, holds them at a gate it opens once
all of them are running, and holds the ledger to sixteen whole lines,
so a query never answers from a file a race tore.

## The shell interior

A command a config hands to `exec`, `niwa.run` or `niwa.once` reaches
its tools the way a shell does. `src/exec.rs` spawns `/bin/sh` by
absolute path, so the shell itself never reaches a shim, and every
bare name inside it resolves on `PATH`. A machine's `PATH` leads with
its own `bin`, which holds one shim per inventoried tool, so an
interior tool nothing inventories resolves past that directory to the
real `/usr/bin` or `/bin`. Nothing enforces that. It is the shape of
the machine.

A user command must not name a tool niwa spawns. Such a call would
reach a shim, and the ledger would hold it beside the calls niwa made
with nothing to tell them apart. So the runner reads every command a
scenario's config spells out, and refuses the scenario before its
machine is built when one names such a tool. The day a config wants
the real tool in a user command, that tool earns a `PATH` segment of
its own on the machine.

A tool a config asks for and niwa never spawns gets a contract of its
own, marked `interior = true`. The example config runs `nvim`,
`ssh-keygen` and `rustup` this way. A machine plants a shim for each
like any other, and the ledger holds what the config's command asked.
The guard lets a user command name an interior tool by its bare name:
niwa makes no call of its own to it, so no line in the ledger can be
mistaken for one. Only the bare name resolves to the shim. A path to
the tool reaches the real one, so the guard refuses a path to an
interior tool, such as `/usr/bin/ssh-keygen` or `./nvim`. It also
refuses a command in which any word, with its quotes taken off, is
`PATH` or starts with `PATH=`, such as `PATH=/usr/bin ssh-keygen`,
`env PATH=… ssh-keygen`, `export PA''TH=…` or `unset PATH`. Another
PATH reaches the real tools behind the shims. `unset PATH`, `read
PATH` and `for PATH in` change PATH with no `=`, so the bare word is
refused too. It refuses `hash` where a program's name goes, because
`hash -p` binds a bare name to a path of its own.

Each interior entry cites the config line that reaches it, as
`path.luau:line`. The freeze test holds that line to a command whose
program word, read as the guard reads it, is the tool's bare name,
with words after it that the entry holds. So two entries that swapped
their cites go red, and so does a line that only names the tool as an
argument of another program. An entry of any other tool cites niwa's
own code, and never a config or any other file under
`tests/fixtures/`. Every cite's path is written from the repository
root with no `.`, `..` or empty part, so a path is judged by how it
begins, and a contract that writes one otherwise is refused when it
loads. The beginning and the extension are compared without regard to
case, because the disks the drills run on ignore it.

The guard reads a command the way a shell does. It steps over the
variables a command sets for itself and over a keyword such as `if`,
`then`, `while`, `do` or `!`, and it compares the last component of
the path it lands on, so `brew` and `/opt/homebrew/bin/brew` are one
name. `[` and `[[` are the shell's test commands: the walk stops at
one, so `if [ -f $HOME/x ]; then` names no tool. A wrapper such as
`env`, `nice`, `xargs`, `exec`, `sudo`, `arch`, `caffeinate`, `script`
or `builtin` runs a word after it, and an option of the wrapper's can
take an argument, as in `nice -n 5`. So the guard cannot know which
word the wrapper runs, and it reads every word after a wrapper as one
the wrapper may run. A tool niwa spawns is refused there. So is an
interior tool, by its bare name as well as by a path, because a
wrapper such as `env -i`, `env -P` or `command -p` looks for its
program on a PATH of its own. It refuses a command holding `$(` or a
backquote outright. That is a second command inside the first, and
refusing costs less than a reader that could be wrong.

These rules refuse some honest commands by design. A tool niwa spawns
may not be named in any of them. For an interior tool, write these
instead:

- `command -v <tool>` hands the tool to `command`. Run the tool by its
  bare name in a form its contract holds, or test the path the tool
  is installed at, as in `test -x $HOME/.local/bin/nvim`.
- `env VAR=x <tool>` hands the tool to `env`. Write the assignment in
  front of the tool: `VAR=x nvim`.
- `nohup`, `time` or `exec` in front of the tool hands it to that
  wrapper. Write the tool as the command's own program.
- A command that only reads PATH by name, such as `printenv PATH`, is
  refused with the ones that change it. Write `echo $PATH`.

It reads a `niwa.run` command the way it reads an `exec` command,
because both reach the same shell. A `niwa.once` runs no command of
its own: what its body runs arrives through a `niwa.run`.

A `sh` step can write the config too, so the guard runs again after
every one of them, over every `.luau` file under `~/.config/niwa`.
A module beside `init.luau` is config niwa reads. niwa follows a link
there and the guard does not, so a link anywhere under that directory
is refused. Two configs niwa reads are not read again. A module
`niwa.use` fetched lives in niwa's data directory, outside
`~/.config/niwa`. A config file a `run` step's verb writes, for
example `niwa add`, is read only when a later `sh` step brings the
guard round.

The guard reads a command only when one string literal in parentheses
is the whole argument to `exec` or `run`. Text joined to the literal
with `..` is built at runtime, so that command is refused. In a
backtick literal an interpolation is text the file does not spell out
either. One in an argument hides no program and is allowed. One where
a program's name goes is refused.

The guard catches a mistake in a scenario's config. It is not a
sandbox. A scenario is code, and its author can get round the guard on
purpose. A maintainer's review is what holds that. These are the ways
round it that the guard does not see:

- A shell launcher inside a command, such as `sh -c` or `eval`, runs
  words the guard never reads. So does `.` or `source` of a file. A
  wrapper that runs a launcher, as `env -i sh -c 'nvim'` does, is the
  launcher's case.
- A program the guard does not know as a wrapper, such as `find
  -exec` or `trap`, runs a word the guard reads as an argument.
- A link a hand step lays under another name reaches the real tool
  by a name the guard has no reason to refuse.
- A variable that holds the name `PATH`, as in `export $P=…`, sets
  PATH by a name the guard never sees.
- A Luau escape such as `\n` or `\"` can hide a separator or a quote
  from it.
- A call written `niwa["run"]` is never reached, because the scan
  passes over strings.

A tool nothing inventories resolves to the real one, which is the
shape of the machine above. A call the scan reaches but cannot read is
refused rather than passed over. What it never reads is left to the
review.

## Retiring a shell drill

A scenario that takes a shell drill's ground says which checks it
took, in its own header:

```lua
retires = { "13.5", "13.6" },
residue = {
    { check = "14.3", rows = { "C07-06" }, why = "a wall-clock budget is real-world only" },
},
```

`retires` names one check each, never a range: a range would cover
checks nobody read. `residue` is for a check the scenario tier cannot
make, and it names the claims matrix rows that go on citing it, so a
check left behind is left behind out loud.

`drills retire --all` reads every `check` line in every drill script
and holds the two lists against them. A drill nothing claims is
untouched. A drill some scenario claims part of must be accounted for
whole: a check in neither list is a claim about niwa that is about to
stop being made, and the survey is red until it is one or the other.
`make verify` runs it. A drill file is deleted on a green
`drills retire NN` and never in the commit that claims its checks.

A claim naming a check its drill does not make is a red gate in
`make check` as well, so it is caught before the slow gate runs. A
drill already deleted is judged by neither: its checks were held
against it while it stood, which is the only time they could be.

`drills run --citations json` prints what every scenario cites, what
the laws read on its machine, what it retires and what it leaves
behind, and the checks each drill still makes. The claims matrix's own
checker reads that document. The declared half of it, every scenario's
cites, is read from the file whatever world ran, so a stub-world
document still names the scenarios only the Mini runs.

## Generated cases

A written scenario proves the thing somebody thought of. A generated
one runs a shape nobody did.

```
drills generate --seed monday --count 8
drills run --generated --seed monday
drills replay target/drills/generated/monday/003-apply-undo-apply.luau
```

`generate` writes files and runs nothing. A batch is a seed and a
count, and the same two write the same bytes on any machine and at any
hour. There is no default seed and no clock: a batch nobody can name
again is a batch nobody can reproduce.

Each case draws its own stream of numbers from the seed, the
generator's version and its own number, so adding a case to a batch
never moves the cases before it. The numbers come from a SplitMix64 in
`drills/runner/src/generate/rng.rs` rather than from a crate: a
generator that changed its value stream between versions would retire
every seed ever written down, and this is a screen of arithmetic we
own. A frozen fixture holds the first case of one seed, so a change to
the grammar is a version bump somebody made on purpose.

`drills/runner/src/generate/pool.rs` is what a case may declare. It is
data: files, a rendered file, a link, a preference domain, Homebrew
formulae, a cask, a service, an npm global, a mise tool, a launchd
agent, a GitHub release. Every one of them is a declaration the drill
world already answers for end to end. Nothing privileged is in the
pool, so no generated case can ask for a password or write outside its
own machine. A case draws two to six of them without replacement and
declares them in the order they came out.

Then it runs a sequence of verbs: apply, apply twice, plan and apply,
apply and undo, apply and undo and apply, or an apply interrupted and
carried on. A plan or a check stands only where its own exit is known.
That is on a machine nothing has applied to, right after an apply that
converged, or right after the hand that drifted the machine. Anywhere
else the exit would be a guess, and a generated case has nobody to
correct one. `niwa check` reads the config rather than the machine, so
it exits 0 whether or not anything drifted underneath it.

A case that declares something the lockfile pins updates before it
applies. A case killed mid-apply is frozen at the first call one of
its declarations makes, which is the run's own preamble plus what niwa
read on the way in. A case that declares a release is never killed:
niwa prefetches a pending download off the main thread, and the
numbers those calls take are not the run's to promise.

**A generated case cites nothing.** `drills run --generated` prints no
citation block and refuses `--citations`. A citation is evidence
somebody can re-run, and a file under `target/` written from a
rotating seed is not that. A generated case that finds a real failure
is copied into `drills/scenarios/`, given a name and its cites, and
hand-written from then on. One of the scenarios there arrived that
way, and it says so at the top of its file.

`make drills` and `make verify` run one frozen batch, `--seed stone
--count 8`. The seed does not rotate. A red that depended on the day
it ran would be a red nobody could reproduce. This seed is pinned for
the shapes it draws rather than for the word. Its eight cases reach
every verb the grammar offers, and another word re-rolls all eight,
so changing it is a deliberate act.

A filtered run skips the batch. A filter names the one scenario a
person is working on, and the batch takes no filter.

A failure keeps its machine like any other, and the case file is
copied into it as `drill/scenario.luau`: the batch itself lives under
`target/`, which the next `cargo clean` takes away.

## Harvesting the contracts

`drills harvest <dir>` writes the contracts' raw material. It runs
the one shell drill left, drill 14, with the shim standing in for each
tool on the drill's own PATH, records what niwa asked for, and writes
a summary and one `<tool>.luau.proposed` per tool into the directory
named. A proposal is not a contract: a person names each entry, cites
the niwa code that makes the call, and decides which words are
placeholders.

Drill 14 applies two hundred files, and its config runs no command. So
the harvest sees four shapes, the calls niwa makes to name the machine
and read its system, and it cannot see a call a config's command makes.
A drill that recorded nothing is named, because an empty trace is how
a broken interposition looks. The summary also lists the entries the
drill never reached. With one drill that is almost every entry, so the
list does not mark dead inventory.

`drills harvest --check` writes nothing and answers one question: does
a contract hold every shape the drill produced? A shape no contract
holds is a refusal. It also reads `install.sh` and holds every tool the
installer names to a contract entry, or to the shell's own kit. `make
verify` runs the check.

What holds the rest is each scenario. A scenario's machine holds its
own ledger to the same question after its last step, so a call niwa
makes to an inventoried tool in a shape no contract holds is red. A
tool a config's command reaches gets an interior contract, citing the
config line, like the three the example config reaches. A tool nothing
inventories resolves past the shims to the real one, as
[The shell interior](#the-shell-interior) sets out, and no ledger
holds that call.

## Time knobs

Three environment variables shorten niwa's clock for a test. None is
part of the tool's interface, and nothing outside the testing tiers
sets one.

- `NIWA_DEADLINE_CAP` holds every child process to at most the
  duration it names, for example `5s`. A batch install is allowed
  thirty minutes and an editor session a day, so a test that proves
  niwa survives a wedged tool needs a shorter clock. The cap only
  ever shortens a deadline. Two paths are out of its reach: the `stty`
  call that gives a terminal its echo back, and the `$EDITOR` session
  an edit opens. A cap short enough to kill either would leave a shell
  typing blind or an editor closed mid-edit, which is damage to the
  person's own work rather than a timeout, so neither waits under it.
  `src/util/proc.rs` reads the variable.
- `NIWA_PROGRESS_EVERY` sets the seconds between progress lines on a
  run whose output is not a terminal. `src/verbs/apply.rs` reads it.
- `NIWA_SCRIPT_CAP` shortens the clock a config's own code runs on,
  which is ten seconds by default. The execute pass is out of its
  reach: that pass has a clock of its own, two hours wide, because
  the installers it drives take minutes. A drill proving those two
  clocks are separate shortens this one below the time an installer
  takes and watches the installer land anyway. `src/luau/mod.rs`
  reads the variable, and the cap only ever shortens.

A released niwa ignores both caps. Outside a debug build neither
`NIWA_DEADLINE_CAP` nor `NIWA_SCRIPT_CAP` can shorten a deadline, so no
environment variable turns `niwa check` into a rubber stamp. The drills
run the debug binary, which is where the caps still bite.
`NIWA_PROGRESS_EVERY` a release binary reads like any other build. All
three are named on the tool's env-var page in `site/src/data/env.ts`,
and nothing outside the testing tiers sets one.

`drills/contracts/knobs.luau` names all three, with the code that
reads each and the value a scenario machine sets. The runner reads
that file for the environment it builds, so the list and the machines
cannot disagree, and a cite that stops resolving is a red gate. A
knob with no value there is set by no machine on its own: a scenario
that wants it names it and its value in its own header.

## Subprocess coverage

Integration tests clear the environment before spawning the binary.
The helpers pass `LLVM_PROFILE_FILE` back through, so an instrumented
child writes its profile where `cargo llvm-cov` expects it instead of
littering `default_*.profraw` into the working directory, and the
coverage report sees the code that only the spawned binary exercises.
Drills inherit the variable from the calling shell for the same
reason, and the scenario runner passes it to every niwa it spawns.

## Coverage, and what stays uncovered on purpose

`make coverage` merges the testing tiers, the cargo tests, the drill
and the scenarios, over one instrumented binary; the scenarios carry
most of the verb coverage, so a report without them reads falsely
thin. The runner's own lines are left out of the report: they measure
the harness, not niwa.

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
  the verb's one honest refusal is tested, and the fetch-verify-swap
  it would do is not written.
- **Narrow-terminal reflow.** Truncation keeps the tail of a path and
  wide characters count by columns (both unit-tested); reflowing prose
  to a narrow width is not implemented at this version, so there is
  nothing further to cover.
- **`once` under interruption.** The marker lands after the body, so
  a run killed between the two repeats the body on the next apply:
  at-least-once, stated in the API docs. Driving a kill into that
  window is timing-dependent. No scenario drives it, and no person
  could time a kill to it by hand.
- **Custom `reverse` through undo.** Validated at definition,
  journaled irreversible by name; the handler is not driven from undo
  at this version, because undo runs without a Lua VM.
- **Tool-internal behavior in the stub world.** A contract models
  niwa's assumptions about a tool, never the tool itself. A claim
  that lives inside a tool is the real world's: whether launchd
  spawns the agent, whether the archive unpacks. The scenario that
  makes one says `only = "real"` in its header.
