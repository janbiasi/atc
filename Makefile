PREFIX ?= $(HOME)/.local
BIN := $(PREFIX)/bin/atc
UNAME := $(shell uname -s)
DARWIN := aarch64-apple-darwin
# Installed and released Linux builds are static: a devenv-built binary
# links against /nix/store, and the installed link handler must survive a
# Nix GC.
MUSL := $(shell uname -m | sed 's/arm64/aarch64/')-unknown-linux-musl
# The release tag a release build is for; must match the Cargo version.
CARGO_VERSION := $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
VERSION ?= v$(CARGO_VERSION)
SHELL_SCRIPTS := install.sh tests/e2e/*.sh packaging/macos/build.sh

.PHONY: build test e2e lint fmt install uninstall macos-app icons release-artifact native-host-dev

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

# Renders the app icon PNGs from the SVG master (needs rsvg-convert).
ICON_SIZES := 16 32 48 64 128 256 512 1024
# The sizes Chrome asks an extension for (toolbar, extensions page, store).
EXTENSION_ICON_SIZES := 16 32 48 128
icons:
	mkdir -p assets/icon/png
	for s in $(ICON_SIZES); do rsvg-convert -w $$s -h $$s assets/icon/atc.svg -o assets/icon/png/atc-$$s.png; done
	mkdir -p extension/icons
	for s in $(EXTENSION_ICON_SIZES); do cp assets/icon/png/atc-$$s.png extension/icons/; done

# Linux only: the scripts drive xdg-open and GNU coreutils.
e2e: build
	./tests/e2e/route.sh $(CURDIR)/bin/atc
	./tests/e2e/xdg-open.sh $(CURDIR)/bin/atc
	./tests/e2e/installer.sh $(CURDIR)/bin/atc
	./tests/e2e/native-host.sh $(CURDIR)/bin/atc

# What CI attaches to a release, for this machine:
# dist/atc-<target>.tar.gz with the static binary (Linux) or atc.app (macOS).
release-artifact:
	@test "$(VERSION)" = "v$(CARGO_VERSION)" || { echo "tag $(VERSION) doesn't match Cargo version $(CARGO_VERSION)"; exit 1; }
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
