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

## Repository Skill

- Read `.agents/skills/sigmaos-dpkg-maintscript-helper-maintenance/SKILL.md` before changing code, tests, manifests, or documentation.
- Also load `~/.agents/skills/sigmaos-universal-component-maintenance/SKILL.md` (universal rules for all SigmaOS repos).
- Also load `~/.agents/skills/sigmaos-engineering-principles-extended/SKILL.md` (domain-specific rules).
