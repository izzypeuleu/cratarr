# syntax=docker/dockerfile:1
# One build for testing and shipping (0.9.7, the owner): the tests run in the very stage the shipped binary is built in
# (`--target test`), the test server runs on that binary (`--target binary -o type=local,dest=<dir>`), and the image
# (the default target) copies it as built, from BuildKit's cache: nothing is compiled twice for one commit. The tools are
# pinned (tag and digest), so a commit builds the same web and the same binary every time. `CARGO_BUILD_JOBS` limits
# the compile on a machine short of memory (`--build-arg CARGO_BUILD_JOBS=1`); unset, every core.
FROM node:24.22.1-alpine@sha256:06d7adf3e0ef61a13f1d28682726366f97a15aa1888c934d3ecec86c33918b53 AS web
WORKDIR /app/web
RUN corepack enable
COPY web/package.json web/pnpm-lock.yaml ./
RUN pnpm install --frozen-lockfile
COPY web/ ./
# The release the page's build.json names (decision 0085), as vite.config.ts reads it: ../VERSION.
COPY VERSION /app/VERSION
RUN pnpm build

# The source and its toolchain, which the release build and the tests each start from (a test run no longer waits
# for the release build, which only the image needs).
FROM rust:1.100.1-alpine@sha256:18f976945a72e7862f00f6aa3b3c96e4abb0db4316dbb098498b0eb1b936c915 AS source
# cmake: libopus is built from its bundled source (the downloads' smaller copies, decision 0033).
RUN apk add --no-cache musl-dev build-base cmake
# The page's target, for the test stage. Here and not there, as `COPY server/` below would fetch it again at every commit.
RUN rustup target add wasm32-unknown-unknown
# Clippy, which scores the server's functions' cognitive complexity (the complexity stages): the pinned toolchain's own.
RUN rustup component add clippy
# sccache (the owner, 2026-11-21): compiles keyed on their content, not their files' times, so `$FRESH` below keeps its
# guard while the server's own crates that did not change are taken from the cache. Local disk only (no backend features).
RUN --mount=type=cache,id=cratarr-cargo-registry,target=/usr/local/cargo/registry cargo install --locked --no-default-features --version 0.8.2 sccache
# cargo-nextest, the one test runner (0.19): its release's own binary, pinned and checked against its digest as the images
# are; the test and e2e stages run it, with server/.config/nextest.toml.
ADD --checksum=sha256:521c5f790ed07ee69d0a88403d9d86a8c8ab27977f12fc73f22aa4e7e14a0f71 https://github.com/nextest-rs/nextest/releases/download/cargo-nextest-0.9.152/cargo-nextest-0.9.152-x86_64-unknown-linux-musl.tar.gz /tmp/nextest.tar.gz
RUN tar -xzf /tmp/nextest.tar.gz -C /usr/local/cargo/bin && rm /tmp/nextest.tar.gz
# cargo-deny and cargo-hack (0.19, the gaps modern practice names): the dependencies checked against server/deny.toml, and
# each package checked on its own. Their releases' binaries, pinned and digest-checked as nextest's.
ADD --checksum=sha256:f035cdae94653ba549241b4ef9e442b35649e9f7f5c1ee462381571763a9ff8c https://github.com/EmbarkStudios/cargo-deny/releases/download/0.22.3/cargo-deny-0.22.3-x86_64-unknown-linux-musl.tar.gz /tmp/deny.tar.gz
RUN tar -xzf /tmp/deny.tar.gz -C /usr/local/cargo/bin --strip-components=1 cargo-deny-0.22.3-x86_64-unknown-linux-musl/cargo-deny && rm /tmp/deny.tar.gz
ADD --checksum=sha256:9381f6449ed0d331e1089aed2a171a16368631b4c91340f3426b0e648bfd0892 https://github.com/taiki-e/cargo-hack/releases/download/v0.6.47/cargo-hack-x86_64-unknown-linux-musl.tar.gz /tmp/hack.tar.gz
RUN tar -xzf /tmp/hack.tar.gz -C /usr/local/cargo/bin && rm /tmp/hack.tar.gz
ARG CARGO_BUILD_JOBS
WORKDIR /app
COPY server/ server/
# The rules crate compiles shared/genres.json in (the 26 genres, 0.18's GEN), so every stage that builds needs it.
COPY shared/ shared/
# A vendored dependency (vendor/*/VENDORED.md), beside server/ so that it is no member of its workspace.
COPY vendor/ vendor/
# The server bundles its release's What's New page (UC02): those pages alone, so the rest of the docs never rebuild it.
COPY docs/whats-new-*.md docs/
WORKDIR /app/server
# The same build settings in every stage that compiles the server's own crates (tests, e2e): a stage that differs
# compiles them again (0.13: the e2e stage rebuilt them for 15 minutes beside the tests'). Release is not incremental.
ENV CARGO_INCREMENTAL=0
# SCCACHE_IDLE_TIMEOUT=0 (2026-11-21, an A/B on a laptop): the server idled out during the long link, so --show-stats read 0.
ENV RUSTC_WRAPPER=sccache SCCACHE_DIR=/sccache SCCACHE_IDLE_TIMEOUT=0
# Every compile starts by giving the sources the time now (2026-11-02). All builds share one target cache, and COPY
# keeps the times the files had (a git archive's: the commit's), so a source older than the last build's artifacts (a
# branch built before another, built again) was judged unchanged and the other branch's binary was tested or shipped.
# Only a step whose files changed runs at all (BuildKit keeps the rest), so this costs a compile of the server's own
# crates, never the crates it uses.
ENV FRESH="find /app -path /app/server/target -prune -o -path /app/web -prune -o -type f -exec touch {} +"

