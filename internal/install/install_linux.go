// Package install registers atc as the system's default browser.
package install

import (
	"errors"
	"fmt"
	"io/fs"
	"os"
	"os/exec"
	"path/filepath"
	"strings"

	"github.com/janbiasi/atc/internal/config"
)

const desktopID = "atc.desktop"

// MimeTypes atc handles.
var MimeTypes = []string{
	"x-scheme-handler/http",
	"x-scheme-handler/https",
	"text/html",
	"application/xhtml+xml",
}

func applicationsDir() string {
	if d := os.Getenv("XDG_DATA_HOME"); d != "" {
		return filepath.Join(d, "applications")
	}
	h, _ := os.UserHomeDir()
	return filepath.Join(h, ".local", "share", "applications")
}

func previousFile() string { return filepath.Join(config.StateDir(), "previous-defaults") }

// DesktopEntry returns the .desktop file content for the given atc binary.
func DesktopEntry(exe string) string {
	return fmt.Sprintf(`[Desktop Entry]
Type=Application
Name=atc
GenericName=Link router
Comment=Opens links in the right browser profile
Exec=%s open %%U
Terminal=false
NoDisplay=true
Categories=Network;WebBrowser;
MimeType=%s;
`, exe, strings.Join(MimeTypes, ";"))
}

// Install writes atc.desktop and makes it the handler for web links. It
// remembers the previous handlers once, so Uninstall can restore them.
// Running it again is safe.
func Install(exe string, dryRun bool, log func(string)) error {
	// xdg-open's generic launcher (used on Hyprland, sway, ...) splits Exec=
	// on whitespace and ignores quoting, so such paths can't work.
	if strings.ContainsAny(exe, " \t\n\"'\\$`%") {
		return fmt.Errorf("the atc path %q contains spaces or special characters, which xdg-open can't launch; install atc somewhere like ~/.local/bin and pass --exec", exe)
	}
	desktop := filepath.Join(applicationsDir(), desktopID)
	log("write " + desktop)
	if !dryRun {
		if err := os.MkdirAll(filepath.Dir(desktop), 0o755); err != nil {
			return err
		}
		if err := os.WriteFile(desktop, []byte(DesktopEntry(exe)), 0o644); err != nil {
			return err
		}
	}

	if _, err := os.Stat(previousFile()); errors.Is(err, fs.ErrNotExist) {
		var lines []string
		for _, t := range MimeTypes {
			if prev := queryDefault(t); prev != "" && prev != desktopID {
				lines = append(lines, t+"="+prev)
			}
		}
		if len(lines) == 0 {
			log("warning: could not read the current default browser; `atc uninstall` won't be able to restore it")
		} else {
			log(fmt.Sprintf("remember previous handlers in %s: %s", previousFile(), strings.Join(lines, ", ")))
		}
		if !dryRun && len(lines) > 0 {
			if err := os.MkdirAll(config.StateDir(), 0o700); err != nil {
				return err
			}
			if err := os.WriteFile(previousFile(), []byte(strings.Join(lines, "\n")+"\n"), 0o644); err != nil {
				return err
			}
		}
	}

	if err := run(dryRun, log, "xdg-mime", append([]string{"default", desktopID}, MimeTypes...)...); err != nil {
		return err
	}
	if _, err := exec.LookPath("update-desktop-database"); err == nil {
		_ = run(dryRun, log, "update-desktop-database", applicationsDir())
	}
	return nil
}

// Uninstall restores the remembered handlers and removes atc.desktop.
func Uninstall(dryRun bool, log func(string)) error {
	data, err := os.ReadFile(previousFile())
	if err != nil {
		return fmt.Errorf("no remembered handlers (%w); set your browser as default by hand, e.g. xdg-mime default brave-origin.desktop %s", err, strings.Join(MimeTypes, " "))
	}
	byHandler := map[string][]string{}
	var order []string
	for line := range strings.Lines(string(data)) {
		t, handler, ok := strings.Cut(strings.TrimSpace(line), "=")
		if !ok {
			continue
		}
		if _, seen := byHandler[handler]; !seen {
			order = append(order, handler)
		}
		byHandler[handler] = append(byHandler[handler], t)
	}
	if len(order) == 0 {
		return fmt.Errorf("%s lists no handlers; set your browser as default by hand, e.g. xdg-mime default brave-origin.desktop %s", previousFile(), strings.Join(MimeTypes, " "))
	}
	for _, h := range order {
		if err := run(dryRun, log, "xdg-mime", append([]string{"default", h}, byHandler[h]...)...); err != nil {
			return err
		}
	}
	desktop := filepath.Join(applicationsDir(), desktopID)
	log("remove " + desktop + " and " + previousFile())
	if !dryRun {
		_ = os.Remove(desktop)
		_ = os.Remove(previousFile())
	}
	return nil
}

func queryDefault(mime string) string {
	out, err := exec.Command("xdg-mime", "query", "default", mime).Output()
	if err != nil {
		return ""
	}
	return strings.TrimSpace(string(out))
}

func run(dryRun bool, log func(string), name string, args ...string) error {
	log("run " + name + " " + strings.Join(args, " "))
	if dryRun {
		return nil
	}
	out, err := exec.Command(name, args...).CombinedOutput()
	if err != nil {
		return fmt.Errorf("%s: %w: %s", name, err, strings.TrimSpace(string(out)))
	}
	return nil
}
