--!strict
-- Type definitions for drill scenario files.
--
-- An editor's Luau language server reads this to complete and check a
-- scenario as it is typed. No gate runs one, though: the runner never
-- executes this file, and no luau-analyze passes over drills/. What
-- holds a scenario to these types is `scenario.rs`, which reads the
-- table the file returns and refuses an unknown word. The vocabulary
-- lives there, in Rust, and this file mirrors it. A mirror that drifts
-- is what `dialect.rs` catches, holding the two together on every
-- `make check`.

-- One step. The runner reads the tag; a scenario never does.
export type Step = { kind: string }

-- One turn of a pty conversation: wait for text, or answer it.
export type Turn = { kind: string }

-- Where a run is killed: after the nth call it makes to a tool the
-- machine inventories.
export type Call = { kind: string }

-- `exit` defaults to 0. `deadline` is a duration, for example "30s".
-- `snapshot` names a file under drills/snapshots. `tty` drives the
-- conversation on a real pseudo-terminal, and `tty = false` runs on
-- plain pipes instead, for a scenario about what a run with no
-- terminal prints. `contains` and `lacks` hold the screen to text a
-- snapshot cannot: two hundred progress lines, each with a clock in
-- it. `~/` inside a needle is the machine's own home, which is a
-- fresh temporary directory no scenario can spell, and `[version]` is
-- the version this repository publishes. `stdin` is what the
-- run reads on its own input, for a verb that takes a secret there
-- rather than in an argument; a run reads that or a terminal, never
-- both. `kill` freezes the run's next call and kills the run there;
-- it stands alone, because a run that never ended has no exit code,
-- no whole screen and no turns to take.
export type RunOptions = {
	exit: number?,
	deadline: string?,
	snapshot: string?,
	tty: ({ Turn } | boolean)?,
	stdin: string?,
	contains: { string }?,
	lacks: { string }?,
	kill: Call?,
}

-- What the installer is told. Every key is optional, because the
-- installer told nothing is the one a person runs from the line the
-- site prints. `version` and `base` are `NIWA_VERSION` and
-- `NIWA_RELEASE_BASE`.
--
-- `base` takes a URL, reached as written. The one word that is not a
-- URL is `drills:release`, which is the release this run serves out
-- of the binary under test: it holds the port the run took, so it is
-- the one address a scenario cannot spell. A scenario that names it
-- and no version installs the version that binary reports.
--
-- `args` is what follows `sh -s --` on the line a person runs, for
-- example `{ "--config", "github:you/dotfiles" }`. A leading `~/` in an
-- argument is the machine's home, as a shell expands it, and a `~/`
-- anywhere else in the word reaches the installer as written.
--
-- `tty` reads as it does on a run. The installer walks on with a
-- terminal and prints the steps without one, and it decides which by
-- opening `/dev/tty`. `tty = false` on a stub machine runs it with no
-- controlling terminal at all, which is what `curl | sh` gives a
-- person in a shell with none and in CI, so `/dev/tty` does not open
-- whether or not the runner itself has a terminal. A machine at the
-- far end always has one: the runner reaches it over ssh, which gives
-- every command a terminal. So a real-world scenario whose machine
-- already holds a config answers the walk's question, or the
-- installer waits for an answer nobody is there to give.
--
-- `exit` defaults to 0, and an installer that refuses as the scenario
-- expects has not failed the step. `contains` and `lacks` hold its
-- screen as they do a run's; on pipes that is stdout, then stderr.
export type InstallOptions = {
	version: string?,
	base: string?,
	args: { string }?,
	tty: ({ Turn } | boolean)?,
	exit: number?,
	contains: { string }?,
	lacks: { string }?,
}

