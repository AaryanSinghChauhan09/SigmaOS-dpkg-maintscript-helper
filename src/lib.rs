#![forbid(unsafe_code)]

//! dpkg-maintscript-helper — conffile/symlink transition helper for
//! maintainer scripts.
//!
//! Faithful port of the reference POSIX-shell implementation: same
//! external command pipelines (dpkg/dpkg-query/md5sum/sed/grep/find/
//! xargs/realpath/readlink/dpkg-realpath), same `set -e` fatal semantics,
//! same diagnostics from the dpkg-error.sh conventions (including
//! DPKG_COLORS tty detection), and the same validation order.

use std::io::IsTerminal;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Command, Stdio};

const VERSION: &str = "1.22.6";

type R = Result<(), i32>;

/// Exit code of a finished process, dash-style: code, or 128+signal.
fn exit_code(st: &std::process::ExitStatus) -> i32 {
    st.code().unwrap_or_else(|| 128 + st.signal().unwrap_or(0))
}

pub struct Ctx {
    /// `$0` — program path as invoked.
    prog: String,
    /// `$PROGNAME` — basename of $0.
    progname: String,
    /// `$DPKG_ROOT` after realpath normalization ("" for / or unset).
    dpkg_root: String,
    use_colors: bool,
    debug: bool,
    maintscript_name: String,
    maintscript_package: String,
    maintscript_arch: String,
    /// Top-level command name, for ensure_package_owns_file debug.
    command: String,
    /// Whether DPKG_ROOT was present in the environment (exported var).
    root_env_present: bool,
}

impl Ctx {
    // ---------- dpkg-error.sh diagnostics ----------

    fn fmt_prog(&self) -> String {
        if self.use_colors {
            format!("\x1b[1m{}\x1b[0m", self.progname)
        } else {
            self.progname.clone()
        }
    }

