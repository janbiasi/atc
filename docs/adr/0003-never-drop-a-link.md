# Never drop a link: fall back instead of failing

atc sits in the path of every link the user clicks outside the browser, so a mistake in it would silently swallow
clicks. When a link's target can't be launched (profile missing on this machine, unknown browser, broken config), atc
falls back to the default target, then to the default browser without a profile, then to the first detected browser.
Failures are logged, and `atc check` reports them, instead of surfacing as an error dialog. A broken overlay is ignored
so the shared config still applies.

## Consequences

- A typo in a rule doesn't show up as a failure; it shows up as links opening in the default profile. `atc check` and
  `atc test URL` are how users find it.
- atc refuses to launch commands that hand the link back to the system's URL handler (`xdg-open`, `open`, atc itself),
  which would loop.
