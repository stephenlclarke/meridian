# Development and delivery

## Ownership and validation

Rust is the core product. G1 is the sole Mac compiler, native Metal, controls, packaging and save/install owner. Root authors/integrates Rust and audits immutable source/result identity after actual execution starts. Dell owns Linux and native Windows compiler/tests/Clippy/build/portability. G3 authors core source; MBA/G4 retains the original fleet on its existing branch. Assignment alone is not an active execution result. Keep source, test and actual-game acceptance distinct.

The core must build independently of GPU/window/filesystem/clock adapters. Use deterministic meaningful regressions and transactional refusal tests. Keep original assets, reference identities, notices and acceptance requirements intact. Never edit/import the human working Elite checkout or copy real player profiles.

Acquire a drawable before preparing frame GPU uploads. The native wgpu queue retains staging writes until a submission completes; surface Timeout, Occluded, Outdated and Lost results may skip presentation indefinitely. Never enqueue per-frame staging on those paths. Resize projection updates retain only the latest CPU value until a drawable is acquired. This source guard addresses the identified upload-lifetime hazard; it does not by itself establish macOS memory acceptance.

## Commands

Use [MCP inspection](MCP-INSPECTION.md) to read live game state, station labels
and screenshots from a disposable desktop session.

Use the pinned Rust toolchain and Cargo.lock. `make ci` runs documentation lint, formatting, Python importers, workspace check/tests and strict Clippy. `make run` launches the desktop app in an owned graphics session. Aim for at least 90 percent focused new-code coverage and record evidence for exceptions. Record native gameplay acceptance separately.

After assembling a macOS Meridian game bundle, install the branded icon with `python3 -B tools/install_app_icon.py "/path/to/Meridian.app"` before signing. Hull Studio packaging adds the icon to its nested macOS Showroom app during staging. The Windows MSVC build links the executable icon when Cargo builds `meridian-desktop`. Linux window branding applies to X11. Native Wayland uses the system default icon.

The icon uses the detailed SH171 Medusa mesh. The oblique view follows the ship reference plate. The render omits the projection dots and adds brushed panels, silver surfaces and amber lighting. The [branding manifest](../assets/branding/manifest.json) records the original revision, mesh, camera, licence and all four output files. [Offline render and verification](../assets/branding/README.md)

The Goshawk surface-fit audit and Mule source verifier require Python assertions when run as scripts or imported as modules. Run them with the default interpreter settings.

Install the pinned scientific test dependencies and Coverage.py in the active Python environment before running `make ci` or discovering the Python tests.

```bash
python -m pip install --only-binary :all: -r tools/requirements-goshawk-surface-fit.txt
```

Hosted tests use CPython 3.13 and verify SHA-256 hashes for the wheels listed in the CI requirements files. When updating a scientific package, update its development pin and the wheel hashes for all three hosted platforms.

Compact hull measurement programs use `tools/measure_hull_name.py` alongside `integration/shNNN-hull-name/CRITERIA.json`. The Python replay test discovers these pairs and requires the exact command list for each program. The default pair replays the frozen surface-fit and original-difference receipts. Hulls with a different measurement profile use the modes listed in the test. The `_geometry` programs replay the archive fit, candidate fit and candidate fidelity receipts. Keep the full command list and the program and receipt hashes in the criteria record.

The SH105 and SH106 collision rebuilds use each hull's pinned `REPLAY-TIES.json`. These files record score ties observed when the original rebuild ran on macOS from the named reference revision. A vertex entry records the source part, its current vertex indices, the score criterion and the winning vertex. A growth entry records the current face count and the winning part. The rebuild checks that each recorded choice still ties in every score criterion up to the recorded criterion. It then compares the complete rebuilt collision and retained overlap files byte for byte. Run the two `tools/rebuild_tapir_*.py` scripts with the scientific dependencies above, or run the Tapir source tests.

Linux desktop builds also require ALSA development headers (`libasound2-dev` on Debian/Ubuntu) and `pkg-config` for Rodio/CPAL. A live playback device is not required by the headless unit and Xvfb coverage paths.

On native Windows, use the MSVC developer environment:

```powershell
cargo check --workspace --all-targets --locked
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
python -B crates/meridian-geometry/tools/verify_section_source.py --fetch-history
python -B -m unittest discover -s tools -p 'test_*.py' -v
```

Keep Linux and Windows checkouts and Cargo target directories separate. Record native Windows Python separately from WSL Python. SSH uses the existing pinned host keys and credentials; never commit credentials or private key material.

