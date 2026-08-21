//! What a generated case may declare.
//!
//! The pool is data. Every entry is a declaration the drill world
//! already answers for end to end: the tools it reaches are
//! inventoried, the receipts it leaves are the ones the contracts
//! lay, and nothing in it touches the developer's machine. A kind
//! niwa can only do with a password, or one no contract covers, is
//! not here and is not drawn.

/// One declaration a case may draw, and everything the emitter needs
/// to write it down.
pub struct Declaration {
    /// The word a case's shape line and file name use for it.
    pub shape: &'static str,
    /// The config it contributes, in program order among its own
    /// lines.
    pub body: &'static str,
    /// The directories a machine that already lives with this
    /// declaration has. A lived-in machine gets them by hand, the way
    /// the hand-written scenarios make theirs.
    pub rooms: &'static [&'static str],
    /// Does what this resolves to today belong in the lockfile? Such
    /// a declaration is a doctor failure until `niwa update` has
    /// pinned it, so a case that draws one updates first.
    pub pins: bool,
}

/// Where Homebrew keeps its formulae and its casks on this machine.
const CELLAR: &str = "$HOMEBREW_PREFIX/Cellar";
const CASKROOM: &str = "$HOMEBREW_PREFIX/Caskroom";
/// Where every launchd agent on a Mac lives.
const AGENTS: &str = "$HOME/Library/LaunchAgents";

/// Every declaration the generator draws from, in one order that
/// never changes: a seed names positions in this list, so moving an
/// entry moves every batch. Adding one at the end is the cheap
/// change; anything else is a version bump.
pub const POOL: [Declaration; 11] = [
    Declaration {
        shape: "file",
        body: "niwa.file(\"~/.drill-file\", { content = \"a line the case wrote\\n\" })",
        rooms: &[],
        pins: false,
    },
    Declaration {
        shape: "file.rendered",
        body: "niwa.file(\"~/.drill-rendered\", {\n\
               \tcontent = niwa.render(\"editor={editor} pager={pager}\\n\",\n\
               \t                      { editor = \"nvim\", pager = \"less\" }),\n\
               })",
        rooms: &[],
        pins: false,
    },
    // A link points into the config repo, so the machine has the
    // directory it points at before the link is made.
    Declaration {
        shape: "link",
        body: "niwa.link(\"~/.drill-link\", { to = \"@self/drill-linked\" })",
        rooms: &["$HOME/.config/niwa/drill-linked"],
        pins: false,
    },
    Declaration {
        shape: "defaults",
        body: "niwa.defaults(\"dev.drill.settings\", { keep = true, size = 12 })",
        rooms: &["$HOME/Library/Preferences"],
        pins: false,
    },
    Declaration {
        shape: "brew.formula.hello",
        body: "niwa.brew.formula \"hello\"",
        rooms: &[CELLAR],
        pins: false,
    },
    Declaration {
        shape: "brew.formula.tree",
        body: "niwa.brew.formula \"tree\"",
        rooms: &[CELLAR],
        pins: false,
    },
    Declaration {
        shape: "brew.cask",
        body: "niwa.brew.cask \"font-jetbrains-mono\"",
        rooms: &[CASKROOM],
        pins: false,
    },
    // Declaring the service declares the formula behind it, so the
    // machine needs both of Homebrew's rooms and launchd's own.
    Declaration {
        shape: "brew.service",
        body: "niwa.brew.service \"redis\"",
        rooms: &[CELLAR, AGENTS],
        pins: false,
    },
    Declaration {
        shape: "npm.global",
        body: "niwa.npm.global \"json\"",
        rooms: &["$HOME/.npm-global/lib/node_modules"],
        pins: false,
    },
    Declaration {
        shape: "mise.tool",
        body: "niwa.mise.tool { jq = \"latest\" }",
        rooms: &["$HOME/.local/share/mise/installs"],
        pins: true,
    },
    Declaration {
        shape: "service",
        body: "niwa.service {\n\
               \tlabel    = \"dev.drill.agent\",\n\
               \tprogram  = { \"/usr/bin/true\" },\n\
               \tinterval = \"15m\",\n\
               }",
        rooms: &[AGENTS],
        pins: false,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    /// A shape names one entry, and the file names a case carries are
    /// made of shapes.
    #[test]
    fn every_entry_has_a_shape_of_its_own() {
        let mut shapes: Vec<&str> = POOL.iter().map(|held| held.shape).collect();
        shapes.sort_unstable();
        let named = shapes.len();
        shapes.dedup();
        assert_eq!(shapes.len(), named);
    }

    /// A shape lands in a file name, so it holds nothing a path
    /// cannot: lower-case words and the dots between them.
    #[test]
    fn a_shape_is_a_word_a_file_name_can_hold() {
        for held in &POOL {
            assert!(
                held.shape
                    .chars()
                    .all(|letter| letter.is_ascii_lowercase() || letter == '.'),
                "{}",
                held.shape
            );
        }
    }

    /// The whole config a case writes is drawn from here, so a kind
    /// that needs a password would reach the developer's own machine
    /// through a drill. None is in the pool, and this is what says so.
    #[test]
    fn nothing_in_the_pool_needs_a_password() {
        for held in &POOL {
            for privileged in [
                "niwa.hosts",
                "niwa.login_shell",
                "niwa.hostname",
                "privileged",
            ] {
                assert!(!held.body.contains(privileged), "{}", held.shape);
            }
        }
    }
}