-- Assertions about one path. `~` resolves inside the scenario's home,
-- in the path and in a needle alike. `exists` takes a file, a link or
-- a directory; `dir` takes only a directory, for a path something else
-- opens files inside. `contains` and `lacks` read the file's own text,
-- which is where an expanded path lands: niwa writes one wherever
-- launchd has to run it. `mode` is the permission bits, spelled the
-- way `stat` spells them.
export type FileAssertion = {
	exists: (self: FileAssertion) -> Step,
	absent: (self: FileAssertion) -> Step,
	dir: (self: FileAssertion) -> Step,
	mode: (self: FileAssertion, mode: string) -> Step,
	contains: (self: FileAssertion, needle: string) -> Step,
	lacks: (self: FileAssertion, needle: string) -> Step,
}

-- Assertions about everything under one directory. An archive names
-- its files by the digest of what is in them, so a scenario asks the
-- tree rather than a path it cannot spell.
export type TreeAssertion = {
	holds: (self: TreeAssertion, needle: string) -> Step,
	lacks: (self: TreeAssertion, needle: string) -> Step,
}

-- One question about the ordered call ledger, answered from the
-- ledger as it stands at this step. A pattern matches whole words
-- from the start of `tool ++ argv`, so `brew install` covers `brew
-- install hello` and `hello` covers nothing. `unchanged_since` counts
-- one pattern and needs one; `none_since` is about every call and
-- takes none.
export type CallAssertion = {
	count: (self: CallAssertion, times: number) -> Step,
	before: (self: CallAssertion, other: string) -> Step,
	unchanged_since: (self: CallAssertion, window: Window) -> Step,
	none_since: (self: CallAssertion, window: Window) -> Step,
}

-- One way a tool can be wrong.
export type Behavior = { how: string }

-- The steps a behavior covers. `step(n)` is the only window there is,
-- and it is not optional: a wounded world that never heals proves
-- nothing about recovery.
export type Window = { kind: string }

-- One tool wounded. The behavior sits in the array part; `during`
-- says which step it covers.
export type Wound = {
	during: Window,
	[number]: Behavior,
}

-- The machine, keyed by tool name. Each key is checked against
-- drills/contracts, and each verb against that tool's entries.
export type World = { [string]: Wound }

-- The environment variables this scenario's machine sets on top of
-- the ones every machine sets. Each name is checked against
-- drills/contracts/knobs.luau.
export type Knobs = { [string]: string }

-- One check a scenario leaves behind with its shell drill, and why.
-- `rows` names the matrix rows still waiting on that check, so a row
-- that lost its citation is a red gate.
export type Residue = {
	check: string,
	rows: { string },
	why: string,
}

-- What a scenario needs of the machine it runs on.
--
-- `dirty-ok` says it holds on a machine somebody else has already
-- lived on, which is what a hosted runner is. `pristine` is what a
-- scenario that names nothing gets: a clone of a pinned image.
-- `macos-26` and `macos-15` narrow which runner a `dirty-ok` scenario
-- goes to; naming one without `dirty-ok` changes nothing.
-- `intel` sends it to the Intel runner and nowhere else.
-- `multi-machine` needs more than one machine at once, which no
-- runner offers.
export type Need =
	"dirty-ok" | "pristine" | "macos-26" | "macos-15" | "intel" | "multi-machine"

export type Header = {
	name: string,
	cites: { string },
	base: string,
	only: ("stub" | "real")?,
	needs: { Need }?,
	knobs: Knobs?,
	wounds: World?,
	retires: { string }?,
	residue: { Residue }?,
	machines: { string }?,
	steps: { Step },
}

