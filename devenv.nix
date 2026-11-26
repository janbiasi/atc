{ pkgs, lib, ... }:

let
  # One definition shared by the shell, the tasks and the git hook.
  go = pkgs.go;
  golangci-lint = pkgs.golangci-lint;

  # Git hooks run with the committer's PATH, not the devenv shell's, so a
  # system `go` newer than the one golangci-lint was built with would win and
  # fail with "export data version N is greater than maximum supported".
  # Put the pinned toolchain first and lint one package dir at a time.
  golangci-lint-hook = pkgs.writeShellScript "precommit-golangci-lint" ''
    set -e
    export PATH=${go}/bin:$PATH
    export GOTOOLCHAIN=local
    for dir in $(echo "$@" | xargs -n1 dirname | sort -u); do
      ${golangci-lint}/bin/golangci-lint run ./"$dir"
    done
  '';
in
{
  languages.go = {
    enable = true;
    package = go;
  };

  packages =
    [
      golangci-lint
      pkgs.gnumake
      pkgs.gopls
      pkgs.gotools
    ]
    # xdg-open / xdg-mime are what `make e2e` drives on Linux.
    ++ lib.optionals pkgs.stdenv.isLinux [ pkgs.xdg-utils ];

  env.GOTOOLCHAIN = "local";

  # Every command lives in the Makefile; devenv only names it, so the shell,
  # the git hook and CI can't drift apart.
  tasks = {
    "go:build" = {
      exec = "make build";
      description = "Build bin/atc";
    };
    "go:test" = {
      exec = "make test";
      description = "Vet (Linux and darwin) and run unit tests";
    };
    "go:e2e" = {
      exec = "make e2e";
      description = "Route links and the full xdg-open path against a stub browser";
    };
    "go:lint" = {
      exec = "make lint";
      description = "Run golangci-lint";
    };
    "go:fmt" = {
      exec = "make fmt";
      description = "Format Go files";
    };
    "atc:install" = {
      exec = "make install";
      description = "Install ~/.local/bin/atc and make it the default browser (changes your system)";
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

  git-hooks.hooks = {
    trim-trailing-whitespace.enable = true;
    end-of-file-fixer.enable = true;
    gofmt.enable = true;
    golangci-lint = {
      enable = true;
      package = golangci-lint;
      entry = toString golangci-lint-hook;
    };
    test = {
      enable = true;
      name = "unit tests";
      entry = "devenv tasks run go:test";
      language = "system";
      pass_filenames = false;
    };
  };

  enterTest = "make test e2e";
}
