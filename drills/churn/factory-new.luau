--!strict
-- What a factory-new guest moves while nothing else is running.
--
-- The list is harvested. `drills doctor --churn factory-new` boots
-- the pinned image, settles it, marks it, leaves it alone for five
-- minutes with one login shell opened and closed and niwa nowhere,
-- then marks it again. What moved is what is here, and every entry
-- names the part of macOS that moved it.
--
-- It took more than one window. macOS wakes its background activities
-- on their own timers, so a five-minute window sees some of them and
-- not others. It took four windows to close: they read six hundred
-- and fifty-six paths, then fourteen, then one, then two, and the
-- fifth read none. A run that meets a path this
-- list does not name goes red and is never retried, and the path is
-- added here after somebody has read what moves it.
--
-- This is not the carve list. `drills/runner/src/laws/carve.rs` names
-- what niwa is allowed to leave behind and cites a claims matrix row
-- for each; this names what the operating system writes on its own
-- and cites a mechanism. Nothing moves between the two lists without
-- review, and a path that moved and is on neither is red and is never
-- retried: a machine that moves under a law is a fact about the
-- image, not a flake.
--
-- Two places under ~/Library are deliberately absent, because niwa
-- writes to both and a law has to see it: ~/Library/LaunchAgents,
-- where a declared service lands, and ~/Library/Preferences, where a
-- declared user default lands. Nothing moved under the first at all.
-- Under the second, only the Apple daemons' own domains moved, and
-- they are named below one file at a time so that a law can still
-- read the domain a declaration wrote.
return churn {
	-- The image this reading was taken on. A list is a reading of one
	-- machine, and another image moves other things, so a list that
	-- outlived its pin is refused rather than read.
	harvested = harvested {
		image = "ghcr.io/cirruslabs/macos-sequoia-vanilla",
		digest = "sha256:57a83b1b52f928f5b11b0963927178fd6c4cac52c315279f227c27cc5ab81587",
	},

	-- The sandbox stores. macOS makes and rewrites a container per
	-- application, per daemon and per application group as their
	-- agents are woken by launchd, and the script directory beside a
	-- container is made with it. niwa reaches none of them.
	moves { path = "~/Library/Containers/", why = "launchd wakes each app's agent, which writes its own container" },
	moves { path = "~/Library/Daemon Containers/", why = "the same, for a daemon rather than an app" },
	moves { path = "~/Library/Group Containers/", why = "the same, for the group a set of apps shares" },
	moves { path = "~/Library/Application Scripts/", why = "a script directory is made beside each container" },

	-- The caches. helpd rebuilds its index of the installed help
	-- books in the background after a login, which is most of what
	-- moved; the URL caches beside it belong to whichever agent
	-- fetched something.
	moves { path = "~/Library/Caches/", why = "helpd reindexes the help books, and each agent writes its own URL cache" },
	moves { path = "~/Library/HTTPStorages/", why = "the cookie and cache store an agent's URL session keeps" },

	-- The databases the system's own agents keep. Every one of these
	-- is SQLite in write-ahead mode, so its -wal and -shm move
	-- whenever anything reads them at all.
	moves { path = "~/Library/Application Support/AddressBook/", why = "the contacts store, SQLite in write-ahead mode" },
	moves { path = "~/Library/Application Support/Animoji/", why = "the avatar store, SQLite in write-ahead mode" },
	moves { path = "~/Library/Application Support/Knowledge/", why = "knowledgeC, the usage store CoreDuet keeps" },
	moves { path = "~/Library/Application Support/com.apple.spotlight/", why = "Spotlight's list of the applications it indexes" },
	moves { path = "~/Library/Assistant/", why = "the Siri vocabulary donor writes its log per wake" },
	moves { path = "~/Library/Biome/", why = "biomesyncd streams the system's own events to disk" },
	moves { path = "~/Library/DuetExpertCenter/", why = "CoreDuet scores what a person is likely to do next" },
	moves { path = "~/Library/homeenergyd/", why = "the home energy daemon's local cache" },
	moves { path = "~/Library/HomeKit/", why = "the HomeKit vendor metadata the daemon refreshes" },
	moves { path = "~/Library/IdentityServices/", why = "identityservicesd keeps its query store" },
	moves { path = "~/Library/Logs/", why = "each daemon rotates its own log, and a rotated log is named for the minute it was opened" },
	moves { path = "~/Library/Keychains/", why = "the keychain database moves whenever anything reads it; what niwa put in a keychain is read through security, never through this file" },
	moves { path = "~/Library/Messages/", why = "the Messages store and its nickname cache" },
	moves { path = "~/Library/Metadata/CoreSpotlight/", why = "the Spotlight index the guest builds after its first boot" },
	moves { path = "~/Library/Finance/", why = "the Apple Pay ledger financed keeps, SQLite in write-ahead mode" },
	moves { path = "~/Library/Safari/", why = "the password breach store Safari refreshes" },
	moves { path = "~/Library/Shortcuts/", why = "the Shortcuts toolkit refreshes its catalogue of actions" },
	moves { path = "~/Library/Trial/", why = "triald pulls the treatments and namespaces Apple is running" },
	moves { path = "~/Library/UnifiedAssetFramework/", why = "the asset subscription list the OS refreshes" },
	moves { path = "~/Library/Weather/", why = "the weather store, SQLite in write-ahead mode" },

	-- The user preference domains Apple's own daemons own. They are
	-- named one file at a time on purpose: ~/Library/Preferences is
	-- where a declared default lands, and carving the directory would
	-- leave no law able to read one.
	moves { path = "~/Library/Preferences/com.apple.Accessibility.Assets.plist", why = "the accessibility asset daemon records what it checked" },
	moves { path = "~/Library/Preferences/com.apple.amsengagementd.plist", why = "the media engagement daemon records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.appstored.plist", why = "the App Store daemon records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.animoji.plist", why = "the avatar daemon records what it checked" },
	moves { path = "~/Library/Preferences/com.apple.biomesyncd.plist", why = "biomesyncd records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.CloudSubscriptionFeatures.diagnostic.plist", why = "the subscription feature daemon records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.corespotlightui.plist", why = "the Spotlight interface records its own state" },
	moves { path = "~/Library/Preferences/com.apple.DiagnosticExtensions.extensionTracker.plist", why = "the diagnostic extension tracker records what it saw" },
	moves { path = "~/Library/Preferences/com.apple.DuetExpertCenter.AppPredictionExpert.plist", why = "CoreDuet records the predictions it scored" },
	moves { path = "~/Library/Preferences/com.apple.financed.plist", why = "the Apple Pay daemon records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.icloud.searchpartyuseragent.plist", why = "the Find My agent records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.Maps.mapssyncd.plist", why = "the Maps sync daemon records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.mediaanalysisd.plist", why = "the media analysis daemon records what it analysed" },
	moves { path = "~/Library/Preferences/com.apple.Safari.PasswordBreachAgent.plist", why = "the breach agent records when it last checked" },
	moves { path = "~/Library/Preferences/com.apple.SafariBookmarksSyncAgent.plist", why = "the bookmark sync agent records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.siri.sirisuggestions.plist", why = "the Siri suggestion daemon records what it suggested" },
	moves { path = "~/Library/Preferences/com.apple.siriknowledged.plist", why = "the Siri knowledge daemon records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.SpeakSelection.plist", why = "the speech daemon records what voices it has" },
	moves { path = "~/Library/Preferences/com.apple.talagent.plist", why = "the transparent app lifecycle agent records the windows it restores" },
	moves { path = "~/Library/Preferences/com.apple.tipsd.plist", why = "the Tips daemon records what it has shown" },
	moves { path = "~/Library/Preferences/com.apple.triald.plist", why = "triald records the treatments it pulled" },
	moves { path = "~/Library/Preferences/com.apple.xpc.activity2.plist", why = "XPC records when each background activity last ran" },
	moves { path = "~/Library/Preferences/com.apple.contextsync.subscriptions.plist", why = "the context sync daemon records what it subscribes to" },
	moves { path = "~/Library/Preferences/ContextStoreAgent.plist", why = "the context store agent records its own last run" },

	-- The managed preference domains. /Library/Preferences is where a
	-- privileged declaration writes, so these are named one file at a
	-- time for the reason the user domains above are.
	moves { path = "[managed]/SystemConfiguration/", why = "configd rewrites the network and sharing state it keeps there" },
	moves { path = "[managed]/com.apple.SoftwareUpdate.plist", why = "softwareupdated records when it last looked for an update" },
	moves { path = "[managed]/com.apple.networkextension.uuidcache.plist", why = "the network extension daemon keeps its own cache of identifiers" },
	moves { path = "[managed]/com.apple.powerlogd.plist", why = "powerlogd records its own last run" },
}