## Local-first CI

Run the MacBook lane from the reviewed candidate checkout. Activate a CPython 3.13 virtual environment, install the hash-pinned wheels and make Node.js 20.18 or later and `markdownlint-cli2` 0.22.1 available. Set `CARGO_TARGET_DIR` to an SSD folder if space is tight.

```bash
python -m pip install --require-hashes --only-binary :all: -r .github/requirements-coverage-ci.txt
make ci-local PYTHON=python
```

The MacBook runs documentation lint, Rust format, all-target check, workspace tests, strict Clippy, Python coverage, Hull Studio JavaScript coverage and native Medusa raster coverage. Hull Studio writes its LCOV report to `coverage/hull-studio.lcov`. The Python lane prints its report directory under `coverage/`. That directory contains the test log, raw coverage data and XML.

The main Sonar scan uses measured macOS Rust, Python, Hull Studio JavaScript and branding coverage. Stable release checks record the Linux native window and Windows export coverage as separate release evidence.

Recreate the raster report with `make branding-coverage PYTHON=python`. This uses Clang and its matching LLVM tools and saves `coverage/branding-sonar.xml` alongside `coverage/branding-sonar-llvm.lcov`. To import the raster measurements in a local coverage-enabled scan of committed main, add `-Dsonar.coverageReportPaths="$PWD/coverage/branding-sonar.xml"` to the scanner arguments. Hosted main CI supplies the same option after generating the report.

Run Linux on the MacBook in a dedicated Ubuntu Lima guest with host mounts and SSH agent forwarding disabled. Provision the pinned Rust toolchain with LLVM tools, cargo-llvm-cov 0.9.1, Coverage.py 7.17.3 and the Ubuntu build and X11 packages in the [stable native coverage workflow](../.github/workflows/coverage-native.yml). Fill the guest's Cargo cache with `cargo fetch --locked` during setup. Set `CI_LINUX_PYTHON` to the Python executable in the guest's coverage environment if it differs from `python3`.

```bash
make ci-linux-vm CI_LINUX_VM=ci CI_LINUX_PYTHON=/path/in/guest/bin/python
```

The command copies the exact committed Git tree to an empty guest directory. It runs the Linux Rust tests with LLVM coverage, strict Clippy and the native X11 checks. It copies the logs and reports back to `coverage/` on the MacBook and removes the temporary guest checkout. Use the Dell for the native MSVC commands above on the same commit.

The local CLI checks run without GitHub Actions. Pull requests and main run on macOS. The disposable MBP runner can perform the owner’s development checks while GitHub records the results and hosts the coverage artefact. Fork pull requests and manual dispatches use GitHub-hosted macOS. The Sonar scan remains on main.

On a merge to `main`, CI can reuse passing Rust, Documentation and Coverage reports checks from an owner-authored PR in Meridian. It checks the original artifact and report hashes against the GitHub-signed test merge and compares its tree with `main`. Sonar checks out the exact main commit and binds the verified reports to that checkout. Fork PRs, direct pushes, different trees and expired or missing evidence use the normal main validation path.

### Meridian MacBook runner

Set `MERIDIAN_MBP_RUNNER` to `development` to run Rust, Documentation, Coverage reports, Reuse PR validation and Sonar on the MBP for eligible owner pull requests and pushes to `main`. The `enabled` value routes only Rust to the MBP. Clear the variable to use hosted runners for new runs. The check names and release platform matrix stay the same.

Provision and stop the `meridian-ci-development-base` Tart image before installing the current supervisor or enabling `development` mode. The guest provisioner installs the public toolchain, GnuPG and GitHub runner binaries in a standard guest account with no personal files. It disables the image's administrator and automatic login and pins the Tart guest agent to the host-only RPC release v0.16.0. Before registration, the supervisor checks the guest admission version on the same connection that will receive the one-job configuration. The service verifies the job and its isolation before it starts any workflow step. Reprovision the base when the supervisor requires a new guest admission version. Never register the base image itself. See the [guest provisioner](../.github/scripts/provision_meridian_macos_guest.sh).

