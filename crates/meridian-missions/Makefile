.PHONY: source-check fmt-check

source-check:
	cargo run --locked --manifest-path ../../tools/xtask/Cargo.toml -- mission verify

fmt-check:
	rustfmt --edition 2024 --check src/lib.rs tests/controller.rs tests/publication.rs tests/compatibility.rs tests/support/compat_cases.rs
