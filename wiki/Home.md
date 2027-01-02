# SigmaOS-dpkg-maintscript-helper

dpkg-maintscript-helper-compatible conffile/symlink transition helper for maintainer scripts

**Status:** Implemented · stability `beta` · rust · GPL-3.0-or-later

## Component Contract

- **Provides:** `dpkg-maintscript-helper`, `sigmaos-dpkg-maintscript-helper`
- **Depends on:** none declared
- **Test evidence:** `cargo test (11); 124/124 + re-verified 103/103 scenario sequences byte-identical vs dpkg-maintscript-helper 1.22.6 (stdout/stderr/rc/fs-tree; DPKG_COLORS/DEBUG/DATADIR/ROOT edges covered); tests/build-deb.sh PASS`
- **Next milestone:** wire into ISO image / dependent suites; keep differential harness current

## Overview

`dpkg-maintscript-helper`-compatible conffile/symlink transition helper for
Debian maintainer scripts. Implements the full command surface:
`rm_conffile`, `mv_conffile`, `symlink_to_dir`, `dir_to_symlink`,
`supports`, `_internal_pkg_must_own_file`, `help`, `--version`.

## Usage

```
dpkg-maintscript-helper <command> <parameter>... -- <maintainer-script-parameter>...
```

Environment: `DPKG_ROOT` (path prefix, realpath-normalized),
`DPKG_MAINTSCRIPT_NAME`/`_PACKAGE`/`_ARCH`, `DPKG_DEBUG`, `DPKG_COLORS`,
`DPKG_DATADIR` (for `sh/dpkg-error.sh` diagnostics).

## Fidelity notes

SigmaOS-native POSIX-shell implementation: identical
external pipelines (`dpkg --compare-versions`/`--validate-version`,
`dpkg-query -W -f='${Conffiles}'`/`-L` + `sed`/`grep`, `md5sum`,
`find | xargs` recursion into `_internal_pkg_must_own_file`,
`readlink`/`dpkg-realpath` symlink matching), `set -e` fatal semantics,
dpkg-error.sh colour/debug/badusage formats, and the `.dpkg-remove`/
`.dpkg-backup`/`.dpkg-bak`/`.dpkg-new`/`.dpkg-staging-dir` state machine.
Includes upstream quirks: two-argument `debug`/`error` calls joined by
`$*` (double space after `package `), `dirname`-relative symlink targets,
and `dirname`-relative `ABS_SYMLINK_TARGET` resolution.

Differential-verified: 124/124 + re-verified 103/103 scenario sequences byte-identical vs dpkg-maintscript-helper 1.22.6 (stdout/stderr/rc/fs-tree; DPKG_COLORS/DEBUG/DATADIR/ROOT edges covered).
reference tool (stdout, stderr, exit codes, filesystem state, stub call
logs).

## Packaging

`scripts/build-deb.sh` builds the binary with cargo and packs it as
`sigmaos-dpkg-maintscript-helper_<ver>_<arch>.deb` via `dpkg-deb` for the SigmaOS Debian overlay
(`SigmaOS-pkgs-deb`, suite `trixie-sigmaos`). The binary
installs as `/usr/bin/sigmaos-dpkg-maintscript-helper` — never the upstream archive name — so
it cannot collide with the corresponding Debian package.
`tests/build-deb.sh` verifies the package. Flags: `--debug`,
`--output=DIR`, `--version=VER` (default `0.1.0-1` from `Cargo.toml`).

## What's next

- Declared next milestone: wire into ISO image / dependent suites; keep differential harness current
- Harden edge cases, extend differential tests against the reference behavior, and wire the component into the ISO image / dependent suites.
- Agent entry points: `AGENTS.md` (rules), `STATUS.md` (current state + fleet connections), `COMPONENT.toml` (contract), `wiki/` (full docs).

## See Also

## Links

- [Repository](https://github.com/AaryanSinghChauhan09/SigmaOS-dpkg-maintscript-helper)
- [README](../README.md) · [AGENTS](../AGENTS.md) · [COMPONENT.toml](../COMPONENT.toml)
- [SigmaOS Fleet Registry](https://github.com/AaryanSinghChauhan09/SigmaOS)
- [SigmaOS Documentation](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki)