Install a trusted copy of the [host supervisor](../.github/scripts/meridian_mbp_runner.py) in the MBP's private Meridian CI directory. Run it from a user LaunchAgent with `--state-dir` pointing to the private state directory. The supervisor checks the Tart signature at startup and uses the Cirrus Labs installation at `~/Library/Application Support/MeridianCI/tools/tart.app`. An existing LaunchAgent can still pass the same executable path with `--tart`. The supervisor expects root-owned, setuid Softnet at `/usr/local/bin/softnet` or `/opt/homebrew/bin/softnet`. It uses the host's authenticated GitHub CLI to read the CI queue and obtain a one-job registration after verifying the repository, workflow, owner, run attempt and labels. It passes only the one-job runner configuration to the guest over Tart's command channel. The guest checks the assigned job before any workflow step starts and stops the worker if the job is unexpected. The supervisor deletes the clone and removes its registration after the job or on restart.

Require approval for all external contributors in the repository's Actions settings before enabling the runner. Each clone runs with Softnet and public DNS. Softnet blocks the VM gateway, peer VMs, private networks and every IPv4 address on the host at startup. Use no host mounts, clipboard or USB sharing, forwarded SSH agent or personal credentials. GitHub supplies the existing CI analysis token only to the main Sonar job. Keep other repositories and signing jobs on their own runners.

Wait for the active job to finish and stop the LaunchAgent before updating Tart. Install the signed replacement while the service is stopped. Restart the LaunchAgent to check the new signature before accepting jobs.

### Batch integration

1. Start the local integration branch at the current local main. Record the exact head and base of each PR in the batch. Include its dependencies and keep the original PR links.
2. Merge and resolve the entire batch locally. Commit the resulting integration candidate and run `make dev-macos-check` against that exact commit. Record the commit, the local checks and their reports. Run Linux and Windows qualification on the preview and stable branches.
3. Open or update one integration PR for the qualified batch. Merge after the required review and GitHub checks pass on the exact PR head.
4. Verify the Sonar quality gate for the published `main` commit. To publish measurements from the MBP, check out that exact commit on local `main`, run `make dev-macos-check`, then `make sonar-local`. Keep the original PRs and their branch bases until the batch lands and the published main gate passes.

Routine CI checks Rust formatting and runs the Rust workspace tests once with coverage. Strict all-target Clippy checks compilation and records diagnostics. The same job measures Hull Studio JavaScript and native Medusa raster coverage. It runs the full Python suite once, fetches the pinned archive once and combines the Python and Hull Studio HTTP measurements. Coverage reports checks the artifact's commit and report hashes. The main Sonar job uses the same artifact and binds source paths to its checkout before importing coverage.

### Branches and releases

Develop on `main`. Create feature branches from `main` and merge them there through reviewed pull requests. Promote a tested main commit by fast-forwarding `preview` or `stable` to that exact SHA. Promote directly from `main` to each branch so the release retains its reviewed source. Keep feature work and release-only commits off the promotion branches.

Normal [CI](../.github/workflows/ci.yml) runs on macOS. A push to `preview` or `stable` triggers [Release checks](../.github/workflows/release.yml). The promoted commit must come from main and must have passed main CI and Sonar. Linux runs instrumented Rust, strict Clippy, native X11, Hull Studio and the Python suite. Windows Rust and Windows Python run in parallel. Windows Python measures the Studio and native exporter tests once at the minimum supported Python version, then runs the remaining replay suite in Python 3.13. Release coverage verifies the platform reports and retains them separately from main. If the other release branch already qualified the same commit, the promotion verifies and reuses that run's immutable native coverage artifact.

Fetch main and choose the reviewed SHA to promote. A regular push will refuse a non-fast-forward promotion.

```bash
git fetch origin main
release_sha=$(git rev-parse origin/main)
git push origin "$release_sha:refs/heads/preview"
```

Use `refs/heads/stable` to promote to stable. After the release branch's checks pass, stage the verified package archives and notes and publish from the exact branch tip. Use `make preview-release` for a prerelease and `make stable-release` for an explicit stable SemVer tag. Both commands check the exact promotion run before publishing. See [release packaging](PREVIEW-RELEASES.md).

### Local macOS Dev builds

Run `make dev-macos` on the Apple silicon MBP to build an ad hoc signed `Meridian Dev.app` ZIP from the current checkout. The archive and its checksum are printed under `target/meridian-dev/` by default. A custom `CARGO_TARGET_DIR` must be outside the checkout or inside an ignored directory with no tracked files. Run `make dev-macos-install` to install it in `~/Applications/Meridian Dev.app`.

The launcher uses `~/Library/Application Support/Meridian Dev` for saves. The signed bundle records the source commit and, for a dirty checkout, a SHA-256 fingerprint of the local changes. It stages the fleet licences and provenance, audio provenance, and tracked dependency notices before signing. Dev builds use the current checkout, so a feature branch can be played without promotion, GitHub Actions or a public release.

