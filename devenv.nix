{ pkgs, lib, ... }:

{
  languages.rust = {
    enable = true;
    channel = "stable";
    components = [ "rustc" "cargo" "clippy" "rustfmt" "rust-analyzer" "rust-src" ];
    targets = [
      # `make test` / `make lint` check the macOS build from Linux, so a
      # darwin-only break shows up before anyone builds on a Mac.
      "aarch64-apple-darwin"
      # `make install` builds a static binary: a devenv-built binary links
      # against /nix/store, and the installed link handler must keep working
      # after a Nix garbage collection.
      "x86_64-unknown-linux-musl"
      # The same for release builds on ARM Linux runners.
      "aarch64-unknown-linux-musl"
    ];
  };

  packages =
    [ pkgs.gnumake
      # rsvg-convert, for `make icons`.
      pkgs.librsvg
      # `make lint` checks the shell scripts and the GitHub workflows.
      pkgs.shellcheck
      pkgs.actionlint
      pkgs.zizmor
      # `make lint` type-checks the extension with tsc.
      pkgs.nodejs
      # `make release` writes CHANGELOG.md from the commit messages.
      pkgs.git-cliff
    ]
    # xdg-open / xdg-mime are what `make e2e` drives on Linux.
    ++ lib.optionals pkgs.stdenv.isLinux [ pkgs.xdg-utils ];

  # Every command lives in the Makefile; devenv only names it, so the shell,
  # the git hooks and CI can't drift apart.
  tasks = {
    "rust:build" = {
      exec = "make build";
      description = "Build bin/atc";
    };
    "rust:test" = {
      exec = "make test";
      description = "Unit tests, plus a check of the macOS build";
    };
    "rust:e2e" = {
      exec = "make e2e";
      description = "End-to-end scripts: routing, the xdg-open path, install.sh and atc update (Linux)";
    };
    "rust:lint" = {
      exec = "make lint";
      description = "rustfmt --check, clippy (Linux and macOS), shellcheck, actionlint, zizmor";
    };
    "rust:fmt" = {
      exec = "make fmt";
      description = "Format the code";
    };
    "atc:install" = {
      exec = "make install";
      description = "Install a static ~/.local/bin/atc and make it the default browser (changes your system)";
    };
    "atc:uninstall" = {
      exec = "make uninstall";
      description = "Restore the previous default browser";
    };
  } // lib.optionalAttrs pkgs.stdenv.isDarwin {
    "macos:app" = {
      exec = "make macos-app";
      description = "Build dist/atc.app (untested)";
    };
  };

  # Hooks run with the committer's PATH, not the devenv shell's, so they go
  # through `devenv tasks run` to get the pinned toolchain.
  git-hooks.hooks = {
    trim-trailing-whitespace.enable = true;
    end-of-file-fixer.enable = true;
    lint = {
      enable = true;
      name = "rustfmt and clippy";
      entry = "devenv tasks run rust:lint";
      language = "system";
      pass_filenames = false;
      files = "\\.rs$|Cargo\\.(toml|lock)$";
    };
    test = {
      enable = true;
      name = "unit tests";
      entry = "devenv tasks run rust:test";
      language = "system";
      pass_filenames = false;
      files = "\\.rs$|Cargo\\.(toml|lock)$";
    };
  };

  enterTest = "make test e2e";
}
