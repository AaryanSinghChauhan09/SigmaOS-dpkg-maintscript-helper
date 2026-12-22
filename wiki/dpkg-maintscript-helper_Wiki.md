# SigmaOS-dpkg-maintscript-helper Component Wiki

dpkg-maintscript-helper-compatible conffile/symlink transition helper for maintainer scripts

## Overview

SigmaOS-dpkg-maintscript-helper is a SigmaOS component. **Language:** rust · **Tier:** 2 · **Stability:** beta

**Provides:** `dpkg-maintscript-helper`, `sigmaos-dpkg-maintscript-helper`

**Depends on:** (none)

**License:** GPL-3.0-or-later · **Maturity:** Implemented

**Test evidence:** cargo test (11); 124/124 + re-verified 103/103 scenario sequences byte-identical vs dpkg-maintscript-helper 1.22.6 (stdout/stderr/rc/fs-tree; DPKG_COLORS/DEBUG/DATADIR/ROOT edges covered); tests/build-deb.sh PASS

## Engineering principles

SigmaOS components follow fleet-wide rules: single responsibility,
fail-fast errors, secure defaults, SOLID/GRASP, DRY/KISS/YAGNI,
AAA + FIRST testing, SigmaOS identity only, GPL-3.0-or-later, and
`#![forbid(unsafe_code)]` outside kernel/driver modules.

## Development & verification

Run the build/test/lint gates before committing:

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

See `AGENTS.md` and `COMPONENT.toml` for the full contract and agent rules.

## Roadmap

**Next milestone:** conffile edge coverage (obsolete markers, multi-arch)

## See Also

- [Home](Home.md)
- [SigmaOS connector](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet registry and hub

---

*This page summarizes registry metadata; implementation details are established from the component repository's source, CI, and release evidence.*
