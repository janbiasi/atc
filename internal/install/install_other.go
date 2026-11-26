//go:build !linux

package install

import "errors"

// On macOS a default browser must be an .app bundle that declares the http
// and https URL schemes and receives links as Apple Events (not argv). That
// shim is not written yet; see README "macOS".
var errUnsupported = errors.New("install is not implemented on this OS yet: macOS needs a small .app shim (see README)")

func Install(exe string, dryRun bool, log func(string)) error { return errUnsupported }

func Uninstall(dryRun bool, log func(string)) error { return errUnsupported }
