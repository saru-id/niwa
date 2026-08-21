//! `drills/images.luau`: the images a real-world drill is allowed to
//! run on, read under the same strict Luau a contract is read under.
//!
//! A base state names one image and nothing else. A scenario says
//! which base state it wants; this file says what that state is made
//! of, and no run ever clones an image nobody wrote down here.
//!
//! An image from a registry is pinned by its digest, which is the
//! whole image. An image built on this computer has no digest to pin,
//! so it is pinned by a stamp its recipe leaves inside the guest. The
//! stamp is what a boot compares; this file is what it is compared
//! against.

use std::collections::BTreeSet;
use std::path::Path;

use mlua::Table;

use crate::luau;

/// Where the pins live, from the repository root.
pub const FILE: &str = "drills/images.luau";

/// Where a derived image's recipe leaves its stamp inside the guest.
///
/// It is under `/etc` rather than in a home directory because a home
/// is what the scenarios move, and a pin a scenario could rewrite is
/// no pin.
pub const STAMP: &str = "/etc/niwa-drill-image";

/// One base state, and the image it is.
pub struct Image {
    /// The word a scenario's `base` names.
    pub state: String,
    /// The image as tart knows it, without any digest.
    pub reference: String,
    /// The digest that is the whole pin, for an image from a
    /// registry.
    pub digest: Option<String>,
    /// The state this one is built from, for a derived image.
    pub base: Option<String>,
    /// The script that builds it, from the repository root.
    pub recipe: Option<String>,
    /// The account the runner reaches the guest as.
    pub user: String,
    /// What that account takes on the one connection that answers a
    /// prompt. The runner uses it once, to put a key of its own into
    /// the guest; everything after it is key-only.
    pub password: String,
    /// The build the guest reports.
    ///
    /// It is absent until a witness boot has read one. Nothing on
    /// this side of a boot can know it, and a number nobody read is
    /// not a pin.
    pub build: Option<String>,
    /// The frozen list of paths this image moves on its own, under
    /// `drills/churn/`. The list is harvested from a boot, so the
    /// name is here before the file is.
    pub churn: String,
}

impl Image {
    /// The name tart knows this image by.
    ///
    /// A digest is the pin, so it is part of the name: asking tart for
    /// the bare reference would take whatever the registry last
    /// tagged.
    pub fn name(&self) -> String {
        self.digest.as_ref().map_or_else(
            || self.reference.clone(),
            |digest| format!("{}@{digest}", self.reference),
        )
    }
}

/// Every base state, in file order.
pub struct Images(Vec<Image>);

impl Images {
    pub fn load(repo: &Path) -> Result<Self, String> {
        let path = repo.join(FILE);
        let source = std::fs::read_to_string(&path)
            .map_err(|error| format!("{} could not be read: {error}", path.display()))?;
        let held = Self(read(&source)?);
        held.sound(repo)?;
        Ok(held)
    }

    pub fn all(&self) -> &[Image] {
        &self.0
    }

    pub fn state(&self, named: &str) -> Option<&Image> {
        self.0.iter().find(|held| held.state == named)
    }

    /// The digest that pins one base state.
    ///
    /// An image from a registry is its own digest. An image built
    /// here has none, so what pins the operating system inside it is
    /// the digest of the base it was built from: the recipe adds
    /// software and changes no part of macOS.
    pub fn pinning(&self, image: &Image) -> Option<String> {
        if let Some(digest) = &image.digest {
            return Some(digest.clone());
        }
        self.state(image.base.as_deref()?)?.digest.clone()
    }

