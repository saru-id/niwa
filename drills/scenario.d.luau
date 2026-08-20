--!strict
-- Type definitions for drill scenario files.
--
-- A Luau language server reads this as a definitions file; the
-- runner never executes it. The vocabulary the runner installs is
-- written here and nowhere else, so an unknown word is a type error
-- in the editor before it is a runtime error.

-- One step. The runner reads the tag; a scenario never does.
export type Step = { kind: string }

-- One turn of a pty conversation: wait for text, or answer it.
export type Turn = { kind: string }

-- `exit` defaults to 0. `deadline` is a duration, for example "30s".
-- `snapshot` names a file under drills/snapshots. `tty` drives the
-- conversation on a real pseudo-terminal.
export type RunOptions = {
	exit: number?,
	deadline: string?,
	snapshot: string?,
	tty: { Turn }?,
}

-- Assertions about one path. `~` resolves inside the scenario's home.
export type FileAssertion = {
	exists: (self: FileAssertion) -> Step,
	absent: (self: FileAssertion) -> Step,
}

export type Header = {
	name: string,
	cites: { string },
	base: string,
	steps: { Step },
}

-- The header. `name` is the file's stem, `cites` names claims matrix
-- rows, `base` is the machine the scenario starts from.
declare function scenario(header: Header): Header

-- Run a niwa verb. Bare it asserts exit 0; called with options it
-- asserts what they say.
declare function run(command: string): Step & ((RunOptions) -> Step)

-- Answer a prompt. The keys reach the pty followed by a newline.
declare function send(keys: string): Turn

-- Wait for text on the pty, and assert about paths.
declare expect: ((text: string) -> Turn) & {
	file: (path: string) -> FileAssertion,
}

-- Write the config on the machine before the steps that need it.
declare given: {
	config: (source: string) -> Step,
}
