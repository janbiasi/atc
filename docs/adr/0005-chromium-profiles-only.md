# Chromium profiles only; no spaces, workspaces or Firefox

A target is a Chromium-based browser plus one of its profiles. That is the only thing atc can reliably point a link at
from outside: every Chromium browser accepts `--profile-directory`, lists its profiles in `Local State`, and hands the
URL to an already running instance. Arc's Spaces have no equivalent. Vivaldi and Edge workspaces exist but can't be
chosen from the command line, so atc treats them as out of reach. Firefox profiles (`-P`) work differently (separate
instances, a different profile list) and are left out until someone needs them.

## Consequences

- "Profile" in this project always means a Chromium profile; adding Firefox would mean generalising the profile and
  target concepts, not just adding a browser entry.
- A custom `[browsers.x]` entry with a command is still assumed to speak Chromium's flags.
