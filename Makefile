.PHONY: check build release fmt clippy test clean

# Full pre-commit check suite.
check: fmt clippy test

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
