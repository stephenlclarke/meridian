.PHONY: coverage-paths hull-studio-coverage branding-coverage docs-check fmt fmt-check check test clippy geometry-source-history assets-check ci ci-rust ci-local ci-linux-vm run preview-plan preview-release stable-plan stable-release dev-macos dev-macos-install dev-macos-check sonar-local

PYTHON ?= python3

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

geometry-source-history:
	"$(PYTHON)" -B crates/meridian-geometry/tools/verify_section_source.py --fetch-history

assets-check: geometry-source-history
	"$(PYTHON)" -B -m unittest discover -s tools -p 'test_*.py' -v

# Preserve raw measurements and bind filenames for Cargo-module Sonar sensors.
coverage-paths:
	"$(PYTHON)" -B tools/coverage_paths.py --root "$(CURDIR)" --input coverage/python.xml --output coverage/python-sonar.xml

ci: docs-check fmt-check assets-check check test clippy

ci-rust: fmt-check check test clippy

ci-local: docs-check ci-rust hull-studio-coverage branding-coverage geometry-source-history
	PYTHON="$(PYTHON)" COVERAGE_LANE=python bash .github/scripts/collect_coverage.sh

hull-studio-coverage:
	mkdir -p coverage
	node --test --experimental-test-coverage --test-reporter=tap --test-reporter-destination=stdout \
	  --test-reporter=lcov \
	  --test-reporter-destination=coverage/hull-studio.lcov tools/hull_studio/web/*.test.mjs

branding-coverage:
	"$(PYTHON)" -B .github/scripts/collect_branding_coverage.py

ci-linux-vm:
	bash .github/scripts/local_linux_ci.sh

run:
	cargo run --locked -p meridian-desktop

# Release packages and notes are prepared by the platform owners.
preview-plan:
	python3 -B tools/preview_release.py --commit "$(PREVIEW_COMMIT)" --plan

preview-release:
	python3 -B tools/preview_release.py --commit "$(PREVIEW_COMMIT)" --package "$(PREVIEW_PACKAGE)"

stable-plan:
	python3 -B tools/preview_release.py --channel stable --commit "$(STABLE_COMMIT)" --tag "$(STABLE_TAG)" --plan

stable-release:
	python3 -B tools/preview_release.py --channel stable --commit "$(STABLE_COMMIT)" --tag "$(STABLE_TAG)" --package "$(STABLE_PACKAGE)"

dev-macos:
	bash tools/macos_dev_release.sh

dev-macos-install:
	bash tools/macos_dev_release.sh --install

dev-macos-check: docs-check fmt-check check
	PYTHON="$(PYTHON)" bash .github/scripts/macos_quality.sh

sonar-local:
	PYTHON="$(PYTHON)" bash .github/scripts/macos_quality.sh sonar

.PHONY: hull-studio
hull-studio:
	cargo build --release --locked -p meridian-hull-tool
	python3 -B tools/hull_studio/studio.py
