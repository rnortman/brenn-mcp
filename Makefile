.PHONY: check build release fmt clippy test clean setup-hooks scrub-tree

# Full pre-commit check suite.
check: fmt clippy test

setup-hooks:
	git config core.hooksPath .githooks
	@rm -f .git/hooks/pre-commit
	@command -v brenn-scrub >/dev/null 2>&1 || echo "brenn-scrub not on PATH: cargo install --path ~/src/brenn/scrub"
	@command -v gitleaks >/dev/null 2>&1 || echo "gitleaks not on PATH: install the release pinned in brenn/scrub/src/gitleaks.rs"
	@echo "setup-hooks: done."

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
