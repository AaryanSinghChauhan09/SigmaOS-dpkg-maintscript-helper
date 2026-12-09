//! Integration tests for the dpkg-maintscript-helper-compatible binary.
//!
//! Each test builds a private sandbox: a stub `dpkg`/`dpkg-query` on PATH,
//! a DPKG_ROOT tree, and maintainer-script env vars — then asserts on
//! stdout/stderr/exit code and resulting filesystem state.

use std::path::PathBuf;
use std::process::{Command, Output};

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_dpkg-maintscript-helper"))
}

struct Fixture {
    dir: PathBuf,
    stub: PathBuf,
    root: PathBuf,
}

impl Fixture {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("dmh-test-{}-{}", std::process::id(), tag));
        let _ = std::fs::remove_dir_all(&dir);
        let stub = dir.join("stub");
        let root = dir.join("root");
        std::fs::create_dir_all(&stub).unwrap();
        std::fs::create_dir_all(&root).unwrap();

        // dpkg stub: compare-versions delegates to real dpkg,
        // validate-version accepts well-formed versions.
        let dpkg = stub.join("dpkg");
        std::fs::write(
            &dpkg,
            "#!/bin/bash\n\
             if [ \"$1\" = --compare-versions ]; then\n\
             \x20 exec /usr/bin/dpkg --compare-versions \"${@:2}\"\n\
             fi\n\
             if [ \"$1\" = --validate-version ]; then\n\
             \x20 case \"${@:3}\" in *[!0-9A-Za-z.+:~_-]*|'') exit 2;; esac\n\
             \x20 case \"${@:3}\" in [0-9]*) exit 0;; *) exit 2;; esac\n\
             fi\n\
             exit 1\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dpkg, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        // dpkg-query stub: reads conffiles-/files- fixtures from $STUBDIR.
        let dq = stub.join("dpkg-query");
        std::fs::write(
            &dq,
            "#!/bin/bash\n\
             pkg=${@: -1}\n\
             base=${pkg%%:*}\n\
             if [ \"$1\" = -L ]; then\n\
             \x20 f=\"$STUBDIR/files-$base\"\n\
             \x20 [ -f \"$f\" ] || { echo \"dpkg-query: no packages found matching $pkg\" >&2; exit 1; }\n\
             \x20 cat \"$f\"; exit 0\n\
             fi\n\
             if [ \"$1\" = -W ]; then\n\
             \x20 f=\"$STUBDIR/conffiles-$base\"\n\
             \x20 [ -f \"$f\" ] || { echo \"dpkg-query: no packages found matching $pkg\" >&2; exit 1; }\n\
             \x20 while IFS= read -r l; do echo \" $l\"; done < \"$f\"\n\
             \x20 exit 0\n\
             fi\n\
             exit 1\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dq, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        // dpkg-realpath stub.
        let dr = stub.join("dpkg-realpath");
        std::fs::write(&dr, "#!/bin/sh\nexec /usr/bin/realpath -m -- \"$@\"\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dr, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        Self { dir, stub, root }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel.trim_start_matches('/'))
    }

    fn write(&self, rel: &str, data: &[u8]) {
        let p = self.path(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, data).unwrap();
    }

    fn md5_of(&self, rel: &str) -> String {
        let data = std::fs::read(self.path(rel)).unwrap();
        // tiny md5 via md5sum binary
        let out = Command::new("md5sum")
            .arg("-")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .and_then(|mut c| {
                use std::io::Write;
                c.stdin.take().unwrap().write_all(&data)?;
                c.wait_with_output()
            })
            .unwrap();
        String::from_utf8_lossy(&out.stdout)
            .split_whitespace()
            .next()
            .unwrap()
            .to_string()
    }

    /// conffiles fixture: "path md5" lines (path without leading space).
    fn conffiles(&self, pkg: &str, entries: &[(&str, &str)]) {
        let mut s = String::new();
        for (p, m) in entries {
            s.push_str(&format!("{} {}\n", p, m));
        }
        std::fs::write(self.stub.join(format!("conffiles-{}", pkg)), s).unwrap();
    }

    fn filelist(&self, pkg: &str, paths: &[&str]) {
        std::fs::write(
            self.stub.join(format!("files-{}", pkg)),
            paths.join("\n") + "\n",
        )
        .unwrap();
    }

    fn run(&self, script: &str, args: &[&str]) -> Output {
        let mut cmd = Command::new(bin());
        cmd.args(args)
            .env("PATH", format!("{}:/usr/bin:/bin", self.stub.display()))
            .env("DPKG_ROOT", &self.root)
            .env("STUBDIR", &self.stub)
            .env("DPKG_MAINTSCRIPT_NAME", "preinst")
            .env("DPKG_MAINTSCRIPT_PACKAGE", "mypkg");
        for kv in script.split_whitespace() {
            let mut it = kv.splitn(2, '=');
            if let (Some(k), Some(v)) = (it.next(), it.next()) {
                cmd.env(k, v);
            }
        }
        cmd.output().unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn text(out: &Output) -> (String, String, i32) {
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        out.status.code().unwrap_or(-1),
    )
}

#[test]
fn usage_and_version() {
    let f = Fixture::new("usage");
    let (so, se, rc) = text(&f.run("", &["--help"]));
    assert!(rc == 0);
    assert!(so.contains("Usage: dpkg-maintscript-helper"));
    assert!(so.contains("rm_conffile"));
    assert!(se.is_empty());

    let (so, _, rc) = text(&f.run("", &["--version"]));
    assert_eq!(rc, 0);
    assert!(so.contains("dpkg-maintscript-helper version"));

    let (_, se, rc) = text(&f.run("", &[]));
    assert_eq!(rc, 1);
    assert!(se.contains("missing command"));
    assert!(se.contains("Use 'dpkg-maintscript-helper --help'"));

    let (_, se, rc) = text(&f.run("", &["bogus"]));
    assert_eq!(rc, 1);
    assert!(se.contains("command bogus is unknown"));
    assert!(se.contains("Hint: upgrading dpkg"));
}

#[test]
fn supports_command() {
    let f = Fixture::new("supports");
    for cmd in [
        "rm_conffile",
        "mv_conffile",
        "symlink_to_dir",
        "dir_to_symlink",
    ] {
        let (_, _, rc) = text(&f.run("", &["supports", cmd]));
        assert_eq!(rc, 0, "{}", cmd);
    }
    let (_, _, rc) = text(&f.run("", &["supports", "bogus"]));
    assert_eq!(rc, 1);
    let (_, _, rc) = text(&f.run("", &["supports"]));
    assert_eq!(rc, 1);

    // Missing maintainer env -> warnings + rc 1.
    let out = Command::new(bin())
        .args(["supports", "rm_conffile"])
        .env("PATH", format!("{}:/usr/bin:/bin", f.stub.display()))
        .env("DPKG_ROOT", &f.root)
        .env_remove("DPKG_MAINTSCRIPT_NAME")
        .env_remove("DPKG_MAINTSCRIPT_PACKAGE")
        .output()
        .unwrap();
    let (so, se, rc) = text(&out);
    let _ = so;
    assert_eq!(rc, 1);
    assert!(se.contains("DPKG_MAINTSCRIPT_NAME missing"));
    assert!(se.contains("DPKG_MAINTSCRIPT_PACKAGE missing"));
}

#[test]
fn rm_conffile_prepare_and_finish() {
    let f = Fixture::new("rmcf");
    f.write("/etc/foo.conf", b"x");
    let md5 = f.md5_of("/etc/foo.conf");
    f.conffiles("mypkg", &[("/etc/foo.conf", &md5)]);
    f.filelist("mypkg", &["/etc/foo.conf"]);

    // preinst install with older param -> .dpkg-remove (md5 matches).
    let (_, se, rc) = text(&f.run(
        "",
        &[
            "rm_conffile",
            "/etc/foo.conf",
            "2.0",
            "mypkg",
            "--",
            "install",
            "1.1",
        ],
    ));
    assert_eq!(rc, 0, "{}", se);
    assert!(f.path("/etc/foo.conf.dpkg-remove").exists());
    assert!(!f.path("/etc/foo.conf").exists());

    // postinst configure -> removes .dpkg-remove with message.
    let (so, _, rc) = text(&f.run(
        "DPKG_MAINTSCRIPT_NAME=postinst",
        &[
            "rm_conffile",
            "/etc/foo.conf",
            "2.0",
            "mypkg",
            "--",
            "configure",
            "1.1",
        ],
    ));
    assert_eq!(rc, 0);
    assert!(so.contains("Removing obsolete conffile"));
    assert!(!f.path("/etc/foo.conf.dpkg-remove").exists());
}

#[test]
fn rm_conffile_modified_backup() {
    let f = Fixture::new("rmcfbak");
    // conffile md5 differs from Conffiles -> .dpkg-backup.
    f.write("/etc/foo.conf", b"modified-by-user");
    f.conffiles(
        "mypkg",
        &[("/etc/foo.conf", "00000000000000000000000000000000")],
    );
    f.filelist("mypkg", &["/etc/foo.conf"]);

    let (_, _, rc) = text(&f.run(
        "",
        &[
            "rm_conffile",
            "/etc/foo.conf",
            "2.0",
            "mypkg",
            "--",
            "install",
            "1.1",
        ],
    ));
    assert_eq!(rc, 0);
    assert!(f.path("/etc/foo.conf.dpkg-backup").exists());

    // postinst -> .dpkg-backup becomes .dpkg-bak with notice.
    let (so, _, rc) = text(&f.run(
        "DPKG_MAINTSCRIPT_NAME=postinst",
        &[
            "rm_conffile",
            "/etc/foo.conf",
            "2.0",
            "mypkg",
            "--",
            "configure",
            "1.1",
        ],
    ));
    assert_eq!(rc, 0);
    assert!(so.contains("has been modified by you"));
    assert!(f.path("/etc/foo.conf.dpkg-bak").exists());
}

#[test]
fn rm_conffile_validation_errors() {
    let f = Fixture::new("rmcferr");
    let (_, se, rc) = text(&f.run("", &["rm_conffile"]));
    assert_eq!(rc, 1);
    assert!(se.contains("missing arguments after --"));

    let (_, se, rc) = text(&f.run(
        "",
        &[
            "rm_conffile",
            "etc/relative",
            "2.0",
            "mypkg",
            "--",
            "install",
            "1.1",
        ],
    ));
    assert_eq!(rc, 1);
    assert!(se.contains("is not an absolute path"));

    let (_, se, rc) = text(&f.run(
        "",
        &[
            "rm_conffile",
            "/etc/foo.conf",
            "2.0",
            "mypkg",
            "--",
            "bogusaction",
            "1.1",
        ],
    ));
    assert_eq!(rc, 0); // unknown maintainer-script param is a no-op
    let _ = se;
}

#[test]
fn mv_conffile_rename() {
    let f = Fixture::new("mvcf");
    f.write("/etc/old.conf", b"user-edited");
    f.conffiles(
        "mypkg",
        &[("/etc/old.conf", "00000000000000000000000000000000")],
    );
    f.filelist("mypkg", &["/etc/old.conf"]);

    // postinst configure: unmodified? md5 differs -> preserved as rename.
    let (so, _, rc) = text(&f.run(
        "DPKG_MAINTSCRIPT_NAME=postinst",
        &[
            "mv_conffile",
            "/etc/old.conf",
            "/etc/new.conf",
            "2.0",
            "mypkg",
            "--",
            "configure",
            "1.1",
        ],
    ));
    assert_eq!(rc, 0, "{}", so);
    assert!(so.contains("Preserving user changes"));
    assert!(f.path("/etc/new.conf").exists());
    assert!(!f.path("/etc/old.conf").exists());
}

#[test]
fn symlink_to_dir_backup_restore() {
    let f = Fixture::new("s2d");
    // /etc/link -> targetdir symlink; backup symlink staged.
    std::fs::create_dir_all(f.path("/etc")).unwrap();
    std::os::unix::fs::symlink("targetdir", f.path("/etc/link.dpkg-backup")).unwrap();
    f.conffiles("mypkg", &[("/etc/link", "0")]);
    f.filelist("mypkg", &["/etc/link"]);

    // postrm abort-install with no live path -> restore backup.
    let (so, _, rc) = text(&f.run(
        "DPKG_MAINTSCRIPT_NAME=postrm",
        &[
            "symlink_to_dir",
            "/etc/link",
            "targetdir",
            "2.0",
            "mypkg",
            "--",
            "abort-install",
            "1.1",
        ],
    ));
    assert_eq!(rc, 0, "{}", so);
    assert!(so.contains("Restoring backup"));
    let tgt = std::fs::read_link(f.path("/etc/link")).unwrap();
    assert_eq!(tgt.to_str().unwrap(), "targetdir");
}

#[test]
fn dir_to_symlink_prepare() {
    let f = Fixture::new("d2s");
    f.write("/etc/foodir/a.conf", b"x");
    f.write("/etc/foodir/b.txt", b"y");
    f.conffiles("mypkg", &[("/etc/foodir", "0")]);
    f.filelist(
        "mypkg",
        &["/etc/foodir", "/etc/foodir/a.conf", "/etc/foodir/b.txt"],
    );

    let (_, se, rc) = text(&f.run(
        "",
        &[
            "dir_to_symlink",
            "/etc/foodir",
            "/newtarget",
            "2.0",
            "mypkg",
            "--",
            "install",
            "1.1",
        ],
    ));
    assert_eq!(rc, 0, "{}", se);
    assert!(f.path("/etc/foodir.dpkg-backup/a.conf").exists());
    assert!(f.path("/etc/foodir/.dpkg-staging-dir").exists());
    assert!(f.path("/etc/foodir").is_dir());
}

#[test]
fn dir_to_symlink_blocked_by_conffile() {
    let f = Fixture::new("d2sblock");
    f.write("/etc/foodir/a.conf", b"x");
    f.conffiles("mypkg", &[("/etc/foodir/a.conf", "0")]);
    f.filelist("mypkg", &["/etc/foodir/a.conf"]);

    let (_, se, rc) = text(&f.run(
        "",
        &[
            "dir_to_symlink",
            "/etc/foodir",
            "/newtarget",
            "2.0",
            "mypkg",
            "--",
            "install",
            "1.1",
        ],
    ));
    assert_eq!(rc, 1);
    assert!(se.contains("contains conffiles"));
    assert!(f.path("/etc/foodir/a.conf").exists());
}

#[test]
fn internal_api_guard() {
    let f = Fixture::new("internal");
    // Without the internal API env var -> error.
    let (_, se, rc) = text(&f.run("", &["_internal_pkg_must_own_file", "mypkg", "/etc/foo"]));
    assert_eq!(rc, 1);
    assert!(se.contains("internal API used by external command"));

    // With API but unowned file -> error.
    f.filelist("mypkg", &["/etc/other"]);
    let (_, se, rc) = text(&f.run(
        "DPKG_MAINTSCRIPT_HELPER_INTERNAL_API=1.22.6",
        &["_internal_pkg_must_own_file", "mypkg", "/etc/foo"],
    ));
    assert_eq!(rc, 1);
    assert!(se.contains("not owned by package"));
}

#[test]
fn bad_datadir_and_colors() {
    let f = Fixture::new("datadir");
    let out = Command::new(bin())
        .args(["supports", "rm_conffile"])
        .env("PATH", "/usr/bin:/bin")
        .env("DPKG_DATADIR", "/nonexistent-xyz")
        .output()
        .unwrap();
    let (_, se, rc) = text(&out);
    assert_eq!(rc, 2);
    assert!(se.contains("cannot open /nonexistent-xyz/sh/dpkg-error.sh"));

    // DPKG_COLORS=always wraps diagnostics in ANSI codes.
    let (_, se, _) = text(&f.run("DPKG_COLORS=always", &["bogus"]));
    assert!(se.contains("\x1b[1;31m"));
}
