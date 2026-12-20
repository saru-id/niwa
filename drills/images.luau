--!strict
-- The images a real-world drill runs on. One entry per base state.
--
-- A scenario names a base state and nothing more. This file says what
-- that state is: which image, pinned how, which account the runner
-- reaches the guest as, and which frozen list of paths that image
-- moves on its own.
--
-- An image from a registry is pinned by its digest. The digest is the
-- whole image, so a registry that re-tags cannot change what a drill
-- ran on. An image built here has no digest to pin, so it is pinned by
-- the stamp its recipe leaves at /etc/niwa-drill-image: the digest of
-- the recipe, and the digest of the base it was built from. Reading a
-- stamp needs a boot, so `drills doctor` is what compares it and this
-- file is what it is compared against.
--
-- `password` is what that account takes on the one connection that
-- answers a prompt. The runner uses it once, to put a key of its own
-- into the guest, and every connection after it is key-only. It is
-- written down because the image's builders publish it and because a
-- guest lives for one scenario.
--
-- `build` is the build the guest reports. It is absent until a witness
-- boot has read one: nothing on this side of a boot can know it, and a
-- number nobody read is not a pin.
return images {
	-- A Mac out of the box: the Command Line Tools are there, no
	-- package manager, and nothing in the home but what the operating
	-- system put there. xcode-select -p answers on it, so the
	-- installer's trigger-and-wait never runs; the branch that has no
	-- tools waits on an image without them.
	image {
		state = "factory-new",
		reference = "ghcr.io/cirruslabs/macos-sequoia-vanilla",
		digest = "sha256:57a83b1b52f928f5b11b0963927178fd6c4cac52c315279f227c27cc5ab81587",
		user = "admin",
		password = "admin",
		-- Read by the witness boot on 2026-08-21, which is the only
		-- thing that can read one.
		build = "24G720",
		churn = "factory-new",
	},

	-- The machine most scenarios want: the tools and the package
	-- manager already there, so only the two installer scenarios wait
	-- on Apple's servers. It is built once, by hand, from the recipe
	-- named here; drills/images/lived-in.sh says how.
	--
	-- previous-release is not a third image. It is this one with an
	-- older niwa installed by the runner's own setup, so what it
	-- proves is an upgrade and not an image.
	image {
		state = "lived-in",
		reference = "niwa-lived-in-sequoia",
		base = "factory-new",
		recipe = "drills/images/lived-in.sh",
		user = "admin",
		password = "admin",
		-- Read by the witness boot on 2026-08-21. It is the base's
		-- own build: the recipe installs software and updates
		-- nothing.
		build = "24G720",
		churn = "lived-in",
	},
}
