#![forbid(unsafe_code)]

//! dpkg-maintscript-helper CLI — drop-in compatible with the reference tool.

use sigmaos_dpkg_maintscript_helper as dmh;
use std::process::ExitCode;

fn main() -> ExitCode {
    let prog = std::env::args()
        .next()
        .unwrap_or_else(|| "dpkg-maintscript-helper".to_string());
    let args: Vec<String> = std::env::args().skip(1).collect();
    ExitCode::from(dmh::run_default(&args, &prog) as u8)
}
