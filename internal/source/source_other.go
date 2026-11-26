//go:build !linux

package source

// Ancestors is not available here. On macOS links arrive as Apple Events, and
// the sending app has to be read from the event by the .app shim, which then
// passes it to `atc open --source <app>`.
func Ancestors() []string { return nil }