When adding a dependency notice locally, stage the file in Git or record its path and SHA-256 in the owning mission crate’s `notices/DEPENDENCIES.json`. The Dev packager checks the declared hash and includes the file before signing.

Run `make dev-macos-check PYTHON=/path/to/coverage-venv/bin/python` on the MBP for formatting, documentation, Rust, Python, Studio and branding checks. It measures coverage in a detached checkout of the committed source. The Python suite verifies every transitive hull replay pin and replays every receipt. The command needs `cargo-llvm-cov`, the Rust LLVM tools component, Node, and a Python 3.13 environment with the hashed dependencies in `.github/requirements-coverage-ci.txt`. It writes the measured reports to `coverage/` and creates `target/meridian-dev/Meridian-Dev-Coverage.zip` for attaching to a GitHub issue or review when needed.

To publish those measurements to Sonar from the MBP, run `make sonar-local` with `SONAR_TOKEN` available in the environment, SonarScanner installed and GitHub CLI authenticated. The command requires a clean checkout of the exact commit on `stephenlclarke/meridian` main, verifies a private copy of the reports and scans a detached checkout of that SHA. It uses the same SHA as the project version and revision. GitHub still records its own required check results.

## Review and integration

Bundle implementation, meaningful tests, criteria, exact delta and execution preparation into one complete review. Use one existing independent reviewer at a time. Correct findings with a changed delta and retain unaffected proof. Preserve raw failures; do not rerun an unchanged failed candidate or weaken assertions.

Protect main through pull requests, current required GitHub checks, linear history and resolved conversations, with administrator enforcement and no force pushes/deletion. Retain independent source review. Publish SonarQube only from committed main using the exact 40-character SHA as projectVersion/scm.revision, verify Previous version policy and wait for its quality gate. The main-only Sonar job is a postmerge gate.

Sonar excludes the byte-pinned geometry snapshots named `before-*.rs` and `compiled-*-control.rs` under `crates/meridian-geometry/fixtures/`. These are historical inputs and comparison controls authenticated by their `FROZEN.json` manifests. The legacy Gazelle physical contract and Zebra candidate recipe and tests are also byte-pinned imports. The geometry replays and source pin checks still run in CI. Sonar also omits upstream dependency notice copies and the generated mission catalogue from duplication analysis. Maintained Rust and Python code stays in scope.

Preview publication runs asynchronously in the existing release session. G1 and Dell retain their packaging and compiler responsibilities; the release operator handles tags, uploads, download verification, receipts and retention. Root continues functionality and integration without waiting for network publication. Each release remains bound to its qualified immutable source; a later main commit does not change an in-flight release. See [preview release ownership](PREVIEW-RELEASES.md).

Coverage artifacts retain their original measurements. `make coverage-paths` creates `coverage/python-sonar.xml` from the raw Python report and binds filenames to the current checkout across Cargo analysis modules. CI uses absolute workspace report paths for module sensors. The macOS coverage job runs the Hull Studio HTTP smoke with the locked Rust validator. It retains `studio-smoke.xml` and combines the measured subprocess lines with the main Python coverage. Verify actual per-file coverage attribution and open findings as well as the overall gate result; an ignored small-change coverage condition does not demonstrate a missing import is fixed. Preserve Previous version and exact-main SHA analysis settings.

The Linux coverage job also launches the instrumented desktop under Xvfb with Mesa software Vulkan. It checks that an empty slot opens Commander details before writing a save, then drives System, Trading and Back to HUD through X11. It checks that cancelling the Escape quit prompt writes no save, then confirms Save and quit with Return. It boots a second ordinary process in the same slot and checks that the first Commander frame matches the fresh frame and the save bytes are unchanged before quit. The job requires the expected presented frames, a decoded isolated starter save, clean exits, and native coverage hits in the viewport, scale, and GPU upload adapters. The coverage artifact contains the captures, backend and process receipt, and the app-only LLVM report alongside the merged unit and native report used by SonarQube.

The same Linux job then opens a separate instrumented process with `--internal-mule-validation dock`. It checks the paused opening and the changed hull region after single-step controls, requires a normal exit with a presented-draw timing aggregate, and verifies that the internal route creates no profile directory. Its own LLVM profile must cover the production Mule texture upload, uniform update and both draws. It must also cover at least 80 percent of the executable GPU source lines, with a floor based on the 267 lines missed by the original main analysis. Both profiles feed the workspace report. The ordinary journey's native boundary checks use its own profile, and the explicit offscreen Metal test remains a separate qualification.

