.PHONY: hull-measurements hull-parity coverage-paths hull-studio-coverage branding-coverage docs-check fmt fmt-check check test clippy geometry-source-history assets-check ci ci-rust ci-local ci-linux-vm run preview-plan preview-release stable-plan stable-release dev-macos dev-macos-install dev-macos-check sonar-local


docs-check:
	markdownlint-cli2 "**/*.md"

fmt:
	cargo fmt

fmt-check:
	cargo fmt -- --check

check:
	cargo check --workspace --all-targets --locked

test:
	cargo test --workspace --locked

clippy:
	cargo clippy --workspace --all-targets --locked -- -D warnings

hull-measurements hull-parity:
	cargo build --locked --release -p meridian-geometry --bin hull-measure
	cargo run --quiet --locked --manifest-path tools/xtask/Cargo.toml -- hull-replay $(if $(filter hull-parity,$@),--parity)

geometry-source-history:
	cargo run --quiet --locked --manifest-path tools/xtask/Cargo.toml -- geometry-restore --fetch-history

assets-check: geometry-source-history hull-measurements
	cargo build --locked -p meridian-hull-tool
	cargo build --locked --manifest-path tools/xtask/Cargo.toml
	MERIDIAN_CONTACTS_EXE="$(CURDIR)/target/release/hull-measure" MERIDIAN_GEOMETRY_XTASK="$(CURDIR)/tools/xtask/target/debug/xtask" MERIDIAN_STUDIO_VALIDATOR="$(CURDIR)/target/debug/meridian-hull-tool" cargo test --locked --manifest-path tools/xtask/Cargo.toml --features fleet-replay

# Preserve raw measurements and bind filenames for Cargo-module Sonar sensors.
coverage-paths:
	cargo run --locked --manifest-path tools/xtask/Cargo.toml --target-dir tools/xtask/target -- coverage-paths "$(CURDIR)" "$(INPUT)" "$(OUTPUT)"

ci: docs-check fmt-check assets-check check test clippy

ci-rust: fmt-check check test clippy

ci-local: docs-check ci-rust hull-studio-coverage branding-coverage assets-check

hull-studio-coverage:
	mkdir -p coverage
	node --test --experimental-test-coverage --test-reporter=tap --test-reporter-destination=stdout \
	  --test-reporter=lcov \
	  --test-reporter-destination=coverage/hull-studio.lcov tools/hull_studio/web/*.test.mjs

branding-coverage:
	cargo run --locked --manifest-path tools/xtask/Cargo.toml -- branding-coverage

ci-linux-vm:
	bash .github/scripts/local_linux_ci.sh

run:
	cargo run --locked -p meridian-desktop

# Release packages and notes are prepared by the platform owners.
preview-plan:
	cargo run --locked --manifest-path tools/xtask/Cargo.toml -- release --commit "$(PREVIEW_COMMIT)" --plan

preview-release:
	cargo run --locked --manifest-path tools/xtask/Cargo.toml -- release --commit "$(PREVIEW_COMMIT)" --package "$(PREVIEW_PACKAGE)"

stable-plan:
	cargo run --locked --manifest-path tools/xtask/Cargo.toml -- release --channel stable --commit "$(STABLE_COMMIT)" --tag "$(STABLE_TAG)" --plan

stable-release:
	cargo run --locked --manifest-path tools/xtask/Cargo.toml -- release --channel stable --commit "$(STABLE_COMMIT)" --tag "$(STABLE_TAG)" --package "$(STABLE_PACKAGE)"

dev-macos:
	bash tools/macos_dev_release.sh

dev-macos-install:
	bash tools/macos_dev_release.sh --install

dev-macos-check:
	bash .github/scripts/macos_quality.sh

sonar-local:
	bash .github/scripts/macos_quality.sh sonar

.PHONY: hull-studio
hull-studio:
	cargo build --release --locked -p meridian-hull-tool
	cargo run --locked --manifest-path tools/xtask/Cargo.toml -- studio --validator "$${CARGO_TARGET_DIR:-target}/release/meridian-hull-tool"

.PHONY: fleet-assets hull-receipts
fleet-assets:
	cargo run --locked --manifest-path tools/xtask/Cargo.toml -- fleet

hull-receipts:
	cargo build --locked --release -p meridian-geometry --bin hull-measure
	cargo run --quiet --locked --manifest-path tools/xtask/Cargo.toml -- hull-replay --record --cache coverage/geometry.json
