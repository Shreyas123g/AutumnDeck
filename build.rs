use std::path::Path;

fn emit_bin_res(bin: &str, res: &str) {
    println!("cargo:rerun-if-changed={}", res);
    let res_path = Path::new(res);
    if res_path.exists() {
        if let Ok(abs) = std::fs::canonicalize(res_path) {
            // Strip \\?\ extended prefix so MSVC link.exe accepts the path cleanly
            let s = abs.to_string_lossy();
            let clean = s.strip_prefix(r"\\?\").unwrap_or(&s);
            println!("cargo:rustc-link-arg-bin={}={}", bin, clean);
        }
    }
}

fn main() {
    emit_bin_res("AutumnDeck", "assets/AutumnDeck.res");
    emit_bin_res("AutumnWatchdog", "assets/AutumnWatchdog.res");
}