FROM source AS build
# The crates and what was compiled before are kept between builds (BuildKit caches): only what changed is built again.
RUN --mount=type=cache,id=cratarr-cargo-registry,target=/usr/local/cargo/registry     --mount=type=cache,id=cratarr-target,target=/app/server/target     --mount=type=cache,id=cratarr-sccache,target=/sccache     sh -c "$FRESH" && cargo build --release --locked && cp target/release/cratarr-server /cratarr-server && sccache --show-stats

# The tests, in the build's own toolchain and cache (the shipped binary's libc and allocator: musl's), from the repository's
# files they read: the shared examples the web is held to too (../web/tests/fixtures); the page's sources (a setting gone
# from the server is read nowhere on the page either, AL02.6); the Dockerfile (the image's entrypoint and health check, W4;
# the runner's stages); the pinned toolchain (rust_pin.rs); and the gate's own files (gate.rs).
FROM source AS proof
# git: the server tests' cargo-deny fetches the advisory database with it (as the deny stage).
RUN apk add --no-cache git
COPY web/tests/fixtures /app/web/tests/fixtures
COPY web/src /app/web/src
COPY shared /app/shared
COPY Dockerfile /app/Dockerfile
COPY rust-toolchain.toml /app/rust-toolchain.toml
COPY scripts/server-tests.sh scripts/gate.sh /app/scripts/
COPY scripts/gate /app/scripts/gate
# The release's sums step and its workflow (release_sums.rs runs the one against a stand-in for gh and reads the other).
COPY scripts/release-sums.sh /app/scripts/release-sums.sh
COPY .github/workflows/release.yml /app/.github/workflows/release.yml
# CI's workflow, which supply_chain.rs reads for its deny job (the gate's first full run, 2026-12-07: missing here).
COPY .github/workflows/ci.yml /app/.github/workflows/ci.yml
COPY complexity.txt /app/complexity.txt
COPY web/eslint.config.js /app/web/eslint.config.js
COPY android/detekt.yml /app/android/detekt.yml
# The Android app's sources, which player_copies.rs scans for copies of the player's rules beside the page's (the gate's first
# full run, 2026-12-07: missing here).
COPY android/app/src/main /app/android/app/src/main

