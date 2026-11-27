# Rule matching: first match wins, URL and source both must match, any ancestor is a source

Rules are evaluated top to bottom and the first match wins, so precedence is visible in the file order (the overlay's
rules come first). Within a rule, URL patterns and source patterns are combined with AND: "GitHub links from Slack go to
Work" is one rule, and "either" is written as two rules. A bare domain includes its subdomains, because users mean
"github.com and gist.github.com" far more often than the exact host. On Linux, a source pattern matches any process up
the chain that opened the link, not only the direct parent, because the direct parent is usually `xdg-open`, `gio` or a
shell.

## Considered options

- OR between URL and source: simpler to explain, but then there is no way to express "only links from this app to this
  site".
- Most specific rule wins: no ordering to think about, but "specific" is hard to define across URL, path, regex and
  source patterns, and harder to debug than "the first one".

## Consequences

- Changing any of this silently re-routes existing configs, so it needs a config version or a migration.
- A source pattern like a terminal's name catches every link opened from anything started in that terminal.
  `atc test URL` shows the chain.