    /// What a derived image's guest stamp has to hold: the digest of
    /// the recipe that built it, and the digest of the image it was
    /// built from.
    ///
    /// Both halves matter. A recipe that changed makes a different
    /// machine, and so does the same recipe over a newer base.
    pub fn stamp(&self, repo: &Path, state: &str) -> Result<String, String> {
        let image = self
            .state(state)
            .ok_or_else(|| format!("{FILE} pins no base state called \"{state}\""))?;
        let recipe = image
            .recipe
            .as_ref()
            .ok_or_else(|| format!("{state} is pinned by its digest and leaves no stamp"))?;
        let held = std::fs::read(repo.join(recipe))
            .map_err(|error| format!("{recipe} could not be read: {error}"))?;
        let base = image
            .base
            .as_ref()
            .and_then(|named| self.state(named))
            .and_then(|held| held.digest.as_ref())
            .ok_or_else(|| format!("{state} names no base with a digest"))?;
        Ok(format!("recipe sha256:{}\nbase {base}\n", digest(&held)))
    }

    /// What no single entry can say for itself: that the states are
    /// distinct, and that every derived one is built from a base this
    /// file pins by digest and by a recipe that is here.
    fn sound(&self, repo: &Path) -> Result<(), String> {
        let mut seen = BTreeSet::new();
        for image in &self.0 {
            if !seen.insert(image.state.as_str()) {
                return Err(broke(&format!(
                    "two base states are called \"{}\"",
                    image.state
                )));
            }
        }
        for image in &self.0 {
            let Some(recipe) = &image.recipe else {
                continue;
            };
            if !repo.join(recipe).is_file() {
                return Err(broke(&format!(
                    "{} is built by {recipe}, and that file is not in the tree",
                    image.state
                )));
            }
            let named = image.base.as_deref().unwrap_or_default();
            let Some(base) = self.state(named) else {
                return Err(broke(&format!(
                    "{} is built from \"{named}\", and no base state is called that",
                    image.state
                )));
            };
            if base.digest.is_none() {
                return Err(broke(&format!(
                    "{} is built from {named}, and {named} has no digest to stamp against",
                    image.state
                )));
            }
        }
        Ok(())
    }
}

/// The vocabulary an images file runs in: a list, and the entries in
/// it. Each word hands back the plain table it was given, and all the
/// checking is here in Rust.
fn read(source: &str) -> Result<Vec<Image>, String> {
    let raised = |error: mlua::Error| broke(&error.to_string());
    let lua = luau::interpreter("images").map_err(raised)?;
    let words = lua.create_table().map_err(raised)?;
    for word in ["images", "image"] {
        words
            .set(
                word,
                lua.create_function(|_, held: Table| Ok(held))
                    .map_err(raised)?,
            )
            .map_err(raised)?;
    }
    let environment = luau::environment(&lua, words, "images").map_err(raised)?;
    let listed: Table = lua
        .load(source)
        .set_name("@images.luau")
        .set_environment(environment)
        .call(())
        .map_err(raised)?;
    let mut held = Vec::new();
    for image in listed.sequence_values::<Table>() {
        held.push(one(&image.map_err(|error| {
            broke(&format!("an image is not an image: {error}"))
        })?)?);
    }
    if held.is_empty() {
        return Err(broke("no base state is pinned, so no scenario can run"));
    }
    Ok(held)
}

const ID: &str = "images";

fn one(image: &Table) -> Result<Image, String> {
    luau::only(
        image,
        &[
            "state",
            "reference",
            "digest",
            "base",
            "recipe",
            "user",
            "password",
            "build",
            "churn",
        ],
        "an image",
        ID,
    )?;
    let state = luau::text(image, "state", "an image", ID)?;
    let whose = format!("image {state}");
    let word = |key: &str| -> Result<Option<String>, String> {
        image
            .get::<Option<String>>(key)
            .map_err(|error| broke(&format!("{whose}: {key}: {error}")))
    };
    let digest = word("digest")?;
    let recipe = word("recipe")?;
    // An image is one or the other. Both would leave two pins that
    // could disagree, and neither would leave a scenario running on
    // whatever the name last pointed at.
    match (&digest, &recipe) {
        (Some(_), Some(_)) => {
            return Err(broke(&format!(
                "{whose} is pinned by a digest and by a recipe, and an image is pinned one way"
            )));
        }
        (None, None) => {
            return Err(broke(&format!(
                "{whose} is pinned by nothing; name its digest, or the recipe that builds it"
            )));
        }
        _ => {}
    }
    if let Some(digest) = &digest
        && !unmistakable(digest)
    {
        return Err(broke(&format!(
            "{whose} pins \"{digest}\", and a digest is sha256: and sixty-four hex digits"
        )));
    }
    Ok(Image {
        reference: luau::text(image, "reference", &whose, ID)?,
        digest,
        base: word("base")?,
        recipe,
        user: luau::text(image, "user", &whose, ID)?,
        password: luau::text(image, "password", &whose, ID)?,
        build: word("build")?,
        churn: luau::text(image, "churn", &whose, ID)?,
        state,
    })
}

