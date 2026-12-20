--!strict
-- What a factory-new guest moves while nothing else is running.
--
-- The list is harvested. `drills doctor --churn factory-new` boots
-- the pinned image, settles it, marks it, leaves it alone for five
-- minutes with one login shell opened and closed and niwa nowhere,
-- then marks it again. What moved is what is here, and every entry
-- names the part of macOS that moved it.
--
-- It takes more than one window. macOS wakes its background
-- activities on their own timers, so a five-minute window sees some
-- of them and not others, and the list is read again until a window
-- reads nothing new. `--unseeded` reads a window against no list at
-- all, which is how the caches and the logs below were read: a
-- blanket entry hides every path under it, so a harvest seeded with
-- one would never name them.
--
-- Some entries here were not read in an idle window at all. An idle
-- guest wakes fewer daemons than a working one, so a few paths move
-- only under a scenario that is installing, converging or asking
-- launchd for something. They are named below like the rest, with the
-- part of macOS that moves them.
--
-- A window that reads nothing new says the idle machine is accounted
-- for; the busy machine is accounted for one full run of the catalog
-- at a time.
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

	-- The caches, one daemon at a time. ~/Library/Caches itself is
	-- not here on purpose: Homebrew keeps its downloads in
	-- ~/Library/Caches/Homebrew and mise keeps its own beside it,
	-- and both are what niwa asks a package manager to do. A blanket
	-- entry would hide them from every law.
	moves { path = "~/Library/Caches/CloudKit/", why = "cloudd keeps its own record of the containers it syncs" },
	moves { path = "~/Library/Caches/com.apple.CloudTelemetry/", why = "the telemetry service keeps what it has sent" },
	moves { path = "~/Library/Caches/com.apple.akd/", why = "the account authentication daemon keeps a URL cache, SQLite in write-ahead mode" },
	moves { path = "~/Library/Caches/com.apple.amsengagementd/", why = "the media engagement daemon keeps a URL cache, SQLite in write-ahead mode" },
	moves { path = "~/Library/Caches/com.apple.ap.adprivacyd/", why = "the ad privacy daemon keeps a URL cache, SQLite in write-ahead mode" },
	moves { path = "~/Library/Caches/com.apple.AppleMediaServices/", why = "the App Store daemon keeps its metrics store, SQLite in write-ahead mode" },
	moves { path = "~/Library/Caches/com.apple.dataaccess.dataaccessd/", why = "the account data daemon keeps a URL cache" },
	moves { path = "~/Library/Caches/com.apple.feedbacklogger/", why = "the feedback logger keeps the logging configuration it fetched, and Siri's telemetry store beside it" },
	moves { path = "~/Library/Caches/com.apple.helpd/", why = "helpd reindexes the installed help books after a login" },
	moves { path = "~/Library/Caches/com.apple.HomeKit/", why = "rapportd rewrites the HomeKit configuration it caches" },
	moves { path = "~/Library/Caches/com.apple.nsurlsessiond/", why = "the background download service writes a temporary file per transfer" },
	moves { path = "~/Library/Caches/com.apple.parsecd/", why = "the Siri search daemon keeps the cohorts it was assigned" },
	moves { path = "~/Library/Caches/com.apple.passd/", why = "the Wallet daemon keeps what it fetched" },
	moves { path = "~/Library/Caches/com.apple.proactive.eventtracker/", why = "the proactive event tracker rolls its own log stores" },
	moves { path = "~/Library/Caches/com.apple.tipsd/", why = "the Tips daemon keeps a URL cache, SQLite in write-ahead mode" },
	moves { path = "~/Library/HTTPStorages/", why = "the cookie and cache store an agent's URL session keeps" },

	-- The logs, one daemon at a time, for the reason the caches are:
	-- Homebrew writes ~/Library/Logs/Homebrew, and a law has to see
	-- it. A rotated log is named for the minute it was opened, so
	-- each of these adds a file rather than rewriting one.
	moves { path = "~/Library/Logs/com.apple.CloudTelemetry/", why = "the telemetry service opens a log named for the minute it started" },
	moves { path = "~/Library/Logs/DiagnosticReports/", why = "the operating system files its own diagnostic reports there, and tightens the directory when it does" },
	moves { path = "~/Library/Logs/PrivacyPreservingMeasurement/", why = "the private measurement daemon writes its own log" },

	-- The databases the system's own agents keep. Every one of these
	-- is SQLite in write-ahead mode, so its -wal and -shm move
	-- whenever anything reads them at all.
	moves { path = "~/Library/Application Support/AddressBook/", why = "the contacts store, SQLite in write-ahead mode" },
	moves { path = "~/Library/Application Support/Animoji/", why = "the avatar store, SQLite in write-ahead mode" },
	moves { path = "~/Library/Application Support/DifferentialPrivacy/", why = "the differential privacy daemon keeps its report store" },
	moves { path = "~/Library/Application Support/Knowledge/", why = "knowledgeC, the usage store CoreDuet keeps" },
	moves { path = "~/Library/Application Support/com.apple.ProtectedCloudStorage/", why = "the protected cloud storage daemon keeps the key records it syncs" },
	moves { path = "~/Library/Application Support/com.apple.TCC/", why = "the privacy database records what each app was asked for" },
	moves { path = "~/Library/Application Support/com.apple.ap.promotedcontentd/", why = "the promoted content daemon remakes its store within a minute of boot, and rewrites the configuration it keeps there" },
	moves { path = "~/Library/Application Support/com.apple.spotlight/", why = "Spotlight's list of the applications it indexes" },
	moves { path = "~/Library/Application Support/locationaccessstored/", why = "the location access daemon builds its store of which app asked for a location" },
	moves { path = "~/Library/Application Support/networkserviceproxy/", why = "the network service proxy keeps a Core Data store, SQLite in write-ahead mode" },
	moves { path = "~/Library/Assistant/", why = "the Siri vocabulary donor writes its log per wake" },
	moves { path = "~/Library/Biome/", why = "biomesyncd streams the system's own events to disk" },
	moves { path = "~/Library/com.apple.icloud.searchpartyd/", why = "the Find My agent keeps its cloud storage record, SQLite in write-ahead mode" },
	moves { path = "~/Library/DoNotDisturb/", why = "the Focus daemon writes a heartbeat of its own about a minute after each login" },
	moves { path = "~/Library/DuetExpertCenter/", why = "CoreDuet scores what a person is likely to do next" },
	moves { path = "~/Library/homeenergyd/", why = "the home energy daemon's local cache" },
	moves { path = "~/Library/HomeKit/", why = "the HomeKit vendor metadata the daemon refreshes" },
	moves { path = "~/Library/IdentityServices/", why = "identityservicesd keeps its query store" },
	moves { path = "~/Library/IntelligencePlatform/", why = "the on-device knowledge graph, SQLite in write-ahead mode" },
	moves { path = "~/Library/Keychains/", why = "the keychain database moves whenever anything reads it; what niwa put in a keychain is read through security, never through this file" },
	moves { path = "~/Library/Messages/", why = "the Messages store and its nickname cache" },
	moves { path = "~/Library/Metadata/CoreSpotlight/", why = "the Spotlight index the guest builds after its first boot" },
	moves { path = "~/Library/Finance/", why = "the Apple Pay ledger financed keeps, SQLite in write-ahead mode" },
	moves { path = "~/Library/Passes/", why = "the Wallet pass store and the activities scheduled against it" },
	moves { path = "~/Library/PrivateCloudCompute/", why = "the private cloud compute daemon makes its own store the first time it wakes" },
	moves { path = "~/Library/Safari/", why = "the password breach store Safari refreshes" },
	moves { path = "~/Library/Shortcuts/", why = "the Shortcuts toolkit refreshes its catalogue of actions" },
	moves { path = "~/Library/StatusKit/", why = "the status daemon keeps its own database" },
	moves { path = "~/Library/Trial/", why = "triald pulls the treatments and namespaces Apple is running" },
	moves { path = "~/Library/UnifiedAssetFramework/", why = "the asset subscription list the OS refreshes" },
	moves { path = "~/Library/Weather/", why = "the weather store, SQLite in write-ahead mode" },

	-- The photo libraries. Nothing here has a photo in it: the
	-- analysis daemon takes a lock on each library it looks at, and
	-- the lock file is what moves.
	moves { path = "~/Library/Photos/Libraries/", why = "photoanalysisd locks the syndication library while it looks" },
	moves { path = "~/Pictures/Photos Library.photoslibrary/", why = "photoanalysisd locks the person's own library while it looks" },

	-- The global domain, and why it is here. A declared default with
	-- no domain of its own lands in this file, so carving it costs a
	-- law the ability to read one. It is here because the operating
	-- system rewrites it while nothing is running: the appearance,
	-- locale and keyboard daemons all keep state in it. A scenario
	-- about a global default reads the file with expect.file, which
	-- is the assertion rather than the law.
	moves { path = "~/Library/Preferences/.GlobalPreferences.plist", why = "the appearance, locale and keyboard daemons keep their own state in the global domain" },

	-- The user preference domains Apple's own daemons own. They are
	-- named one file at a time on purpose: ~/Library/Preferences is
	-- where a declared default lands, and carving the directory would
	-- leave no law able to read one.
	moves { path = "~/Library/Preferences/com.apple.Accessibility.Assets.plist", why = "the accessibility asset daemon records what it checked" },
	moves { path = "~/Library/Preferences/com.apple.AddressBook.plist", why = "the contacts framework records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.amsengagementd.plist", why = "the media engagement daemon records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.appleaccountd.plist", why = "the account daemon records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.appstored.plist", why = "the App Store daemon records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.animoji.plist", why = "the avatar daemon records what it checked" },
	moves { path = "~/Library/Preferences/com.apple.assistant.plist", why = "the Siri assistant records its experiment checks and the state of its analytics store" },
	moves { path = "~/Library/Preferences/com.apple.assistantd.plist", why = "the Siri daemon records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.biomesyncd.plist", why = "biomesyncd records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.bluetoothuserd.plist", why = "the Bluetooth user daemon starts when the machine is renamed and records the boot session it started in" },
	moves { path = "~/Library/Preferences/com.apple.CallHistorySyncHelper.plist", why = "the call history sync helper records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.CloudKit.plist", why = "cloudd records its own state" },
	moves { path = "~/Library/Preferences/com.apple.CloudSubscriptionFeatures.diagnostic.plist", why = "the subscription feature daemon records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.CloudSubscriptionFeatures.config.plist", why = "the subscription feature daemon records the configuration it fetched" },
	moves { path = "~/Library/Preferences/com.apple.corespotlightui.plist", why = "the Spotlight interface records its own state" },
	moves { path = "~/Library/Preferences/com.apple.cseventlistener.plist", why = "the CoreSpotlight event listener records what it saw" },
	moves { path = "~/Library/Preferences/com.apple.dataaccess.babysitter.plist", why = "the account data daemon's watchdog records the system build it last ran under" },
	moves { path = "~/Library/Preferences/com.apple.DiagnosticExtensions.extensionTracker.plist", why = "the diagnostic extension tracker records what it saw" },
	moves { path = "~/Library/Preferences/com.apple.DataDeliveryServices.plist", why = "the data delivery daemon records what it fetched" },
	moves { path = "~/Library/Preferences/com.apple.DuetExpertCenter.AppPredictionExpert.plist", why = "CoreDuet records the predictions it scored" },
	moves { path = "~/Library/Preferences/com.apple.financed.plist", why = "the Apple Pay daemon records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.homed.plist", why = "the HomeKit daemon records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.homeenergyd.plist", why = "the home energy daemon records its own state" },
	moves { path = "~/Library/Preferences/com.apple.icloud.searchpartyuseragent.plist", why = "the Find My agent records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.iCloudNotificationAgent.plist", why = "the iCloud notification agent records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.imagent.plist", why = "the Messages agent records its own state" },
	moves { path = "~/Library/Preferences/com.apple.knowledge-agent.plist", why = "the CoreDuet knowledge agent records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.Maps.mapssyncd.plist", why = "the Maps sync daemon records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.mediaanalysisd.plist", why = "the media analysis daemon records what it analysed" },
	moves { path = "~/Library/Preferences/com.apple.networkserviceproxy.plist", why = "the network service proxy records its own state" },
	moves { path = "~/Library/Preferences/com.apple.locationaccessstored.plist", why = "the location access daemon records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.ncprefs.plist", why = "the notification daemon rewrites the per-application notification settings it holds" },
	moves { path = "~/Library/Preferences/com.apple.passd.plist", why = "the Wallet daemon records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.protectedcloudstorage.protectedcloudkeysyncing.plist", why = "the cloud key syncing daemon records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.Safari.PasswordBreachAgent.plist", why = "the breach agent records when it last checked" },
	moves { path = "~/Library/Preferences/com.apple.SafariBookmarksSyncAgent.plist", why = "the bookmark sync agent records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.screencapture.plist", why = "the screen capture service records when it last reported its analytics" },
	moves { path = "~/Library/Preferences/com.apple.siri.sirisuggestions.plist", why = "the Siri suggestion daemon records what it suggested" },
	moves { path = "~/Library/Preferences/com.apple.siriactionsd.plist", why = "the Siri actions daemon records what it holds" },
	moves { path = "~/Library/Preferences/com.apple.siriknowledged.plist", why = "the Siri knowledge daemon records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.sociallayerd.plist", why = "the social layer daemon records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.SpeakSelection.plist", why = "the speech daemon records what voices it has" },
	moves { path = "~/Library/Preferences/com.apple.spotlightknowledge.plist", why = "the Spotlight knowledge daemon records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.StatusKitAgent.plist", why = "the status agent records its own last run" },
	moves { path = "~/Library/Preferences/com.apple.talagent.plist", why = "the transparent app lifecycle agent records the windows it restores" },
	moves { path = "~/Library/Preferences/com.apple.tipsd.plist", why = "the Tips daemon records what it has shown" },
	moves { path = "~/Library/Preferences/com.apple.transparencyd.plist", why = "the transparency daemon records what it checked" },
	moves { path = "~/Library/Preferences/com.apple.triald.plist", why = "triald records the treatments it pulled" },
	moves { path = "~/Library/Preferences/com.apple.Wallet.plist", why = "the Wallet daemon records its own state" },
	moves { path = "~/Library/Preferences/com.apple.xpc.activity2.plist", why = "XPC records when each background activity last ran" },
	moves { path = "~/Library/Preferences/com.apple.contextsync.subscriptions.plist", why = "the context sync daemon records what it subscribes to" },
	moves { path = "~/Library/Preferences/ContextStoreAgent.plist", why = "the context store agent records its own last run" },

	-- The managed preference domains. /Library/Preferences is where a
	-- privileged declaration writes, so these are named one file at a
	-- time for the reason the user domains above are. A scenario about
	-- the login window's domain reads the file with expect.file, as one
	-- about the global domain does.
	moves { path = "[managed]/SystemConfiguration/", why = "configd rewrites the network and sharing state it keeps there" },
	moves { path = "[managed]/com.apple.apsd.plist", why = "the push notification daemon records its own last run" },
	moves { path = "[managed]/com.apple.SoftwareUpdate.plist", why = "softwareupdated records when it last looked for an update" },
	moves { path = "[managed]/com.apple.loginwindow.plist", why = "loginwindow records the user at the automatic login, and rewrites the same keys within a minute of boot" },
	moves { path = "[managed]/com.apple.networkextension.uuidcache.plist", why = "the network extension daemon keeps its own cache of identifiers" },
	moves { path = "[managed]/com.apple.powerlogd.plist", why = "powerlogd records its own last run" },
}
