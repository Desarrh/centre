// Relais : petit exe qui garde le nom et le chemin d'une ancienne appli (Stream Deck, Lanceur,
// Tâches) et transmet ses arguments à Control : `Control.exe --de <nom> <arguments>`.
// Sortie, erreurs et code de retour de Control sont rendus tels quels.

use std::os::windows::process::CommandExt;
use std::path::PathBuf;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn AttachConsole(pid: u32) -> i32;
}

/// Control.exe : `CENTRE_EXE` (essais), sinon `<Dev>\centre\dist\Control.exe` (ou l'ancien `Centre.exe`) à côté des
/// anciennes applis (`<Dev>\<appli>\dist\<Appli>.exe`).
fn centre() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("CENTRE_EXE") {
        return Some(PathBuf::from(p));
    }
    let dev = std::env::current_exe().ok()?.parent()?.parent()?.parent()?.to_path_buf();
    // Control (anciennement Centre) : nouvel exe d'abord, puis l'ancien
    ["Control.exe", "Centre.exe"].iter().map(|n| dev.join(r"centre\dist").join(n)).find(|p| p.is_file())
}

pub fn relayer(nom: &str) {
    // SAFETY : sans effet si l'appelant n'a pas de console.
    unsafe { AttachConsole(u32::MAX) };
    let Some(exe) = centre() else {
        eprintln!(r"Control introuvable (attendu : <Dev>\centre\dist\Control.exe)");
        std::process::exit(1);
    };
    let code = std::process::Command::new(exe)
        .arg("--de")
        .arg(nom)
        .args(std::env::args_os().skip(1))
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .status()
        .map(|s| s.code().unwrap_or(1))
        .unwrap_or_else(|e| {
            eprintln!("Control : {e}");
            1
        });
    std::process::exit(code);
}
