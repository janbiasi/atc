// Package source finds out which app opened a link.
package source

import (
	"os"
	"path/filepath"
	"strconv"
	"strings"
)

// Ancestors returns process names from atc's parent up to (not including)
// init, e.g. [xdg-open slack systemd]. Each process contributes its comm
// name and its executable's base name when they differ.
//
// Links routed through xdg-desktop-portal (Flatpak apps) show the portal,
// not the app.
func Ancestors() []string {
	var names []string
	seen := map[string]bool{}
	add := func(n string) {
		n = strings.TrimSpace(n)
		if n != "" && !seen[n] {
			seen[n] = true
			names = append(names, n)
		}
	}
	pid := os.Getppid()
	for depth := 0; pid > 1 && depth < 64; depth++ {
		dir := filepath.Join("/proc", strconv.Itoa(pid))
		if comm, err := os.ReadFile(filepath.Join(dir, "comm")); err == nil {
			add(string(comm))
		}
		if exe, err := os.Readlink(filepath.Join(dir, "exe")); err == nil {
			add(filepath.Base(strings.TrimSuffix(exe, " (deleted)")))
		}
		pid = parentOf(dir)
	}
	return names
}

// parentOf reads the PPid field from /proc/<pid>/status.
func parentOf(dir string) int {
	data, err := os.ReadFile(filepath.Join(dir, "status"))
	if err != nil {
		return 0
	}
	for line := range strings.SplitSeq(string(data), "\n") {
		if v, ok := strings.CutPrefix(line, "PPid:"); ok {
			n, _ := strconv.Atoi(strings.TrimSpace(v))
			return n
		}
	}
	return 0
}
