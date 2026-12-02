# Security

atc is a personal project without a support promise, but security reports are welcome, even while it doesn't take issues
or pull requests from others.

## Reporting a problem

Report it privately on GitHub: open the repository's Security tab and choose
[Report a vulnerability](https://github.com/janbiasi/atc/security/advisories/new). Don't open a public issue,
discussion or pull request for it.

Include the atc version (`atc version`), your OS and browser, and the steps that show the problem. I'll answer when I
can; there is no fixed response time.

## Supported versions

Only the latest release gets fixes. `atc update` installs it.

## What counts

For example:

- `install.sh` or `atc update` installing something other than the release's checked assets.
- The native messaging host or the extension letting a web page or another extension act through atc.
- The log or any other file atc writes keeping more of a link than its scheme and host.
- A config or link that makes atc run something other than the configured browser.

Rules that send a link to the wrong profile are bugs, not security problems.
