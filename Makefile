# The two gates (see AGENTS.md).
# `check` runs before every commit.
# `verify` runs before any work is called finished.

.PHONY: check fmt clippy test deny verify drills coverage retire interior site-check site-dev

check: fmt clippy test deny

fmt:
	cargo fmt --all --check

clippy:
	cargo clippy --workspace --all-targets -- -D warnings

test:
	cargo test --workspace

deny:
	cargo deny check

verify: check coverage retire interior

# The generated batch runs on one frozen seed. A rotating seed would
# make what the gate reads depend on the day it ran, and a red nobody
# can reproduce is worse than no red at all. The nightly is where a
# seed moves; docs/testing.md says how.
SEED = commit
BATCH = 8

drills:
	cargo build --workspace
	@for drill in drills/[0-9]*.sh; do \
		NIWA_BIN="$(CURDIR)/target/debug/niwa" sh "$$drill" || exit 1; \
	done
	@NIWA_BIN="$(CURDIR)/target/debug/niwa" ./target/debug/drills run $(FILTER)
	@./target/debug/drills generate --seed $(SEED) --count $(BATCH)
	@NIWA_BIN="$(CURDIR)/target/debug/niwa" \
		./target/debug/drills run --generated --seed $(SEED)

# Coverage merges every testing tier: the cargo tests, the drills and
# the scenarios, all driving one instrumented binary. Drills carry
# most of the verb coverage, so a report without them reads falsely
# thin. The runner is instrumented too, and its own lines are left out
# of the report: they measure the harness, not niwa.
coverage:
	@sh -c 'eval "$$(cargo llvm-cov show-env --export-prefix)" && \
		cargo llvm-cov clean --workspace && \
		cargo test --workspace && \
		cargo build --workspace && \
		for drill in drills/[0-9]*.sh; do \
			NIWA_BIN="$$CARGO_LLVM_COV_TARGET_DIR/debug/niwa" sh "$$drill" || exit 1; \
		done && \
		NIWA_BIN="$$CARGO_LLVM_COV_TARGET_DIR/debug/niwa" \
			"$$CARGO_LLVM_COV_TARGET_DIR/debug/drills" run && \
		"$$CARGO_LLVM_COV_TARGET_DIR/debug/drills" generate \
			--seed $(SEED) --count $(BATCH) && \
		NIWA_BIN="$$CARGO_LLVM_COV_TARGET_DIR/debug/niwa" \
			"$$CARGO_LLVM_COV_TARGET_DIR/debug/drills" run \
			--generated --seed $(SEED) && \
		cargo llvm-cov report --ignore-filename-regex "drills/runner/"'; \
		status=$$?; rm -f default_*.profraw; exit $$status

# Which of each shell drill's checks the scenarios have taken over. A
# drill is deleted when this is green for it and never before.
retire:
	cargo build --workspace
	@./target/debug/drills retire --all

# Every tool niwa spawned across the shell drills is either
# inventoried or written down in drills/contracts/EXEMPT.luau as a
# tool a config's own command reached.
interior:
	cargo build --workspace
	@NIWA_BIN="$(CURDIR)/target/debug/niwa" ./target/debug/drills harvest --check

# The documentation site has its own gate. It is separate from `check` on
# purpose: a tool commit must never require building the site.
site-check:
	cd site && pnpm install --frozen-lockfile && pnpm run check

site-dev:
	cd site && pnpm install --frozen-lockfile && pnpm run dev