The coverage helpers read build and report files at fixed checkout paths and reject symlink redirection. Python coverage combines the two helpers' actual Linux runs with host tests for path validation, native coverage marker checks, and failure evidence.

## Protected core source

Register reviewed hull declarations and equipment inverses in [feature-owned protected core entries](PROTECTED-CORE-ENTRIES.md). Each feature declares its own undo dependencies.

## Repository maintenance

Update README, implementation status and affected guides in the same change as behavior or acceptance. Keep a single current status page; identify historical contracts as historical. Replace stale pending/UNRUN wording when exact evidence exists, while preserving unresolved limits and failures. Keep PR descriptions aligned with their final scope and validation.

After each integration, remove the exact merged remote branch. For squash merges, verify the PR head SHA and merge before deleting; ancestry alone may not show integration. Retain active owner branches and unresolved work. Review open PRs/issues during the existing delivery cycle: update actual status, close genuine duplicates or completed/superseded items with evidence, and keep unresolved bugs open. Never close on age alone. Enable GitHub automatic deletion of merged PR branches as a backstop.

Remove obsolete ISSUE-*.md and PR-*.md handoff copies once their useful content is in current guides or GitHub records. Use Git history for closed implementation history. Keep temporary preparation receipts, local execution reports, screenshots, build products and player data out of the repo. Preserve source fixtures, content manifests, notices, licenses, lockfiles and unresolved acceptance requirements. Do not create replacement inventory documents or empty issue files to satisfy a process count.

## Release progression

1. Author and independently review exact implementation/tests and provenance.
2. Qualify the reviewed source on the owned compiler/platform lanes.
3. Qualify actual rendering/input, journey and cold continuation.
4. Merge with final-head protected checks, then verify exact-main CI/Sonar.
5. Package/sign and deliver the identified app with evidence and limits.
6. Publish qualified macOS and Windows packages as a tagged GitHub prerelease using the [preview release workflow](PREVIEW-RELEASES.md). Derive its version from Conventional Commits. Verify downloadable bytes and keep only the newest three preview releases and their tags.

Keep earlier installed previews and real profiles unchanged. Signing/local functional delivery does not establish notarization, commercial distribution or full first-playable acceptance. [Implementation status](IMPLEMENTATION-STATUS.md) records the latest qualified scope.

When a committed-main coverage gate fails, preserve its exact source, original changed-line set and raw measurements. A correction must exercise the missing behavior and recheck that original set against actual new coverage; a subsequent Previous version baseline alone is not evidence of a fix. Keep unreachability and unobserved host boundaries explicit rather than inventing gameplay states or changing assertions.

### Integrating stacked changes

Publish a change that overlaps an active PR when its integration base is ready.
Keep later hulls in their existing owner worktrees. Advance the immediate successor
after each protected merge. Independent changes can proceed in parallel.
Record the tested commit when reusing earlier results for unchanged code.

CI cancels superseded runs for the same PR. Each main push has its own run.

Changes confined to `docs/meridian/` run documentation checks and acknowledge
the required Rust checks without building. Coverage and main SonarQube wait for
the next change that requires a build. Mixed changes and manually dispatched
coverage runs retain their normal checks.
The serial and parallel timing trial receipts remain in the [serial run](https://github.com/stephenlclarke/meridian/actions/runs/45843663640) and [parallel run](https://github.com/stephenlclarke/meridian/actions/runs/45843658736).

### Recovering a hosted macOS allocation failure

If GitHub reports a hosted macOS runner allocation failure, confirm the job
shows no assigned runner and no executed steps. Wait for the sibling jobs to
finish, then confirm the failed job's SHA still matches the PR head. Find the
cancelled job's database ID and rerun just that job with
`gh run rerun --job <job-id>`. Verify that the replacement job runs on the same
SHA and passes. Diagnose source or test failures using the failing step and its
logs before deciding whether to rerun.

For the manual ECM PR, GitHub cancelled the allocation attempt before any
steps ran. The replacement passed all 15 executed steps on the same SHA.
The sibling jobs kept their original results.
[Cancelled job](https://github.com/stephenlclarke/meridian/actions/runs/45853601013/job/140026080569) ·
[Successful replacement](https://github.com/stephenlclarke/meridian/actions/runs/45853601013/job/140051784840)
