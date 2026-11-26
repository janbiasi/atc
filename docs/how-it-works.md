# How atc routes a link

What happens between clicking a link in some app and the page opening in a
browser profile. The words used here are defined in
[CONTEXT.md](../CONTEXT.md).

## From click to decision

The system hands the link to atc as its default browser: `xdg-open` on
Linux, the `atc.app` shim on macOS. atc works out where the link came from,
loads the config and picks a target. Nothing here touches the browser yet,
which is why `atc test` can stop at the end and print the decision.

```mermaid
flowchart TD
    app([An app opens a link]) --> handler["xdg-open (Linux)<br/>atc.app shim (macOS)"]
    handler --> open["atc open URL"]
    open --> src{"--source given?"}
    src -- yes --> srcflag[Sources from the flags]
    src -- "no (Linux)" --> srcproc["Sources from atc's parent processes<br/>e.g. xdg-open, slack, systemd"]
    srcflag --> load
    srcproc --> load
    load["Load config.toml and config.local.toml"] --> cfgok{Config readable?}
    cfgok -- no --> empty["Empty config: every link<br/>goes to the detected browser"]
    cfgok -- yes --> overlay["Overlay rules first, then the config's.<br/>A broken overlay is ignored."]
    empty --> parse
    overlay --> parse
    parse{URL or existing file?} -- no --> skip[Skip the argument and log it]
    parse -- yes --> rules["Try the rules in order"]
    rules --> match{"A URL pattern and a<br/>source pattern match?"}
    match -- "yes (first rule wins)" --> ruletarget["Target: that rule's browser and profile"]
    match -- no rule matches --> deftarget[Target: the default target]
    ruletarget --> decision([Decision])
    deftarget --> decision
    decision -- atc test --> print[Print the rule, target and command]
    decision -- atc open --> launch[[From decision to browser]]
```

A rule's empty `url` or `source` list doesn't constrain it, so a rule with
only `url` patterns matches links from any app. Routing lives in
`atc_core::route` and is pure: the config, the URL and the sources go in, a
decision comes out.

## From decision to browser

A decision can still fail on this machine: the profile may not exist here,
or the browser may not be installed. atc never drops a link
([ADR 0003](adr/0003-never-drop-a-link.md)), so it works through a list of
attempts and stops at the first one that launches. Attempts that end up the
same as an earlier one are skipped.

```mermaid
flowchart TD
    decision([Decision]) --> a1["1. The decided target"]
    a1 -- fails --> a2["2. The default target<br/>(only when a rule matched)"]
    a2 -- fails --> a3["3. The default browser, no profile"]
    a3 -- fails --> a4["4. The detected browser, no profile"]
    a4 -- fails --> fail(["Log the errors, exit 1"])
    a1 -- launches --> ok(["Log scheme://host -> target"])
    a2 -- launches --> ok
    a3 -- launches --> ok
    a4 -- launches --> ok
```

Each attempt runs the same steps, and any of them can fail it:

```mermaid
flowchart TD
    start([Attempt: browser and profile]) --> find["Find the browser.<br/>None named: the detected one"]
    find --> resolve["Find the profile folder<br/>(see below)"]
    resolve --> exe[Find the executable]
    exe --> guard{"Would it hand the link back<br/>to xdg-open, open or atc?"}
    guard -- yes --> refuse([Fail: it would loop])
    guard -- no --> spawn["Start it detached:<br/>--profile-directory=FOLDER URL"]
    spawn --> launched([Launched])
```

Every failed attempt is logged before the next one runs, so a link that
opened in the wrong profile leaves a trace in `~/.local/state/atc/atc.log`.
The log has the scheme and host only, because link paths often carry login
tokens. `atc check` runs the browser and profile steps for the default
target and every rule without opening anything.

The browser gets the URL exactly as atc received it. A running browser
takes the link over its single-instance socket, and the process atc started
exits right away.

## Finding the profile folder

Rules name profiles the way the browser shows them ("Work"), because the
folders behind them (`Default`, `Profile 3`) depend on the order profiles
were created and differ between machines. Each Chromium browser keeps the
mapping in `Local State` in its user data directory:

```json
{ "profile": { "info_cache": {
    "Default":   { "name": "Personal" },
    "Profile 3": { "name": "Work" }
} } }
```

atc reads that file every time it resolves a profile and keeps no copy, so
new and renamed profiles count as soon as the browser has saved the file.

```mermaid
flowchart TD
    want(["profile = ..."]) --> isempty{Empty?}
    isempty -- yes --> noflag(["No --profile-directory flag:<br/>the browser picks"])
    isempty -- no --> read{Local State readable?}
    read -- no --> looks{"Looks like a folder?<br/>Default, Profile N"}
    looks -- yes --> asis([Use it as the folder])
    looks -- no --> err1(["Error: can't resolve"])
    read -- yes --> isdir{Is it a folder name?}
    isdir -- yes --> asis
    isdir -- no --> byname["Compare with the display names,<br/>ignoring case"]
    byname --> hits{How many match?}
    hits -- one --> found(["Use that profile's folder"])
    hits -- none --> err2([Error listing the profile names])
    hits -- several --> err3([Error: use the folder name instead])
```

An error here fails only this attempt, and the next attempt from the chart
above runs. When you rename a profile in the browser, rules that use the old
name send their links to the default target until you update them.
`atc check` shows which rules are affected.
