# SigmaOS-dpkg-maintscript-helper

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

Faithful port of the reference POSIX-shell implementation: identical
external pipelines (`dpkg --compare-versions`/`--validate-version`,
`dpkg-query -W -f='${Conffiles}'`/`-L` + `sed`/`grep`, `md5sum`,
`find | xargs` recursion into `_internal_pkg_must_own_file`,
`readlink`/`dpkg-realpath` symlink matching), `set -e` fatal semantics,
dpkg-error.sh colour/debug/badusage formats, and the `.dpkg-remove`/
`.dpkg-backup`/`.dpkg-bak`/`.dpkg-new`/`.dpkg-staging-dir` state machine.
Includes upstream quirks: two-argument `debug`/`error` calls joined by
`$*` (double space after `package `), `dirname`-relative symlink targets,
and `dirname`-relative `ABS_SYMLINK_TARGET` resolution.

Differential-verified: 124/124 scenario sequences byte-identical vs the
reference tool (stdout, stderr, exit codes, filesystem state, stub call
logs).