-- The header. `name` is the file's stem, `cites` names claims matrix
-- rows, `base` is the machine the scenario starts from, `only` is the
-- one world it runs in when it runs in one, `knobs` are the clocks
-- this machine shortens,
-- `wounds` is how that machine misbehaves. `retires` names the
-- shell-drill checks this scenario takes over, one check each and
-- never a range; `residue` names the ones it cannot.
--
-- A scenario that names no `only` runs in both worlds, and each world
-- writes its own ledger line for it. Joining the two lines is what
-- tells a real machine diverging from a scenario that is broken
-- outright. A scenario that cannot answer in one of the worlds names
-- the other one.
--
-- `needs` is what the scenario asks of that machine. A scenario that
-- names nothing runs where every scenario has always run, so putting
-- one on a machine somebody else has lived on is said out loud too.
--
-- `machines` names the stub machines the scenario stands, each a whole
-- machine with a home, a ledger and a journal of its own. The one
-- thing they share is the remotes directory, which is upstream to all
-- of them. Each answers to its own name and hardware id. A scenario
-- that names none runs on one machine, named `drillhost`. One that
-- names two or more puts every step inside `on`. Machines stand only
-- in the stub world, and a scenario that declares them wounds no tool
-- and kills no run.
declare function scenario(header: Header): Header

-- The machine the scenarios run against. Naming it is what pins the
-- scenario to the stub world.
declare function stub(world: World): World

-- The steps a behavior covers.
declare function step(number: number): Window

-- Where in a run's own progress something happens. `at.step(n)` is
-- after the nth call the run made to a tool the machine inventories,
-- which is the one place a scenario can name that the machine itself
-- can see. niwa reads the terminal's width and gathers the machine's
-- facts before it reaches any resource, and those are calls too.
declare at: {
	step: (number: number) -> Call,
}

-- The ways a tool can be wrong. `slow` takes the time it wastes, for
-- example "1600ms"; the rest are told by their names.
declare behavior: {
	slow: (duration: string) -> Behavior,
	hold_lock: () -> Behavior,
	garbage: () -> Behavior,
	deny: () -> Behavior,
	hang: () -> Behavior,
}

-- `on_<verb>` binds every entry of a tool whose shape starts with
-- that verb, with a dash in the contract written as an underscore
-- here. The runner makes the word from the verb inside it, so one is
-- declared below for each verb a scenario uses.
declare function on_install(wound: Wound): Wound
declare function on_find_generic_password(wound: Wound): Wound

-- Run a niwa verb. Bare it asserts exit 0; called with options it
-- asserts what they say.
declare function run(command: string): Step & ((RunOptions) -> Step)

-- Run `install.sh` on the machine, the way a person runs it. It
-- carries no hand mark: what the installer asks the machine for is
-- held to the contracts like every call niwa makes, and
-- `expect.calls` counts it.
declare function install(options: InstallOptions): Step

-- Answer a prompt. The keys reach the pty followed by a newline.
declare function send(keys: string): Turn

-- Wait for text on the pty, and assert about paths and calls.
declare expect: ((text: string) -> Turn) & {
	file: (path: string) -> FileAssertion,
	tree: (path: string) -> TreeAssertion,
	calls: (pattern: string?) -> CallAssertion,
}

-- Run the steps inside on one of the machines the header declares.
-- It takes a list of one or more steps, never a single step bare and
-- never a step under a key.
-- Step numbers count across every `on`, so a window reads as written,
-- and `expect.calls` inside one reads that machine's own ledger.
declare function on(machine: string): ({ Step }) -> Step

-- Write the config on the machine before the steps that need it.
-- `config` writes one `init.luau`. `fixture` lays every file of
-- `tests/fixtures/<name>` under `~/.config/niwa`, and the guard reads
-- every module in it when the scenario loads. It lays them over what
-- stands: a file already there that the fixture does not hold stays.
-- File modes do not travel; every file lands with a new file's mode.
declare given: {
	config: (source: string) -> Step,
	fixture: (name: string) -> Step,
}

-- One command the scenario runs on the machine by its own hand: make
-- a declaration true, or drift one. It runs under the machine's own
-- environment, with no terminal, and it reads no input. A tool it
-- reaches is marked in the call ledger as the scenario's own, so no
-- `expect.calls` counts it as a call niwa made.
declare function sh(command: string): Step
