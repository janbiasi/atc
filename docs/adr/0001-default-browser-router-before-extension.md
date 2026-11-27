# Route external links as the default browser; in-browser routing comes later

atc registers itself as the system's default browser and starts the real browser with `--profile-directory`. This covers
the main part of Arc's Air Traffic Control (links opened from other apps) with a single binary and no browser extension.
A running Chromium browser takes the URL over through its single-instance socket, so this is reliable.

Links clicked inside the browser can't be moved this way: an extension can't open a tab in another profile. That needs
an extension that sends the URL to a native host, which then starts the browser in the target profile. It is deferred
until external routing has been used for real.

## Consequences

- The native host must call the same pure routing function as the CLI, so rules behave the same in both paths.
- In-browser routing will have to answer "which profile am I in?" (Chrome doesn't tell the extension or the native
  host), avoid redirect loops, and never intercept server/client redirects or POST navigations, since that breaks
  OAuth/SSO logins.
