# Contracts

One Luau file per tool. Each holds every invocation niwa makes of that
tool, the niwa code that makes it, and the answer it gets. The file's
stem is the tool's name, and a machine links that name to the shim,
which answers from here.

## The file that names no tool

`knobs.luau` holds no invocation. It lists the environment variables
every scenario machine runs niwa under, each with the niwa code that
reads it, so a knob is cited and frozen the way an entry is. A file
with no entries answers nothing, and nothing on a machine links to
it.

## The installer's tools

`install.sh` is not niwa, and every tool it spawns has a file here all
the same. It is the first thing a person runs, and a scenario that ran
it against the developer's own `curl` and `git` would be proving day
one against the developer's own network. Those entries cite
`install.sh:<line>` rather than `path:symbol`, because a shell script
has no symbols; the freeze test holds the line to still naming the
tool.

The boundary is the shell's own kit. `cat`, `chmod`, `grep`, `mkdir`,
`mktemp`, `mv`, `printf`, `rm`, `sleep` and `tee` have no file here.
The installer reaches those to move its own temporary directory
around, not to ask the world for anything, and a machine resolves each
of them past the shims to the real one in `/bin` or `/usr/bin`. The
list lives in `drills/runner/src/harvest.rs` as `INTERIOR`, and
`drills harvest --check` reads `install.sh` and refuses any tool in
neither place.

## What a real tool's own children are

The ledger holds niwa's direct surface and nothing under it. On a real
machine every tool is a symlink to the shim, and the shim writes the
call down and hands it to the real tool with the shim directory taken
off the PATH first. So `curl` runs as itself, and whatever `curl` or
`git` spawns resolves past the machine's shims to the real tool and
writes no line at all.

That is the same mechanism the harvest uses, and it is why a contract
covers the invocations niwa makes rather than every process a machine
ran. `drills/runner/src/shim.rs` holds it, in `pass` and `without`,
with the test that says the handed-back PATH no longer names the
machine's own bin.

## The tool the machine's own program answers for

`git.luau` answers no call itself. Its `forward` names `/usr/bin/git`
and the environment it runs under, and every entry is
`forwarded = true`. A call niwa makes outside a hand step must still
match exactly one entry, so that surface stays closed and cited. While
a hand step runs, every git call is handed on with any argv and no
entry read, and that includes every call of a niwa the hand step
starts. Either way the shim hands the call to the real git with the
shim directory off the PATH, the way it does on a real machine.

A config repository is files, and the stub world reads it with the
program the real world uses. A canned git could not say that a tree an
edit dirtied is dirty, or count the commits a stamp trails the head
by. The environment in the contract sets these:

- `GIT_CONFIG_NOSYSTEM` and `GIT_CONFIG_GLOBAL=/dev/null`, so neither
  the system's config nor the person's is read.
- `protocol.allow=never` with `protocol.file.allow=always`, so every
  transport but a local file is refused. A local path and a `file://`
  URL are allowed. https, ssh and the rest are refused in git's own
  words, before any connection.
- `url.file://{remotes}/.insteadOf=https://github.com/`, so a
  repository exists upstream when a hand step laid it in the remotes
  directory. `{remotes}` is that directory. It stands beside the
  machine's root, outside every root a mark walks, and every machine
  of one scenario shares it. A hand step finds it as
  `$NIWA_DRILL_REMOTES`. Any other https URL is refused.
- `GIT_CEILING_DIRECTORIES={root}/..`, so a call from the machine's
  root or under it looks for a repository no higher than the root.
  git always reads the directory a call stands in and never climbs
  into a ceiling, so the ceiling is the root's parent: a hand step
  stands in the root itself. That parent is the scenario's ground, a
  temporary directory holding each machine's root and the remotes,
  and it may sit inside a repository. A call from a root, from under
  it or from the remotes that is in no repository fails rather than
  answering for the one outside. git resolves the ceiling's links and
  its `..` before it compares, so `/tmp` and `/private/tmp` name one
  place.
- A pinned identity and pinned dates, with signing off, so a commit of
  the same bytes has the same hash on every run.

The settings travel as `GIT_CONFIG_COUNT` with numbered pairs, which
git reads as config given on its own command line. A hand step that
runs `git` reaches the same shim, and its call is handed on whatever
its argv, under the same environment. A hand step that runs
`/usr/bin/git` by path gets none of this.

The environment does not hold a hand step back. A hand step can clone
any local path, set its own `protocol.<name>.allow` on git's command
line, or export a `GIT_*` variable the contract does not set. A
scenario file is code a maintainer reviews, and that review is what
holds a hand step.

`/usr/bin/git` needs the developer tools. Without them it opens an
installer dialog rather than answering. `drills doctor` reports
missing tools when a person runs it. No gate runs the doctor.

## The tools a config asks for

`nvim.luau`, `ssh-keygen.luau` and `rustup.luau` say
`interior = true`. niwa never spawns these tools. The example config
runs them through `niwa.run` and a custom kind's `exec`, and the shell
those start finds the shim on the machine's PATH. Each entry cites the
config line that reaches it, `tests/fixtures/example/modules/dev.luau`
and a line number, and the freeze test holds that line to a command
whose program is the tool's bare name, with words the entry holds. A user
command may name an interior tool by its bare name, which resolves to
the shim. The guard refuses a path to it, a wrapper in front of it, and
a tool niwa spawns itself. `docs/testing.md` lists what else it
refuses and the ways round it that it does not see.

`rustup` answers for state. An add lays a file under
`~/.rustup/drill`, and the list answers by whether that file stands,
so the custom kind's check reads what its apply did. The state is on
the machine, where a law reads it, and never in the shim.

## The tool that has no contract

The editor has no file here and can never have one. `src/verbs/pull.rs`
runs whatever `$EDITOR` names, so the tool is the reader's own choice
and no argv shape can hold it. A scenario that opens the editor reaches
a name nothing inventories, and the shim refuses it.

A tool a user command names is different: it can have a contract, and
it needs one. `docs/testing.md` says which shapes the drills reach
that way.
