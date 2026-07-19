.PHONY: check build release fmt clippy test clean setup-hooks scrub-tree

# Full pre-commit check suite.
check: fmt clippy test

# Point git at the tracked hooks and sanity-check the scrub tooling. The
# brenn-scrub binary lives in brenn (not this repo); we only check it is on PATH.
setup-hooks:
	git config core.hooksPath .githooks
	@rm -f .git/hooks/pre-commit
	@command -v brenn-scrub >/dev/null 2>&1 || echo "brenn-scrub not on PATH: cargo install --path ~/src/brenn/scrub"
	@command -v gitleaks >/dev/null 2>&1 || echo "gitleaks not on PATH: install the release pinned in brenn/scrub/src/gitleaks.rs"
	@echo "setup-hooks: done."

# Full-tree scrub (burndown command). No excludes: nothing in this repo moves
# with the split.
scrub-tree:
	brenn-scrub tree

build:
	cargo build

release:
	cargo build --release

fmt:
	cargo fmt -- --check

clippy:
	cargo clippy -- -D warnings

test:
	cargo test

clean:
	cargo clean