# Every server test (scripts/server-tests.sh all: the list and why each step is there), unoptimised (the owner, 2026-10-26:
# the tests are their own compile whatever is done, and this one is the quicker). Each step runs whatever the one before
# answered, its report kept in /report (each step's status and seconds, each nextest run's JUnit report, the list's status),
# so this stage itself passes: `docker build --target test-report -o type=local,dest=<dir> .` takes the report out (the
# gate's full tier), and the test stage fails on its status.
FROM proof AS test-run
RUN --mount=type=cache,id=cratarr-cargo-registry,target=/usr/local/cargo/registry     --mount=type=cache,id=cratarr-target,target=/app/server/target     --mount=type=cache,id=cratarr-sccache,target=/sccache     sh -c "$FRESH" && mkdir /report && { REPORT=/report sh /app/scripts/server-tests.sh all; echo $? >/report/status; } && sccache --show-stats

FROM scratch AS test-report
COPY --from=test-run /report /

# The tests' answer: `docker build --target test .` fails when any step did, its steps' lines shown.
FROM test-run AS test
RUN cat /report/steps && test "$(cat /report/status)" = 0

# The pure core's tests alone (0.19, decision 0114: the gate's fast tier), the rules crate's and the domain's: seconds once
# compiled, `docker build --target pure .`.
# The pure core's tests, reported rather than failed (the same shape as test-run/test-report): the stage writes each
# step's JUnit report and status into /report, so the gate can judge them against server/tests/known-failures.txt. One
# test of upstream's has failed on every run of main since the fork point, and an exit code cannot tell that apart from a
# regression the change just caused.
FROM proof AS pure-run
RUN --mount=type=cache,id=cratarr-cargo-registry,target=/usr/local/cargo/registry     --mount=type=cache,id=cratarr-target,target=/app/server/target     --mount=type=cache,id=cratarr-sccache,target=/sccache     sh -c "$FRESH" && mkdir /report && { REPORT=/report sh /app/scripts/server-tests.sh pure; echo $? >/report/status; }

FROM scratch AS pure-report
COPY --from=pure-run /report /

# The tests' answer: `docker build --target pure .` fails when any step did.
FROM pure-run AS pure
RUN cat /report/steps && test "$(cat /report/status)" = 0

# The commit's red run (scripts/gate.sh full, decision 0114): the test its Red-Test trailer names, as nextest's arguments
# (RED_ARGS), ignored tests too, its output and status taken out for the gate to read (100: a test ran and failed; 101:
# nothing built; 4: no test by that name). The gate builds it on the commit and on the one before, with the commit's
# Dockerfile.
FROM proof AS red-run
ARG RED_ARGS
RUN --mount=type=cache,id=cratarr-cargo-registry,target=/usr/local/cargo/registry     --mount=type=cache,id=cratarr-target,target=/app/server/target     --mount=type=cache,id=cratarr-sccache,target=/sccache     sh -c "$FRESH" && mkdir /report && { cargo nextest run --profile ci --locked --no-fail-fast --run-ignored all $RED_ARGS >/report/red.log 2>&1; echo $? >/report/status; }

FROM scratch AS red-report
COPY --from=red-run /report /

# The one-line edits a landing is timed by (0.19, decision 0114; the owner, 2026-12-06: timing kept as a series): the
# workspace built, then a line added at four heights of the crates and each built again with its tests
# (scripts/gate/edits.sh). Its own target, so no other stage's build warms it; incremental and with no compile cache between,
# a developer's edit loop, as the 2026-12-06 measure was. The stage passes: the gate's full tier takes its report out.
FROM proof AS edits-run
RUN --mount=type=cache,id=cratarr-cargo-registry,target=/usr/local/cargo/registry     --mount=type=cache,id=cratarr-edits-target,target=/app/server/target     CARGO_INCREMENTAL=1 RUSTC_WRAPPER= sh /app/scripts/gate/edits.sh

FROM scratch AS edits-report
COPY --from=edits-run /report /

# Cognitive complexity (0.19, decision 0114), scored per function by the tools, limit 15 (Sonar's): the server's by Clippy's
# cognitive_complexity alone (server/clippy.toml's threshold), which type-checks every target as it goes, the fast tier's
# type check; its diagnostics as JSON, its status beside them. scripts/gate/complexity.mjs reads them against complexity.txt.
FROM proof AS complexity-server
RUN --mount=type=cache,id=cratarr-cargo-registry,target=/usr/local/cargo/registry     --mount=type=cache,id=cratarr-target,target=/app/server/target     --mount=type=cache,id=cratarr-sccache,target=/sccache     sh -c "$FRESH" && mkdir /report && { cargo clippy --locked --workspace --all-targets --message-format=json -- -A clippy::all -W clippy::cognitive_complexity >/report/server.json; echo $? >/report/server-status; }

