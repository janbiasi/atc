//go:build unix

package browser

import (
	"os/exec"
	"syscall"
)

// detach puts the browser in its own session so it outlives atc and is not
// tied to the terminal or app that opened the link.
func detach(cmd *exec.Cmd) {
	cmd.SysProcAttr = &syscall.SysProcAttr{Setsid: true}
}