    fn color_error(&self) -> &'static str {
        if self.use_colors {
            "\x1b[1;31m"
        } else {
            ""
        }
    }
    fn color_warn(&self) -> &'static str {
        if self.use_colors {
            "\x1b[1;33m"
        } else {
            ""
        }
    }
    fn color_reset(&self) -> &'static str {
        if self.use_colors {
            "\x1b[0m"
        } else {
            ""
        }
    }

    /// error() — print and exit 1.
    fn error(&self, msg: &str) -> R {
        eprintln!(
            "{}: {}error{}: {}",
            self.fmt_prog(),
            self.color_error(),
            self.color_reset(),
            msg
        );
        Err(1)
    }

    /// warning() — print, continue.
    fn warning(&self, msg: &str) {
        eprintln!(
            "{}: {}warning{}: {}",
            self.fmt_prog(),
            self.color_warn(),
            self.color_reset(),
            msg
        );
    }

    /// debug() — only when DPKG_DEBUG is non-empty.
    fn debug(&self, msg: &str) {
        if self.debug {
            eprintln!("DEBUG: {}: {}", self.fmt_prog(), msg);
        }
    }

    /// badusage() — error line + blank + hint, exit 1.
    fn badusage(&self, msg: &str) -> R {
        eprintln!(
            "{}: {}error{}: {}",
            self.fmt_prog(),
            self.color_error(),
            self.color_reset(),
            msg
        );
        eprintln!();
        eprintln!(
            "Use '{} --help' for program usage information.",
            self.progname
        );
        Err(1)
    }

    // ---------- external command helpers ----------

    /// `sh -c '...'` with inherited stdio; returns pipeline exit code.
    fn sh(&self, script: &str) -> i32 {
        let mut cmd = Command::new("sh");
        cmd.arg("-c").arg(script);
        self.apply_env(&mut cmd);
        match cmd.status() {
            Ok(st) => exit_code(&st),
            Err(_) => 127,
        }
    }

    /// `sh -c '...'` capturing stdout (stderr inherited); $()-style
    /// trailing-newline strip applied to the result.
    fn sh_out(&self, script: &str) -> (String, i32) {
        let mut cmd = Command::new("sh");
        cmd.arg("-c")
            .arg(script)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        self.apply_env(&mut cmd);
        match cmd.spawn().and_then(|c| c.wait_with_output()) {
            Ok(out) => {
                let code = exit_code(&out.status);
                let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
                while s.ends_with('\n') {
                    s.pop();
                }
                (s, code)
            }
            Err(_) => (String::new(), 127),
        }
    }

    /// argv command, inherited stdio; returns exit code.
    fn run_argv(&self, prog: &str, args: &[&str]) -> i32 {
        let mut cmd = Command::new(prog);
        cmd.args(args);
        self.apply_env(&mut cmd);
        match cmd.status() {
            Ok(st) => exit_code(&st),
            Err(_) => {
                eprintln!("{}: {}: not found", self.prog, prog);
                127
            }
        }
    }

    /// argv command capturing stdout (stderr inherited);
    /// $()-style trailing-newline strip.
    fn out(&self, prog: &str, args: &[&str]) -> (String, i32) {
        let mut cmd = Command::new(prog);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        self.apply_env(&mut cmd);
        match cmd.spawn().and_then(|c| c.wait_with_output()) {
            Ok(out) => {
                let code = exit_code(&out.status);
                let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
                while s.ends_with('\n') {
                    s.pop();
                }
                (s, code)
            }
            Err(_) => {
                eprintln!("{}: {}: not found", self.prog, prog);
                (String::new(), 127)
            }
        }
    }

    /// sh -c pipeline capturing stdout AND stderr merged (2>&1), for
    /// `VAR=$(cmd 2>&1)`.
    fn sh_out_both(&self, script: &str) -> (String, i32) {
        let mut cmd = Command::new("sh");
        cmd.arg("-c")
            .arg(script)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        self.apply_env(&mut cmd);
        match cmd.output() {
            Ok(out) => {
                // 2>&1 ordering: stdout pipe already contains merged stream
                // because stderr was redirected into stdout by the shell.
                let code = out.status.code().unwrap_or(1);
                let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
                while s.ends_with('\n') {
                    s.pop();
                }
                (s, code)
            }
            Err(_) => (String::new(), 127),
        }
    }

    /// Children see the normalized DPKG_ROOT only when the variable was
    /// present in the environment (the shell keeps the export attribute).
    fn apply_env(&self, cmd: &mut Command) {
        if self.root_env_present {
            cmd.env("DPKG_ROOT", &self.dpkg_root);
        }
    }

    /// `set -e` gate for simple commands.
    fn se(code: i32) -> R {
        if code == 0 {
            Ok(())
        } else {
            Err(code)
        }
    }

    // ---------- shell test equivalents ----------

    /// `[ -e path ]` — exists, follows symlinks.
    fn test_e(&self, path: &str) -> bool {
        Path::new(path).exists()
    }
    /// `[ -h path ]` — is a symlink.
    fn test_h(&self, path: &str) -> bool {
        std::fs::symlink_metadata(path)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
    }
    /// `[ -d path ]` — is a directory (follows symlinks).
    fn test_d(&self, path: &str) -> bool {
        std::fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false)
    }
    /// `[ -f path ]` — is a regular file (follows symlinks).
    fn test_f(&self, path: &str) -> bool {
        std::fs::metadata(path)
            .map(|m| m.is_file())
            .unwrap_or(false)
    }

    fn root_path(&self, path: &str) -> String {
        format!("{}{}", self.dpkg_root, path)
    }

    // ---------- shared helpers ----------

    /// ensure_package_owns_file — `dpkg-query -L "$PACKAGE" | grep -F -q -x "$FILE"`
    fn ensure_package_owns_file(&self, package: &str, file: &str) -> bool {
        let script = format!("dpkg-query -L \"{}\" | grep -F -q -x \"{}\"", package, file);
        if self.sh(&script) == 0 {
            true
        } else {
            // Two-arg debug call: "$*" join adds a space after the
            // trailing space in the first argument -> double space.
            self.debug(&format!(
                "File '{}' not owned by package  '{}', skipping {}",
                file, package, self.command
            ));
            false
        }
    }

    /// validate_optional_version
    fn validate_optional_version(&self, version: &str) -> R {
        if version.is_empty() {
            return Ok(());
        }
        let script = format!("dpkg --validate-version -- \"{}\" 2>&1", version);
        let (out, code) = self.sh_out_both(&script);
        if code != 0 {
            return self.error(&out);
        }
        Ok(())
    }

    /// dpkg --compare-versions -- "$2" le-nl "$LASTVERSION"
    fn version_le_nl(&self, v: &str, lastversion: &str) -> bool {
        self.run_argv(
            "dpkg",
            &["--compare-versions", "--", v, "le-nl", lastversion],
        ) == 0
    }

    /// symlink_match — readlink first, dpkg-realpath lazily on mismatch.
    fn symlink_match(&self, symlink: &str, target: &str) -> bool {
        let (rl, _) = self.out("readlink", &[&self.root_path(symlink)]);
        if rl == target {
            return true;
        }
        let (rp, _) = self.out("dpkg-realpath", &[symlink]);
        rp == target
    }

    /// The `--` skip: find first "--" in args; everything after = maintainer
    /// params. Missing "--" -> badusage.
    fn split_params<'a>(&self, args: &'a [&'a str]) -> Result<&'a [&'a str], i32> {
        match args.iter().position(|a| *a == "--") {
            Some(i) => Ok(&args[i + 1..]),
            None => match self.badusage("missing arguments after --") {
                Err(c) => Err(c),
                Ok(()) => unreachable!(),
            },
        }
    }

    fn env_pkg_default(&self) -> String {
        format!(
            "{}{}",
            self.maintscript_package,
            if self.maintscript_arch.is_empty() {
                String::new()
            } else {
                format!(":{}", self.maintscript_arch)
            }
        )
    }

    /// Defaults for LASTVERSION/PACKAGE shared by all four commands.
    /// Returns (lastversion, package).
    fn default_version_pkg<'a>(&self, lastversion: &'a str, package: &'a str) -> (String, String) {
        let mut lv = lastversion.to_string();
        let mut pkg = package.to_string();
        if lv == "--" {
            lv.clear();
            pkg = self.env_pkg_default();
        }
        if pkg == "--" || pkg.is_empty() {
            pkg = self.env_pkg_default();
        }
        (lv, pkg)
    }

    // ============================================================
    // rm_conffile
    // ============================================================

    fn cmd_rm_conffile(&self, args: &[String]) -> R {
        let a: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let conffile = a.first().copied().unwrap_or("");
        let lastversion = a.get(1).copied().unwrap_or("");
        let package = a.get(2).copied().unwrap_or("");

        let (lastversion, package) = self.default_version_pkg(lastversion, package);
        let params = self.split_params(&a)?;
        let action = params.first().copied().unwrap_or("");
        let param = params.get(1).copied().unwrap_or("");

        if package.is_empty() {
            return self.error("couldn't identify the package");
        }
        if action.is_empty() {
            return self.error("maintainer script parameters are missing");
        }
        if self.maintscript_name.is_empty() {
            return self.error("environment variable DPKG_MAINTSCRIPT_NAME is required");
        }
        if self.maintscript_package.is_empty() {
            return self.error("environment variable DPKG_MAINTSCRIPT_PACKAGE is required");
        }
        if !conffile.starts_with('/') {
            return self.error(&format!("conffile '{}' is not an absolute path", conffile));
        }
        self.validate_optional_version(&lastversion)?;

        self.debug(&format!(
            "Executing {} rm_conffile in {} of {}",
            self.prog, self.maintscript_name, self.maintscript_package
        ));
        self.debug(&format!(
            "CONFFILE={} PACKAGE={} LASTVERSION={} ACTION={} PARAM={}",
            conffile, package, lastversion, action, param
        ));

        match self.maintscript_name.as_str() {
            "preinst" => {
                if (action == "install" || action == "upgrade")
                    && !param.is_empty()
                    && self.version_le_nl(param, &lastversion)
                {
                    self.prepare_rm_conffile(conffile, &package)?;
                }
            }
            "postinst" => {
                if action == "configure"
                    && !param.is_empty()
                    && self.version_le_nl(param, &lastversion)
                {
                    self.finish_rm_conffile(conffile)?;
                }
            }
            "postrm" => {
                if action == "purge" {
                    Self::se(self.run_argv(
                        "rm",
                        &[
                            "-f",
                            &format!("{}{}.dpkg-bak", self.dpkg_root, conffile),
                            &format!("{}{}.dpkg-remove", self.dpkg_root, conffile),
                            &format!("{}{}.dpkg-backup", self.dpkg_root, conffile),
                        ],
                    ))?;
                }
                if (action == "abort-install" || action == "abort-upgrade")
                    && !param.is_empty()
                    && self.version_le_nl(param, &lastversion)
                {
                    self.abort_rm_conffile(conffile, &package)?;
                }
            }
            _ => {
                self.debug(&format!(
                    "{} rm_conffile not required in {}",
                    self.prog, self.maintscript_name
                ));
            }
        }
        Ok(())
    }

    fn prepare_rm_conffile(&self, conffile: &str, package: &str) -> R {
        let path = self.root_path(conffile);
        if !self.test_e(&path) {
            return Ok(());
        }
        if !self.ensure_package_owns_file(package, conffile) {
            return Ok(());
        }
        let (md5sum, _) = self.sh_out(&format!("md5sum \"{}\" | sed -e 's/ .*//'", path));
        let (old_md5sum, _) = self.sh_out(&format!(
            "dpkg-query -W -f='${{Conffiles}}' \"{}\" | sed -n -e \"\\\\'^ {} ' {{ s/ obsolete$//; s/.* //; p }}\"",
            package, conffile
        ));
        let dest = if md5sum != old_md5sum {
            ".dpkg-backup"
        } else {
            ".dpkg-remove"
        };
        Self::se(self.run_argv("mv", &["-f", &path, &format!("{}{}", path, dest)]))
    }

    fn finish_rm_conffile(&self, conffile: &str) -> R {
        let backup = format!("{}{}.dpkg-backup", self.dpkg_root, conffile);
        let remove = format!("{}{}.dpkg-remove", self.dpkg_root, conffile);
        if self.test_e(&backup) {
            println!(
                "Obsolete conffile {} has been modified by you.",
                self.root_path(conffile)
            );
            println!("Saving as {}{}.dpkg-bak ...", self.dpkg_root, conffile);
            Self::se(self.run_argv(
                "mv",
                &[
                    "-f",
                    &backup,
                    &format!("{}{}.dpkg-bak", self.dpkg_root, conffile),
                ],
            ))?;
        }
        if self.test_e(&remove) {
            println!(
                "Removing obsolete conffile {} ...",
                self.root_path(conffile)
            );
            Self::se(self.run_argv("rm", &["-f", &remove]))?;
        }
        Ok(())
    }

    fn abort_rm_conffile(&self, conffile: &str, package: &str) -> R {
        if !self.ensure_package_owns_file(package, conffile) {
            return Ok(());
        }
        let remove = format!("{}{}.dpkg-remove", self.dpkg_root, conffile);
        let backup = format!("{}{}.dpkg-backup", self.dpkg_root, conffile);
        if self.test_e(&remove) {
            println!(
                "Reinstalling {} that was moved away",
                self.root_path(conffile)
            );
            Self::se(self.run_argv("mv", &[&remove, &self.root_path(conffile)]))?;
        }
        if self.test_e(&backup) {
            println!(
                "Reinstalling {} that was backed-up",
                self.root_path(conffile)
            );
            Self::se(self.run_argv("mv", &[&backup, &self.root_path(conffile)]))?;
        }
        Ok(())
    }

    // ============================================================
    // mv_conffile
    // ============================================================

    fn cmd_mv_conffile(&self, args: &[String]) -> R {
        let a: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let oldconffile = a.first().copied().unwrap_or("");
        let newconffile = a.get(1).copied().unwrap_or("");
        let lastversion = a.get(2).copied().unwrap_or("");
        let package = a.get(3).copied().unwrap_or("");

        let (lastversion, package) = self.default_version_pkg(lastversion, package);
        let params = self.split_params(&a)?;
        let action = params.first().copied().unwrap_or("");
        let param = params.get(1).copied().unwrap_or("");

        if package.is_empty() {
            return self.error("couldn't identify the package");
        }
        if action.is_empty() {
            return self.error("maintainer script parameters are missing");
        }
        if self.maintscript_name.is_empty() {
            return self.error("environment variable DPKG_MAINTSCRIPT_NAME is required");
        }
        if self.maintscript_package.is_empty() {
            return self.error("environment variable DPKG_MAINTSCRIPT_PACKAGE is required");
        }
        if !oldconffile.starts_with('/') {
            return self.error(&format!(
                "old-conffile '{}' is not an absolute path",
                oldconffile
            ));
        }
        if !newconffile.starts_with('/') {
            return self.error(&format!(
                "new-conffile '{}' is not an absolute path",
                newconffile
            ));
        }
        self.validate_optional_version(&lastversion)?;

        self.debug(&format!(
            "Executing {} mv_conffile in {} of {}",
            self.prog, self.maintscript_name, self.maintscript_package
        ));
        self.debug(&format!(
            "CONFFILE={} -> {} PACKAGE={} LASTVERSION={} ACTION={} PARAM={}",
            oldconffile, newconffile, package, lastversion, action, param
        ));

        match self.maintscript_name.as_str() {
            "preinst" => {
                if (action == "install" || action == "upgrade")
                    && !param.is_empty()
                    && self.version_le_nl(param, &lastversion)
                {
                    self.prepare_mv_conffile(oldconffile, &package)?;
                }
            }
            "postinst" => {
                if action == "configure"
                    && !param.is_empty()
                    && self.version_le_nl(param, &lastversion)
                {
                    self.finish_mv_conffile(oldconffile, newconffile, &package)?;
                }
            }
            "postrm" => {
                if (action == "abort-install" || action == "abort-upgrade")
                    && !param.is_empty()
                    && self.version_le_nl(param, &lastversion)
                {
                    self.abort_mv_conffile(oldconffile, &package)?;
                }
            }
            _ => {
                self.debug(&format!(
                    "{} mv_conffile not required in {}",
                    self.prog, self.maintscript_name
                ));
            }
        }
        Ok(())
    }

    fn prepare_mv_conffile(&self, conffile: &str, package: &str) -> R {
        let path = self.root_path(conffile);
        if !self.test_e(&path) {
            return Ok(());
        }
        if !self.ensure_package_owns_file(package, conffile) {
            return Ok(());
        }
        let (md5sum, _) = self.sh_out(&format!("md5sum \"{}\" | sed -e 's/ .*//'", path));
        let (old_md5sum, _) = self.sh_out(&format!(
            "dpkg-query -W -f='${{Conffiles}}' \"{}\" | sed -n -e \"\\\\'^ {} ' {{ s/ obsolete$//; s/.* //; p }}\"",
            package, conffile
        ));
        if md5sum == old_md5sum {
            Self::se(self.run_argv(
                "mv",
                &[
                    "-f",
                    &path,
                    &format!("{}{}.dpkg-remove", self.dpkg_root, conffile),
                ],
            ))?;
        }
        Ok(())
    }

    fn finish_mv_conffile(&self, oldconffile: &str, newconffile: &str, package: &str) -> R {
        let old_remove = format!("{}{}.dpkg-remove", self.dpkg_root, oldconffile);
        Self::se(self.run_argv("rm", &["-f", &old_remove]))?;
        let old_path = self.root_path(oldconffile);
        if !self.test_e(&old_path) {
            return Ok(());
        }
        if !self.ensure_package_owns_file(package, oldconffile) {
            return Ok(());
        }
        println!(
            "Preserving user changes to {} (renamed from {})...",
            self.root_path(newconffile),
            self.root_path(oldconffile)
        );
        let new_path = self.root_path(newconffile);
        if self.test_e(&new_path) {
            Self::se(self.run_argv(
                "mv",
                &[
                    "-f",
                    &new_path,
                    &format!("{}{}.dpkg-new", self.dpkg_root, newconffile),
                ],
            ))?;
        }
        Self::se(self.run_argv("mv", &["-f", &old_path, &new_path]))
    }

    fn abort_mv_conffile(&self, conffile: &str, package: &str) -> R {
        if !self.ensure_package_owns_file(package, conffile) {
            return Ok(());
        }
        let remove = format!("{}{}.dpkg-remove", self.dpkg_root, conffile);
        if self.test_e(&remove) {
            println!(
                "Reinstalling {} that was moved away",
                self.root_path(conffile)
            );
            Self::se(self.run_argv("mv", &[&remove, &self.root_path(conffile)]))?;
        }
        Ok(())
    }

    // ============================================================
    // symlink_to_dir
    // ============================================================

    fn cmd_symlink_to_dir(&self, args: &[String]) -> R {
        let a: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let symlink = a.first().copied().unwrap_or("");
        let target = a.get(1).copied().unwrap_or("");
        let lastversion = a.get(2).copied().unwrap_or("");
        let package = a.get(3).copied().unwrap_or("");

        let (lastversion, package) = self.default_version_pkg(lastversion, package);
        let params = self.split_params(&a)?;
        let action = params.first().copied().unwrap_or("");
        let param = params.get(1).copied().unwrap_or("");

        if self.maintscript_name.is_empty() {
            return self.error("environment variable DPKG_MAINTSCRIPT_NAME is required");
        }
        if self.maintscript_package.is_empty() {
            return self.error("environment variable DPKG_MAINTSCRIPT_PACKAGE is required");
        }
        if package.is_empty() {
            return self.error("cannot identify the package");
        }
        if symlink.is_empty() {
            return self.error("symlink parameter is missing");
        }
        if !symlink.starts_with('/') {
            return self.error("symlink pathname is not an absolute path");
        }
        if symlink.ends_with('/') {
            return self.error("symlink pathname ends with a slash");
        }
        if target.is_empty() {
            return self.error("original symlink target is missing");
        }
        if action.is_empty() {
            return self.error("maintainer script parameters are missing");
        }
        self.validate_optional_version(&lastversion)?;

        self.debug(&format!(
            "Executing {} symlink_to_dir in {} of {}",
            self.prog, self.maintscript_name, self.maintscript_package
        ));
        self.debug(&format!(
            "SYMLINK={} -> {} PACKAGE={} LASTVERSION={} ACTION={} PARAM={}",
            symlink, target, package, lastversion, action, param
        ));

        let backup = format!("{}{}.dpkg-backup", self.dpkg_root, symlink);
        match self.maintscript_name.as_str() {
            "preinst" => {
                if (action == "install" || action == "upgrade")
                    && !param.is_empty()
                    && self.test_h(&self.root_path(symlink))
                    && self.symlink_match(symlink, target)
                    && self.version_le_nl(param, &lastversion)
                {
                    Self::se(self.run_argv(
                        "mv",
                        &[
                            "-f",
                            &self.root_path(symlink),
                            &format!("{}{}.dpkg-backup", self.dpkg_root, symlink),
                        ],
                    ))?;
                }
            }
            "postinst" => {
                let bak_link = format!("{}.dpkg-backup", symlink);
                if action == "configure"
                    && self.test_h(&format!("{}{}", self.dpkg_root, bak_link))
                    && self.symlink_match(&bak_link, target)
                {
                    Self::se(self.run_argv("rm", &["-f", &backup]))?;
                }
            }
            "postrm" => {
                if action == "purge" && self.test_h(&backup) {
                    Self::se(self.run_argv("rm", &["-f", &backup]))?;
                }
                let bak_link = format!("{}.dpkg-backup", symlink);
                if (action == "abort-install" || action == "abort-upgrade")
                    && !param.is_empty()
                    && !self.test_e(&self.root_path(symlink))
                    && self.test_h(&backup)
                    && self.symlink_match(&bak_link, target)
                    && self.version_le_nl(param, &lastversion)
                {
                    println!("Restoring backup of {} ...", self.root_path(symlink));
                    Self::se(self.run_argv("mv", &[&backup, &self.root_path(symlink)]))?;
                }
            }
            _ => {
                self.debug(&format!(
                    "{} symlink_to_dir not required in {}",
                    self.prog, self.maintscript_name
                ));
            }
        }
        Ok(())
    }

    // ============================================================
    // dir_to_symlink
    // ============================================================

    fn cmd_dir_to_symlink(&self, args: &[String]) -> R {
        let a: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        // PATHNAME="${1%/}" — strip one trailing slash.
        let raw_path = a.first().copied().unwrap_or("");
        let pathname = raw_path.strip_suffix('/').unwrap_or(raw_path);
        let target = a.get(1).copied().unwrap_or("");
        let lastversion = a.get(2).copied().unwrap_or("");
        let package = a.get(3).copied().unwrap_or("");

        let (lastversion, package) = self.default_version_pkg(lastversion, package);
        let params = self.split_params(&a)?;
        let action = params.first().copied().unwrap_or("");
        let param = params.get(1).copied().unwrap_or("");

        if self.maintscript_name.is_empty() {
            return self.error("environment variable DPKG_MAINTSCRIPT_NAME is required");
        }
        if self.maintscript_package.is_empty() {
            return self.error("environment variable DPKG_MAINTSCRIPT_PACKAGE is required");
        }
        if package.is_empty() {
            return self.error("cannot identify the package");
        }
        if pathname.is_empty() {
            return self.error("directory parameter is missing");
        }
        if !pathname.starts_with('/') {
            return self.error("directory parameter is not an absolute path");
        }
        if target.is_empty() {
            return self.error("new symlink target is missing");
        }
        if action.is_empty() {
            return self.error("maintainer script parameters are missing");
        }
        self.validate_optional_version(&lastversion)?;

        self.debug(&format!(
            "Executing {} dir_to_symlink in {} of {}",
            self.prog, self.maintscript_name, self.maintscript_package
        ));
        self.debug(&format!(
            "PATHNAME={} SYMLINK_TARGET={} PACKAGE={} LASTVERSION={} ACTION={} PARAM={}",
            pathname, target, package, lastversion, action, param
        ));

        let backup = format!("{}{}.dpkg-backup", self.dpkg_root, pathname);
        let marker = format!("{}/.dpkg-staging-dir", self.root_path(pathname));
        match self.maintscript_name.as_str() {
            "preinst" => {
                if (action == "install" || action == "upgrade")
                    && !param.is_empty()
                    && !self.test_h(&self.root_path(pathname))
                    && self.test_d(&self.root_path(pathname))
                    && self.version_le_nl(param, &lastversion)
                {
                    self.prepare_dir_to_symlink(&package, pathname)?;
                }
            }
            "postinst" => {
                if action == "configure"
                    && self.test_d(&backup)
                    && !self.test_h(&self.root_path(pathname))
                    && self.test_d(&self.root_path(pathname))
                    && self.test_f(&marker)
                {
                    self.finish_dir_to_symlink(pathname, target)?;
                }
            }
            "postrm" => {
                if action == "purge" && self.test_d(&backup) {
                    Self::se(self.run_argv("rm", &["-rf", &backup]))?;
                }
                if (action == "abort-install" || action == "abort-upgrade")
                    && !param.is_empty()
                    && self.test_d(&backup)
                    && self.abort_dir_condition(pathname, target)
                    && self.version_le_nl(param, &lastversion)
                {
                    self.abort_dir_to_symlink(pathname)?;
                }
            }
            _ => {
                self.debug(&format!(
                    "{} dir_to_symlink not required in {}",
                    self.prog, self.maintscript_name
                ));
            }
        }
        Ok(())
    }

    /// The complex postrm abort condition's second [ ] test.
    /// Both command substitutions run eagerly (shell expansion order).
    fn abort_dir_condition(&self, pathname: &str, target: &str) -> bool {
        let root_path = self.root_path(pathname);
        let (rl, _) = self.out("readlink", &[&root_path]);
        let (rp, _) = self.out("dpkg-realpath", &[pathname]);
        let left = !self.test_h(&root_path)
            && self.test_d(&root_path)
            && self.test_f(&format!("{}/.dpkg-staging-dir", root_path));
        let right = self.test_h(&root_path) && (rl == target || rp == target);
        left || right
    }

    fn prepare_dir_to_symlink(&self, package: &str, pathname: &str) -> R {
        // conffile check: dpkg-query | while read LINE; case "$LINE" in "$PATHNAME"/*)
        // Pipeline status is masked by the while loop — ignore query status.
        let (listing, _) = self.out("dpkg-query", &["-W", "-f=${Conffiles}\\n", package]);
        let prefix = format!("{}/", pathname);
        for line in listing.lines() {
            // read -r LINE strips leading/trailing IFS (space, tab)
            let l = line.trim_matches(|c| c == ' ' || c == '\t');
            if l.starts_with(&prefix) {
                return self.error(&format!(
                    "directory '{}' contains conffiles, cannot switch to symlink",
                    pathname
                ));
            }
        }

        // find | xargs _internal_pkg_must_own_file
        let exe = std::env::current_exe()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| self.prog.clone());
        let script = format!(
            "find \"{}\" -print0 | xargs -0 -n1 \"{}\" _internal_pkg_must_own_file \"{}\"",
            self.root_path(pathname),
            exe,
            package
        );
        let mut cmd = Command::new("sh");
        cmd.arg("-c")
            .arg(&script)
            .env("DPKG_MAINTSCRIPT_HELPER_INTERNAL_API", VERSION);
        self.apply_env(&mut cmd);
        let code = match cmd.status() {
            Ok(st) => exit_code(&st),
            Err(_) => 127,
        };
        if code != 0 {
            return self.error(&format!(
                "directory '{}' contains files not owned by package {}, cannot switch to symlink",
                pathname, package
            ));
        }

        Self::se(self.run_argv(
            "mv",
            &[
                "-f",
                &self.root_path(pathname),
                &format!("{}{}.dpkg-backup", self.dpkg_root, pathname),
            ],
        ))?;
        Self::se(self.run_argv("mkdir", &[&self.root_path(pathname)]))?;
        Self::se(self.run_argv(
            "touch",
            &[&format!("{}/.dpkg-staging-dir", self.root_path(pathname))],
        ))
    }

    fn finish_dir_to_symlink(&self, pathname: &str, target: &str) -> R {
        // ABS_SYMLINK_TARGET: relative -> dirname(PATHNAME)/target
        let abs_target = if target.starts_with('/') {
            target.to_string()
        } else {
            let (dir, _) = self.out("dirname", &[pathname]);
            format!("{}/{}", dir, target)
        };
        Self::se(self.run_argv(
            "rm",
            &[
                "-f",
                &format!("{}/.dpkg-staging-dir", self.root_path(pathname)),
            ],
        ))?;
        let script = format!(
            "find \"{}\" -mindepth 1 -maxdepth 1 -print0 | xargs -0 -I% mv -f \"%\" \"{}/\"",
            self.root_path(pathname),
            self.root_path(&abs_target)
        );
        Self::se(self.sh(&script))?;
        Self::se(self.run_argv("rmdir", &[&self.root_path(pathname)]))?;
        Self::se(self.run_argv("ln", &["-s", target, &self.root_path(pathname)]))?;
        Self::se(self.run_argv(
            "rm",
            &[
                "-rf",
                &format!("{}{}.dpkg-backup", self.dpkg_root, pathname),
            ],
        ))
    }

    fn abort_dir_to_symlink(&self, pathname: &str) -> R {
        println!("Restoring backup of {} ...", self.root_path(pathname));
        let root_path = self.root_path(pathname);
        if self.test_h(&root_path) {
            Self::se(self.run_argv("rm", &["-f", &root_path]))?;
        } else {
            Self::se(self.run_argv("rm", &["-f", &format!("{}/.dpkg-staging-dir", root_path)]))?;
            Self::se(self.run_argv("rmdir", &[&root_path]))?;
        }
        Self::se(self.run_argv(
            "mv",
            &[
                &format!("{}{}.dpkg-backup", self.dpkg_root, pathname),
                &root_path,
            ],
        ))
    }

    // ============================================================
    // _internal_pkg_must_own_file
    // ============================================================

    fn cmd_internal_pkg_must_own_file(&self, args: &[String]) -> R {
        let package = args.first().map(|s| s.as_str()).unwrap_or("");
        let file_arg = args.get(1).map(|s| s.as_str()).unwrap_or("");
        // FILE="${2##"$DPKG_ROOT"}" — strip DPKG_ROOT prefix.
        let file = file_arg
            .strip_prefix(&self.dpkg_root)
            .unwrap_or(file_arg)
            .to_string();
        let api = std::env::var("DPKG_MAINTSCRIPT_HELPER_INTERNAL_API").unwrap_or_default();
        if api != VERSION {
            return self.error("internal API used by external command");
        }
        if !self.ensure_package_owns_file(package, &file) {
            return self.error(&format!(
                "file '{}' not owned by package '{}'",
                file, package
            ));
        }
        Ok(())
    }

    // ============================================================
    // supports / dispatch / main
    // ============================================================

    fn cmd_supports(&self, args: &[String]) -> i32 {
        let sub = args.first().map(|s| s.as_str()).unwrap_or("");
        let mut code = if matches!(
            sub,
            "rm_conffile" | "mv_conffile" | "symlink_to_dir" | "dir_to_symlink"
        ) {
            0
        } else {
            1
        };
        if self.maintscript_name.is_empty() {
            self.warning("environment variable DPKG_MAINTSCRIPT_NAME missing");
            code = 1;
        }
        if self.maintscript_package.is_empty() {
            self.warning("environment variable DPKG_MAINTSCRIPT_PACKAGE missing");
            code = 1;
        }
        code
    }

    fn usage(&self) {
        println!(
            "Usage: {} <command> <parameter>... -- <maintainer-script-parameter>...\n\
             \n\
             Commands:\n\
             \x20 supports <command>\n\
             \x20       Returns 0 (success) if the given command is supported, 1 otherwise.\n\
             \x20 rm_conffile <conffile> [<last-version> [<package>]]\n\
             \x20       Remove obsolete conffile. Must be called in preinst, postinst and\n\
             \x20       postrm.\n\
             \x20 mv_conffile <old-conf> <new-conf> [<last-version> [<package>]]\n\
             \x20       Rename a conffile. Must be called in preinst, postinst and postrm.\n\
             \x20 symlink_to_dir <pathname> <old-symlink-target> [<last-version> [<package>]]\n\
             \x20       Replace a symlink with a directory. Must be called in preinst,\n\
             \x20       postinst and postrm.\n\
             \x20 dir_to_symlink <pathname> <new-symlink-target> [<last-version> [<package>]]\n\
             \x20       Replace a directory with a symlink. Must be called in preinst,\n\
             \x20       postinst and postrm.\n\
             \x20 help\n\
             \x20 -?, --help\n\
             \x20       Show this help message.\n\
             \x20     --version\n\
             \x20       Show the version.",
            self.progname
        );
    }

    pub fn run(&mut self, args: &[String]) -> i32 {
        // PROGNAME=$(basename "$0")
        let progname = self
            .prog
            .rsplit('/')
            .next()
            .unwrap_or(&self.prog)
            .to_string();
        self.progname = progname;

        // DPKG_ROOT=${DPKG_ROOT:+$(realpath "$DPKG_ROOT")}; "/" -> ""
        self.root_env_present = std::env::var("DPKG_ROOT").is_ok();
        let raw_root = std::env::var("DPKG_ROOT").unwrap_or_default();
        if !raw_root.is_empty() {
            let (rp, code) = self.out("realpath", &[&raw_root]);
            if code != 0 {
                return code;
            }
            self.dpkg_root = if rp == "/" { String::new() } else { rp };
        }

        // . "$PKGDATADIR/sh/dpkg-error.sh" — existence gate.
        let pkgdatadir = std::env::var("DPKG_DATADIR")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "/usr/share/dpkg".to_string());
        let errsh = format!("{}/sh/dpkg-error.sh", pkgdatadir);
        if !Path::new(&errsh).exists() {
            eprintln!("{}: 607: .: cannot open {}: No such file", self.prog, errsh);
            return 2;
        }

        // setup_colors
        let dpkg_colors = std::env::var("DPKG_COLORS").unwrap_or_else(|_| "auto".into());
        self.use_colors = match dpkg_colors.as_str() {
            "auto" => std::io::stdout().is_terminal(),
            "always" => true,
            _ => false,
        };
        self.debug = !std::env::var("DPKG_DEBUG").unwrap_or_default().is_empty();

        self.maintscript_name = std::env::var("DPKG_MAINTSCRIPT_NAME").unwrap_or_default();
        self.maintscript_package = std::env::var("DPKG_MAINTSCRIPT_PACKAGE").unwrap_or_default();
        self.maintscript_arch = std::env::var("DPKG_MAINTSCRIPT_ARCH").unwrap_or_default();

        // command="$1"; [ $# -gt 0 ] || badusage "missing command"
        if args.is_empty() {
            return match self.badusage("missing command") {
                Err(c) => c,
                Ok(()) => unreachable!(),
            };
        }
        self.command = args[0].clone();
        let rest = &args[1..];

        match self.command.as_str() {
            "supports" => self.cmd_supports(rest),
            "rm_conffile" => match self.cmd_rm_conffile(rest) {
                Ok(()) => 0,
                Err(c) => c,
            },
            "mv_conffile" => match self.cmd_mv_conffile(rest) {
                Ok(()) => 0,
                Err(c) => c,
            },
            "symlink_to_dir" => match self.cmd_symlink_to_dir(rest) {
                Ok(()) => 0,
                Err(c) => c,
            },
            "dir_to_symlink" => match self.cmd_dir_to_symlink(rest) {
                Ok(()) => 0,
                Err(c) => c,
            },
            "_internal_pkg_must_own_file" => match self.cmd_internal_pkg_must_own_file(rest) {
                Ok(()) => 0,
                Err(c) => c,
            },
            "--help" | "help" | "-?" => {
                self.usage();
                0
            }
            "--version" => {
                println!(
                    "Debian {} version {}.\n\nThis is free software; see the GNU General Public License version 2 or\nlater for copying conditions. There is NO warranty.",
                    self.progname, VERSION
                );
                0
            }
            _ => match self.badusage(&format!(
                "command {} is unknown\nHint: upgrading dpkg to a newer version might help.",
                self.command
            )) {
                Err(c) => c,
                Ok(()) => unreachable!(),
            },
        }
    }
}

/// Entry point used by the binary.
pub fn run_default(args: &[String], prog: &str) -> i32 {
    let mut ctx = Ctx {
        prog: prog.to_string(),
        progname: String::new(),
        dpkg_root: String::new(),
        use_colors: false,
        debug: false,
        maintscript_name: String::new(),
        maintscript_package: String::new(),
        maintscript_arch: String::new(),
        command: String::new(),
        root_env_present: false,
    };
    ctx.run(args)
}