# Android's by detekt's CognitiveComplexMethod (android/detekt.yml), its command-line release from Maven Central, pinned
# and digest-checked, on a pinned Java runtime; its findings as SARIF. Exit 2 is "findings over the limit", an answer.
FROM eclipse-temurin:21.0.10_7-jre-alpine@sha256:ad0cdd9782db550ca7dde6939a16fd850d04e683d37d3cff79d84a5848ba6a5a AS complexity-android
ADD --checksum=sha256:3afe89a11120303c73c9bdda3d8fe558dd9070a6937d27819ddc04b275381245 https://repo1.maven.org/maven2/io/gitlab/arturbosch/detekt/detekt-cli/1.23.8/detekt-cli-1.23.8-all.jar /detekt.jar
COPY android/detekt.yml /app/android/detekt.yml
COPY android/app/src /app/android/app/src
WORKDIR /app
RUN mkdir /report && { java -jar /detekt.jar --config android/detekt.yml --input android/app/src --report sarif:/report/android.sarif; echo $? >/report/android-status; }

FROM scratch AS complexity-report
COPY --from=complexity-server /report /
COPY --from=complexity-android /report /

# The dependencies alone (0.19), compiling nothing: CI's own job, `docker build --target deny .`. Advisories are read fresh
# whenever it runs, so a crate found unsafe since fails the next commit that passed before.
FROM source AS deny
# git: cargo-deny's release binary fetches the advisory database through the git command line (its first gate run, 2026-12-07:
# "failed to spawn git"). Here only, so the stages the others start from keep their cache.
RUN apk add --no-cache git
RUN --mount=type=cache,id=cratarr-cargo-registry,target=/usr/local/cargo/registry cargo deny --locked check

# The end-to-end suite (decision 0093): the real server binary on a fresh copy of the fixture library, driven through
# its API. The test stage runs it too; this stage runs it alone: `docker build --target e2e .`. nextest filters by name, so
# `end_to_end` is every test of that suite (each ends its name so): no list here to forget one on.
FROM source AS e2e
COPY web/tests/fixtures /app/web/tests/fixtures
COPY shared /app/shared
# The Dockerfile itself: the server's test of the image's entrypoint and health check reads it (W4).
COPY Dockerfile /app/Dockerfile
COPY scripts/server-tests.sh /app/scripts/server-tests.sh
# Unoptimised and on the test stage's cache, as the tests are; its sources freshly timed as theirs are, so run after
# the tests it compiles the server's own crates again (a preview build runs it alone, before the image).
RUN --mount=type=cache,id=cratarr-cargo-registry,target=/usr/local/cargo/registry     --mount=type=cache,id=cratarr-target,target=/app/server/target     --mount=type=cache,id=cratarr-sccache,target=/sccache     sh -c "$FRESH" && sh /app/scripts/server-tests.sh e2e && sccache --show-stats

# The binary alone, to take out (the test server runs on it, with CRATARR_WEB_DIR at a built web/dist).
FROM scratch AS binary
COPY --from=build /cratarr-server /cratarr-server

FROM scratch
COPY --from=build /cratarr-server /cratarr-server
# The page as a folder beside the binary (0.11): a page-only change rebuilds no Rust, only this layer.
COPY --from=web /app/web/dist /web
ENV CRATARR_WEB_DIR=/web
ENV CRATARR_BIND=0.0.0.0:8080
# Settings and databases in /data, mounted from outside; an install sets its own `user` (the owner of its music).
ENV CRATARR_DATA_DIR=/data
USER 1000:1000
EXPOSE 8080
# Five minutes to start before a failed check counts: a first start that moves a database (the analysis side table,
# 2026-10-17: about 4.5 min from the RAID) must not be marked unhealthy halfway.
HEALTHCHECK --interval=30s --timeout=5s --retries=3 --start-period=300s CMD ["/cratarr-server", "--healthcheck"]
ENTRYPOINT ["/cratarr-server"]
