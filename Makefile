.PHONY: check test build terminal sandbox linux-test
check:
	cargo fmt --check
	cargo clippy --locked --all-targets -- -D warnings
	cargo test --locked
	cargo test --locked --release canned_environment_is_debug_only
test:
	cargo test --locked
build:
	cargo build --locked --release
terminal:
	cargo build --locked
	python3 tests/terminal.py target/debug/sweep
	python3 tests/help_terminal.py target/debug/sweep
sandbox:
	./scripts/sandbox.sh
linux-test:
	./scripts/sandbox.sh test
