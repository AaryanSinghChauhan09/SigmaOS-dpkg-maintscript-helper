# AGENTS.md — SigmaOS-dpkg-maintscript-helper

## Build & Test

```sh
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## Rules

- No unsafe code (`#![forbid(unsafe_code)]`).
- No hardcoded secrets — env vars or secret manager only.
- GPL-3.0-or-later. SigmaOS identity only.
- Single `main` branch; tests follow AAA pattern.
- Component manifest: `COMPONENT.toml`. Interconnect: `tools-sigmaos.sh`.
- NO DEMO & NO STUB — real working code only.
- Fidelity target: byte-identical observable behaviour vs the reference
  `dpkg-maintscript-helper` POSIX shell script (dpkg-error.sh diagnostics,
  external command pipelines, `set -e` semantics, `.dpkg-*` state files,
  including quirks such as two-argument debug calls joined by `$*`
  producing double spaces).

## Component notes

- `dpkg-maintscript-helper(1)`-compatible conffile/symlink transition
  helper: `rm_conffile`, `mv_conffile`, `symlink_to_dir`,
  `dir_to_symlink`, `supports`, `_internal_pkg_must_own_file`.
- Faithful port of the POSIX-shell reference: same external command
  pipelines (`dpkg`, `dpkg-query`, `md5sum`, `find`/`xargs`,
  `readlink`, `dpkg-realpath`, `realpath`), `set -e` fatal semantics,
  dpkg-error.sh diagnostics incl. `DPKG_COLORS`/`DPKG_DEBUG`/
  `DPKG_DATADIR` handling and the `$*` double-space debug quirk.
- `DPKG_ROOT` is realpath-normalized (`/` → empty) and exported to
  children only when present in the environment.
- Differential-verified vs `dpkg-maintscript-helper` 1.22.6: 103/103
  scenarios byte-identical (stdout/stderr/exit/fs-tree) across all four
  commands, maintainer-script phases, version gating, package
  ownership checks, symlink/dir transitions, and env edge cases.

## Repository Skill

- Read `.agents/skills/sigmaos-dpkg-maintscript-helper-maintenance/SKILL.md` before changing code, tests, manifests, or documentation.
- Also load `~/.agents/skills/sigmaos-universal-component-maintenance/SKILL.md` (universal rules for all SigmaOS repos).
- Also load `~/.agents/skills/sigmaos-engineering-principles-extended/SKILL.md` (domain-specific rules).
- Also load `.agents/skills/sigmaos-debian-mint-parity/SKILL.md`, `.agents/skills/sigmaos-testing-and-verification/SKILL.md`, and `.agents/skills/sigmaos-docs-wiki-and-security/SKILL.md`.

## Debian / Mint Track (Stability & Packaging)

- [ ] Signed .deb publish into trixie-sigmaos via SigmaOS-pkgs-deb/scripts/publish-deb.sh
- [ ] Installed-system verification on clean trixie: apt install sigmaos-dpkg-maintscript-helper
- [ ] Output byte-identical to Debian reference implementation on trixie

Maintenance & R&D (Debian-like stability):

- Track Debian stable releases and backport safe semantics compatible with SigmaOS identity.
- Maintain a compatibility matrix: every flag/option vs. Debian reference behavior.
- Regression watch: run differential tests on every Debian point release in CI; record results in wiki/Regression-matrix.md.
