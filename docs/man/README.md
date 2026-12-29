# Manual pages

Seven section-1 pages (plus `hya.1`, a symlink onto `hydra.1` for the CLI's short
name), written in `man(7)` and verified against the release binary
rather than against the source comments. `mandoc -Tlint` is clean on all of them.

| Page | Covers |
|---|---|
| `hydra.1` (`hya.1`) | every option, the parallel-download options, Metalink, protocols, JSON report, exit codes, environment, files |
| `hydra-interactive.1` | the queue manager, its keys, and what backgrounding actually does |
| `hydra-checksum.1` | advertised-digest retrieval and the trust boundary around it |
| `hydra-parity.1` | at-rest Reed–Solomon parity, and why digests come first |
| `hydra-formats.1` | the format catalogue and the category→directory mapping |
| `hydra-bench.1` | the measurement harnesses |
| `hydra-completions.1` | shell completion scripts: `completions` (print) vs `install-completions` (write + report the remaining manual step per shell) |

## Portability

Plain `man(7)` macros only — no `mdoc`, no GNU extensions, no UTF-8 in the source.
The macro set used is `.TH .SH .SS .TP .PP .IP .RS .RE .RI .RB .BR .BI .IB .IR .B
.I .br .nf .fi .TS .TE`, which renders identically under groff (Linux) and mandoc
(macOS, \*BSD, illumos). `hydra.1` and `hydra-formats.1` contain `tbl` tables and
therefore start with the `'\" t` preprocessor line.

## Install

```sh
./install.sh                  # into /usr/local/share/man/man1
PREFIX=~/.local ./install.sh  # into a home prefix
./install.sh --check          # lint and render only, install nothing
```

`--check` fails non-zero on any non-STYLE diagnostic, so it is usable as a CI step.
The installer refuses to install pages that do not lint.

## Distribution

End users get these pages without ever seeing this directory:

- **release tarballs** ship them as `man/*.1`; the repo-root `install.sh` copies
  them to `<prefix>/share/man/man1` and `uninstall.sh` removes them by exact
  name (never by glob — `hydra*.1` could hit the unrelated THC hydra page)
- **deb / rpm** install them gzipped under `/usr/share/man/man1`
  (`scripts/stage-cli.sh`)
- **pkg** (macOS) installs them to `/usr/local/share/man/man1`, which is on the
  default man path (`scripts/stage-cli.sh`)

Adding a page means updating the `pages=` list in `install.sh` here, the
`MAN_PAGES` list in the repo-root `uninstall.sh`, and this table — the
packaging scripts glob `docs/man/*.1` and pick it up automatically.

## Keeping them honest

The pages document **observed** behaviour: run the binary before describing
what it does. A test in `crates/hydra-cli/tests/transfer_cli.rs` fails when an
option listed by `hydra --help all` is missing from `hydra.1`.
