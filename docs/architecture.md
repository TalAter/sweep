# Architecture

Sweep separates terminal interaction from execution. `tui` owns one Ratatui
session, from command entry through fetch, analysis, and approval. It returns a
decision and restores the terminal before `app` saves or executes a script.
Parsing, downloads, provider communication, and storage have independent modules;
the session coordinates them without owning persistence.

## CLI commands

`src/cli.rs` defines the launch forms used by both dispatch and generated
`--help`. Add commands there with their descriptions so help stays in sync.
`--help` and `--version` exit before loading configuration or opening storage;
the version comes from Cargo package metadata.
Help reuses terminal color detection, with plain output for pipes unless color is
forced. A single shine pass requires truecolor, a TTY, and known dimensions that
fit the full help without wrapping. CI, `TERM=dumb`, `NO_COLOR`, and enabled
`SWEEP_NO_ANIMATION` disable animation; a resize stops it. Help never changes
cursor visibility. Theme detection uses the existing override/cache/probe lookup
without persisting a cache; its probe restores terminal modes. Icy palettes use
pale blues on dark backgrounds and deeper blues on light backgrounds.

## Install command parsing

Shell words preserve quoted spaces, empty arguments, concatenated quoted segments,
and backslash escapes without evaluating a shell. The fetcher must name one HTTP(S)
URL word (also accepting curl's `--url=` form); URLs embedded in header text do not
select the installer. Multiple URL words and sudo options are refused rather than
silently changing the download or execution identity. Plain sudo remains supported.
Unescaped `$` (including double-quoted `$VAR`), unquoted leading `~`, and
arbitrary command substitution are refused; use explicit values or single-quoted
or escaped literals. The recognized `shell -c "$(fetcher ...)"` installer wrapper
remains supported without evaluating the substitution.
Runner shell options other than standalone `-s` are refused, rather than
converted to script arguments. Use `-s --` for script arguments starting with
`-` or `+`.

## Approval and analysis

Two isolated analysis passes run concurrently: one explains the script, the other
checks attempts to manipulate the reviewer. Only an explicitly clean manipulation
result allows an unqualified summary. Danger and untrusted analysis require typing
`install`; other resolved states ask “Run installer?” with No selected by default. N/Y
choose immediately; Left/Right select No/Yes and Enter confirms the selection.

Analysis failure stays visible in the review and does not prevent approval.
Detected manipulation always requires typing `install`, even when analysis fails.
Fetch failure ends the session because there are no script bytes to approve.
Both passes receive URL provenance and the command with recognized secret values
redacted. Analysis never executes downloaded content.
The Claude CLI disables built-in and MCP tools and loads an explicitly empty,
strict MCP configuration for both passes.

## Execution and persistence

Approved bytes are saved before they are sent to the shell. The shell receives
`-s --`, parsed arguments, and environment overrides; it can still prompt
through its controlling terminal. Startup and loader overrides are rejected,
shell lookup uses Sweep's PATH, and zsh user startup files are disabled.
Terminal UI and errors use stderr; `list` uses stdout. Installers are never
retried automatically.

SQLite records invocations separately from packages. A package is keyed by its
source URL and created only on the approved execution path. The package and a
`running` invocation commit together before spawning; the final invocation
result and package status update commit together. The installer owns a
foreground process group; signals reach its children, and Sweep restores
terminal ownership before recording the result. Signal handling stays active
through the final database transaction. An uncatchable termination leaves the
unfinished invocation as evidence of an attempt whose outcome is unknown. A
successful rerun preserves the first installation time; a failed rerun does not
erase a successful installation. Cancellation records the committed attempt
without creating a package or script file. Cancelling command entry before
submission records nothing.

Script files are keyed by SHA-256 and published atomically, so readers cannot see
partial writes. Invocation hashes are fingerprints, not foreign keys into that
cache. Download limits apply while streaming, including after decompression.

## Configuration

Configuration is read-only JSONC. `SWEEP_CONFIG` overlays whole top-level
fields, not nested provider entries. Provider keys can reference environment
variables. Absent providers produce a no-analysis state; misconfigured providers
display their failure reason. Neither implicitly approves execution. Canned
responses from `SWEEP_TEST_RESPONSES` and the wizard's `SWEEP_MODELS_URL` catalog
override are available only in debug builds.
Unreadable or malformed configuration stops startup with an error.

## First-run setup

The setup wizard runs only when `config.jsonc` is absent (NotFound) and
`SWEEP_CONFIG` is empty, for both launch forms before any fetch; `list` never
triggers it. An existing file, even empty, skips it so a user who deliberately
emptied the file is not re-prompted; a dangling symlink or unreadable file is
left for the config loader. A non-empty `SWEEP_CONFIG` already supplies a
configuration. Without a stderr TTY it explains and exits 2.

Cancelling (Esc, Ctrl-C, SIGINT/SIGTERM/SIGHUP, even while queued input is still
being drained) writes nothing: no config, schema, database, or cache. Finishing
with nothing checked is a deliberate hatch (`finish_without_llm`): the session
runs without analysis until a provider is added. Every entry is validated with
the session's resolver before anything is written; the config is never written
over a `config.jsonc` that appeared meanwhile. The same run reloads the file and
reuses the wizard's terminal appearance probe. The models.dev and appearance
caches are published only after the config.

The welcome screen opens with an animation (`src/wizard/intro`): an installer's
source floods the terminal and a curling broom scrubs it off the finished card.
The script text is decoration and is never run. Each frame is a pure function of
elapsed time, so slow drawing drops frames instead of stretching the animation,
and drawing stops once it settles. It needs 256 colors and room for the house
beside the logo; otherwise, or under the same environment opt-outs as help, the
finished card appears at once. Until the card is readable, Esc, Ctrl-C, and
signals cancel and any other key only reveals it.
Before it starts, a terminal the environment does not identify is asked for its
24-bit color support and its name (`tui::dialog_terminal`), because SSH forwards
neither `COLORTERM` nor `TERM_PROGRAM`.
Between frames the terminal must answer a cursor query, so a slow SSH link skips
frames instead of queueing them; colors and fades move in coarse steps to keep
each frame small.
Many fonts draw block characters shorter than the line, so solid areas are painted
as cell background. The resting house is a fixed picture (`intro/art.rs`) that the
animated house and stone converge on, at the largest of three sizes the terminal
fits: 24×12 beside the logo, 36×18 in its own columns, or 72×36 beside a logo
redrawn at twice the size. A cell holds two pixels only in terminals known to draw
block characters themselves. Elsewhere each cell is one color: the largest size
shows the 36×18 picture with a cell per pixel, the middle one averages pixel
pairs, and the smallest house leaves once the intro ends. Below 24-bit color the
pictures lose their grain. Partly covered
cells keep the terminal's own background, which is unknown. Review
single frames with `cargo run --example preview welcome dark 100 30 2.5`.
