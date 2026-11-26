PREFIX ?= $(HOME)/.local
BIN := $(PREFIX)/bin/atc
UNAME := $(shell uname -s)
DARWIN := aarch64-apple-darwin
# Installed builds are static: a devenv-built binary links against
# /nix/store, and the installed link handler must survive a Nix GC.
MUSL := x86_64-unknown-linux-musl

.PHONY: build test e2e lint fmt install uninstall macos-app icons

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

lint:
	cargo fmt --all --check
	cargo clippy --locked --workspace --all-targets -- -D warnings
ifeq ($(UNAME),Linux)
	cargo clippy --locked --workspace --all-targets --target $(DARWIN) -- -D warnings
endif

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
icons:
	mkdir -p assets/icon/png
	for s in $(ICON_SIZES); do rsvg-convert -w $$s -h $$s assets/icon/atc.svg -o assets/icon/png/atc-$$s.png; done

# Linux only: the scripts drive xdg-open and GNU coreutils.
e2e: build
	./tests/e2e/route.sh $(CURDIR)/bin/atc
	./tests/e2e/xdg-open.sh $(CURDIR)/bin/atc
	./tests/e2e/installer.sh $(CURDIR)/bin/atc
