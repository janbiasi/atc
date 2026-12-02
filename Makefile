PREFIX ?= $(HOME)/.local
BIN := $(PREFIX)/bin/atc
UNAME := $(shell uname -s)
DARWIN := aarch64-apple-darwin
# Installed and released Linux builds are static: a devenv-built binary
# links against /nix/store, and the installed link handler must survive a
# Nix GC.
MUSL := $(shell uname -m | sed 's/arm64/aarch64/')-unknown-linux-musl
# The release tag a release build is for; must match the Cargo version,
# which the extension's manifest shares.
CARGO_VERSION := $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
MANIFEST_VERSION := $(shell sed -n 's/.*"version": "\(.*\)".*/\1/p' extension/manifest.json)
VERSION ?= v$(CARGO_VERSION)
SHELL_SCRIPTS := install.sh tests/e2e/*.sh packaging/macos/build.sh

.PHONY: build test e2e bench bench-compare lint fmt install uninstall macos-app icons release release-artifact native-host-dev

build:
	cargo build --locked
	mkdir -p bin
	cp target/debug/atc bin/atc

# On Linux, also type-checks the macOS build so darwin-only breaks show up.
test:
	cargo test --locked --workspace
ifeq ($(UNAME),Linux)
	cargo check --locked --workspace --all-targets --target $(DARWIN)
endif

# zizmor runs its offline audits only; the zizmor workflow also runs the
# online ones.
lint: node_modules
	cargo fmt --all --check
	cargo clippy --locked --workspace --all-targets -- -D warnings
ifeq ($(UNAME),Linux)
	cargo clippy --locked --workspace --all-targets --target $(DARWIN) -- -D warnings
endif
	shellcheck $(SHELL_SCRIPTS)
	actionlint
	zizmor --offline .
	node_modules/.bin/tsc -p extension

# The extension is plain JavaScript loaded as is; TypeScript only checks it
# against Chrome's API types (`// @ts-check` and JSDoc), it never emits.
node_modules: package.json package-lock.json
	npm ci --ignore-scripts --no-fund --no-audit
	touch node_modules

# Registers bin/atc as the extension's native host with your installed
# browsers, without touching the default browser. For trying the extension
# from a checkout; `atc native-host uninstall` undoes it.
native-host-dev: build icons
	./bin/atc native-host install --exec $(CURDIR)/bin/atc

fmt:
	cargo fmt --all

# Installs a static binary and registers it as the default browser (Linux).
install:
	cargo build --locked --release --target $(MUSL) -p atc
	mkdir -p $(dir $(BIN))
	install -m 755 target/$(MUSL)/release/atc $(BIN)
	$(BIN) install --exec $(BIN)
	$(BIN) check

uninstall:
	$(BIN) uninstall

macos-app: icons
	./packaging/macos/build.sh

# Renders the app icon PNGs from the SVG masters (needs rsvg-convert), light
# and dark. The extension has no dark icon: Chrome's manifest can't declare one.
ICON_SIZES := 16 32 48 64 128 256 512 1024
# The sizes Chrome asks an extension for (toolbar, extensions page, store).
EXTENSION_ICON_SIZES := 16 32 48 128
icons:
	mkdir -p assets/icon/png
	for s in $(ICON_SIZES); do \
		rsvg-convert -w $$s -h $$s assets/icon/atc.svg -o assets/icon/png/atc-$$s.png; \
		rsvg-convert -w $$s -h $$s assets/icon/atc-dark.svg -o assets/icon/png/atc-dark-$$s.png; \
	done
	mkdir -p extension/icons
	for s in $(EXTENSION_ICON_SIZES); do cp assets/icon/png/atc-$$s.png extension/icons/; done

# Linux only: the scripts drive xdg-open and GNU coreutils.
e2e: build
	./tests/e2e/route.sh $(CURDIR)/bin/atc
	./tests/e2e/xdg-open.sh $(CURDIR)/bin/atc
	./tests/e2e/installer.sh $(CURDIR)/bin/atc
	./tests/e2e/native-host.sh $(CURDIR)/bin/atc

# Times `atc test` as a fresh process per link (crates/atc/benches/route.rs).
# On Linux it builds the static musl target, like a release: musl's
# allocator is where the glob regression showed. Flags go in BENCH_ARGS.
BENCH_TARGET := $(if $(filter Linux,$(UNAME)),--target $(MUSL))
bench:
	cargo bench --locked -p atc --bench route $(BENCH_TARGET) -- $(BENCH_ARGS)

# Times the working tree against atc built at BASE (a commit), alternating
# the two binaries run by run, and also appends the table to BENCH_OUT when
# set (CI passes the job summary). BASE needs no benchmark of its own; if it
# doesn't build, this tree is timed alone. The base gets its own target dir:
# cargo hashes workspace crates by their path relative to the workspace, so
# in a shared one it takes the base for the tree it already built.
BENCH_BASE_BIN := target/bench-base/target/$(if $(BENCH_TARGET),$(MUSL)/)release/atc
bench-compare:
	@test -n "$(BASE)" || { echo "usage: make bench-compare BASE=<commit>"; exit 1; }
	rm -rf target/bench-base target/bench-base-atc
	mkdir -p target/bench-base
	@if git cat-file -e "$(BASE)^{commit}" 2>/dev/null \
		&& git archive "$(BASE)" | tar -x -C target/bench-base \
		&& (cd target/bench-base && cargo build --locked --release -p atc $(BENCH_TARGET)) \
		&& cp $(BENCH_BASE_BIN) target/bench-base-atc; then :; \
	else \
		echo "bench-compare: can't build atc at $(BASE); timing this tree alone"; \
	fi
	against=; [ ! -x target/bench-base-atc ] || against="--against $(CURDIR)/target/bench-base-atc"; \
	$(MAKE) bench BENCH_ARGS="$$against $(if $(BENCH_OUT),--out $(BENCH_OUT))"

# Maintainers only (see CONTRIBUTING.md). Prepares release NEXT=X.Y.Z on a
# clean main: sets the version in Cargo.toml, Cargo.lock and the extension's
# manifest, writes CHANGELOG.md, then commits and tags, both signed with your
# git signing key. Pushing is up to you.
# Plain X.Y.Z only: Chrome refuses a manifest version like 1.0.0-rc.1.
release:
	@echo "$(NEXT)" | grep -Eq '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$$' || { echo "usage: make release NEXT=X.Y.Z"; exit 1; }
	@test "$$(git branch --show-current)" = main || { echo "releases are made from main"; exit 1; }
	@test -z "$$(git status --porcelain)" || { echo "commit or stash your changes first"; exit 1; }
	@! git rev-parse -q --verify "refs/tags/v$(NEXT)" >/dev/null || { echo "tag v$(NEXT) already exists"; exit 1; }
	@git cliff --tag v$(NEXT) --unreleased --strip all 2>/dev/null | grep -q '^- ' || { echo "nothing to release: no feat, fix or perf commits since the last release"; exit 1; }
	$(MAKE) lint test e2e
	sed -i.bak 's/^version = ".*"/version = "$(NEXT)"/' Cargo.toml && rm Cargo.toml.bak
	sed -i.bak 's/"version": ".*"/"version": "$(NEXT)"/' extension/manifest.json && rm extension/manifest.json.bak
	cargo update --workspace --offline
	git cliff --tag v$(NEXT) --output CHANGELOG.md
	git add Cargo.toml Cargo.lock extension/manifest.json CHANGELOG.md
	git commit -S -m "chore: release v$(NEXT)"
	git tag -s v$(NEXT) -m "atc v$(NEXT)"
	@echo "Check the commit and CHANGELOG.md, then: git push --atomic origin main v$(NEXT)"

# What CI attaches to a release, for this machine:
# dist/atc-<target>.tar.gz with the static binary (Linux) or atc.app (macOS).
release-artifact:
	@test "$(VERSION)" = "v$(CARGO_VERSION)" || { echo "tag $(VERSION) doesn't match Cargo version $(CARGO_VERSION)"; exit 1; }
	@test "$(MANIFEST_VERSION)" = "$(CARGO_VERSION)" || { echo "extension version $(MANIFEST_VERSION) doesn't match Cargo version $(CARGO_VERSION)"; exit 1; }
	mkdir -p dist
ifeq ($(UNAME),Linux)
	cargo build --locked --release --target $(MUSL) -p atc
	@! readelf -l target/$(MUSL)/release/atc | grep -q 'program interpreter' || { echo "atc is not statically linked"; exit 1; }
	tar -czf dist/atc-$(MUSL).tar.gz -C target/$(MUSL)/release atc
else
	$(MAKE) macos-app
	@! otool -L dist/atc.app/Contents/MacOS/atc dist/atc.app/Contents/MacOS/atc-shim | grep /nix/store || { echo "atc.app links against /nix/store"; exit 1; }
	tar -czf dist/atc-$(DARWIN).tar.gz -C dist atc.app
endif