/// Is this the whole digest?
///
/// A short digest reads like a pin and is not one: two images can
/// share a prefix, and the report a person reads would name the one
/// they meant either way.
fn unmistakable(digest: &str) -> bool {
    digest
        .strip_prefix("sha256:")
        .is_some_and(|hex| hex.len() == 64 && hex.chars().all(|held| held.is_ascii_hexdigit()))
}

fn broke(detail: &str) -> String {
    luau::broke(ID, detail)
}

/// sha256, hex, the same digest everything else in the drills uses.
fn digest(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    use std::fmt::Write as _;
    let mut rendered = String::with_capacity(64);
    for byte in sha2::Sha256::digest(bytes) {
        let _ = write!(rendered, "{byte:02x}");
    }
    rendered
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests panic loudly by design")]

    use super::*;

    /// The repository root, as `main.rs` fixes it.
    const REPO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

    fn repo() -> &'static Path {
        Path::new(REPO)
    }

    const WHOLE: &str = "sha256:57a83b1b52f928f5b11b0963927178fd6c4cac52c315279f227c27cc5ab81587";

    fn pinned(body: &str) -> String {
        format!("return images {{\n{body}\n}}\n")
    }

    fn refusal(source: &str) -> String {
        read(source).err().unwrap()
    }

    /// Freeze: the file the drills ship reads, and every derived state
    /// is built from one this file pins by digest, by a recipe still
    /// in the tree.
    #[test]
    fn the_shipped_pins_read_and_hold_together() {
        let images = Images::load(repo()).unwrap();
        assert!(images.state("factory-new").is_some());
        assert!(images.state("lived-in").is_some());
        for image in images.all() {
            assert!(!image.user.is_empty(), "{} names no user", image.state);
            assert!(
                !image.password.is_empty(),
                "{} names no password",
                image.state
            );
            assert!(!image.churn.is_empty(), "{} names no churn", image.state);
        }
    }

    /// A digest is part of the name, because asking tart for the bare
    /// reference takes whatever the registry last tagged.
    #[test]
    fn a_pinned_image_is_named_with_its_digest() {
        let images = Images::load(repo()).unwrap();
        let vanilla = images.state("factory-new").unwrap();
        assert_eq!(
            vanilla.name(),
            format!("ghcr.io/cirruslabs/macos-sequoia-vanilla@{WHOLE}")
        );
        assert_eq!(
            images.state("lived-in").unwrap().name(),
            "niwa-lived-in-sequoia"
        );
    }

    /// The stamp is both halves: a recipe that changed makes a
    /// different machine, and so does the same recipe over a newer
    /// base.
    #[test]
    fn the_stamp_holds_the_recipe_and_the_base_it_was_built_from() {
        let stamp = Images::load(repo())
            .unwrap()
            .stamp(repo(), "lived-in")
            .unwrap();
        assert!(stamp.starts_with("recipe sha256:"), "{stamp}");
        assert!(stamp.contains(&format!("base {WHOLE}")), "{stamp}");
    }

    /// A digest-pinned state leaves no stamp, and says so rather than
    /// answering with one.
    #[test]
    fn a_state_that_needs_no_stamp_has_none() {
        let images = Images::load(repo()).unwrap();
        let refused = images.stamp(repo(), "factory-new").err().unwrap();
        assert!(refused.contains("pinned by its digest"), "{refused}");
        let refused = images.stamp(repo(), "pristine").err().unwrap();
        assert!(refused.contains("no base state"), "{refused}");
    }

    #[test]
    fn an_image_pinned_by_nothing_is_refused() {
        let refused = refusal(&pinned(
            "\timage { state = \"x\", reference = \"y\", user = \"admin\", password = \"admin\", churn = \"x\" },",
        ));
        assert!(refused.contains("pinned by nothing"), "{refused}");
    }

    #[test]
    fn an_image_pinned_twice_is_refused() {
        let refused = refusal(&pinned(&format!(
            "\timage {{ state = \"x\", reference = \"y\", digest = \"{WHOLE}\",\n\
             \t\trecipe = \"drills/images/lived-in.sh\", user = \"admin\", password = \"admin\", churn = \"x\" }},"
        )));
        assert!(refused.contains("pinned one way"), "{refused}");
    }

    /// Two images can share a digest's first bytes, so half a digest
    /// names either of them.
    #[test]
    fn half_a_digest_is_no_pin() {
        let refused = refusal(&pinned(
            "\timage { state = \"x\", reference = \"y\", digest = \"sha256:57a83b1b\",\n\
             \t\tuser = \"admin\", password = \"admin\", churn = \"x\" },",
        ));
        assert!(refused.contains("sixty-four hex digits"), "{refused}");
    }

    #[test]
    fn an_unknown_key_names_itself() {
        let refused = refusal(&pinned(&format!(
            "\timage {{ state = \"x\", reference = \"y\", digest = \"{WHOLE}\",\n\
             \t\tuser = \"admin\", password = \"admin\", churn = \"x\", flavor = \"salt\" }},"
        )));
        assert!(
            refused.contains("unknown key in an image: flavor"),
            "{refused}"
        );
    }

    #[test]
    fn a_file_that_pins_nothing_is_refused() {
        let refused = refusal("return images {}\n");
        assert!(refused.contains("no base state is pinned"), "{refused}");
    }

    /// A derived state has to name a base this file pins by digest:
    /// without one there is nothing for the stamp's second half to
    /// hold.
    #[test]
    fn a_derived_image_needs_a_base_with_a_digest() {
        let held = Images(
            read(&pinned(
                "\timage { state = \"lived-in\", reference = \"y\",\n\
             \t\trecipe = \"drills/images/lived-in.sh\", base = \"nowhere\",\n\
             \t\tuser = \"admin\", password = \"admin\", churn = \"x\" },",
            ))
            .unwrap(),
        );
        let refused = held.sound(repo()).err().unwrap();
        assert!(
            refused.contains("no base state is called that"),
            "{refused}"
        );
    }

    /// A recipe nobody wrote is a state nobody can build.
    #[test]
    fn a_recipe_that_is_not_in_the_tree_is_refused() {
        let held = Images(
            read(&pinned(
                "\timage { state = \"lived-in\", reference = \"y\",\n\
             \t\trecipe = \"drills/images/nothing.sh\", base = \"factory-new\",\n\
             \t\tuser = \"admin\", password = \"admin\", churn = \"x\" },",
            ))
            .unwrap(),
        );
        let refused = held.sound(repo()).err().unwrap();
        assert!(refused.contains("not in the tree"), "{refused}");
    }

    #[test]
    fn two_states_may_not_share_a_name() {
        let held = Images(
            read(&pinned(&format!(
                "\timage {{ state = \"x\", reference = \"a\", digest = \"{WHOLE}\",\n\
                 \t\tuser = \"admin\", password = \"admin\", churn = \"x\" }},\n\
                 \timage {{ state = \"x\", reference = \"b\", digest = \"{WHOLE}\",\n\
                 \t\tuser = \"admin\", password = \"admin\", churn = \"x\" }},"
            )))
            .unwrap(),
        );
        let refused = held.sound(repo()).err().unwrap();
        assert!(refused.contains("two base states"), "{refused}");
    }
}
