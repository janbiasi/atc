PREFIX ?= $(HOME)/.local
BIN := $(PREFIX)/bin/atc

.PHONY: build test e2e lint fmt install uninstall macos-app

build:
	go build -o bin/atc ./cmd/atc

test:
	go vet ./...
	go test ./...
	GOOS=darwin GOARCH=arm64 go vet ./...

lint:
	golangci-lint run ./...
	GOOS=darwin GOARCH=arm64 golangci-lint run ./...

fmt:
	gofmt -w .
	goimports -w .

# Installs the binary and registers it as the default browser (Linux).
install:
	mkdir -p $(dir $(BIN))
	go build -o $(BIN) ./cmd/atc
	$(BIN) install --exec $(BIN)
	$(BIN) check

uninstall:
	$(BIN) uninstall

macos-app:
	./build/package/macos/build.sh

e2e:
	go build -o bin/atc ./cmd/atc
	./test/e2e/route.sh $(CURDIR)/bin/atc
	./test/e2e/xdg-open.sh $(CURDIR)/bin/atc
