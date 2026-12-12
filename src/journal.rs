//! Journal local : chaque changement de l'écran ou des LED, avec sa cause, dans
//! `%APPDATA%\Centre\journal.log` (256 Kio, puis l'ancien passe en `journal.1.log`).
//! Rien de personnel : niveaux, couleurs, raccourcis et noms de programmes seulement.

use std::cell::RefCell;
use std::io::Write;

const TAILLE_MAX: u64 = 256 * 1024;

thread_local! {
    static CAUSE: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Cause des changements qui suivent (raccourci, clic, retour d'absence…), jusqu'à `oublier`
/// (fin du tour de boucle).
pub fn cause(c: impl Into<String>) {
    CAUSE.with(|x| *x.borrow_mut() = c.into());
}

pub fn oublier() {
    CAUSE.with(|x| x.borrow_mut().clear());
}

/// Une ligne : « 2026-12-12 21:00:00  écran  Soir · niveau auto 21:00 · Ctrl+Alt+Fin ».
pub fn noter(quoi: &str, texte: &str) {
    let c = CAUSE.with(|x| x.borrow().clone());
    let ligne = if c.is_empty() { format!("{}  {quoi}  {texte}\r\n", horodatage()) } else { format!("{}  {quoi}  {texte} · {c}\r\n", horodatage()) };
    let d = crate::stockage::dossier();
    let f = d.join("journal.log");
    if f.metadata().is_ok_and(|m| m.len() > TAILLE_MAX) {
        let _ = std::fs::rename(&f, d.join("journal.1.log"));
    }
    let _ = std::fs::create_dir_all(&d);
    if let Ok(mut o) = std::fs::OpenOptions::new().create(true).append(true).open(&f) {
        let _ = o.write_all(ligne.as_bytes());
    }
}

fn horodatage() -> String {
    let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

#[cfg(test)]
pub fn lignes() -> Vec<String> {
    std::fs::read_to_string(crate::stockage::dossier().join("journal.log")).unwrap_or_default().lines().map(String::from).collect()
}

#[test]
fn ligne_avec_cause_puis_sans() {
    crate::essai::dossier("journal");
    cause("Ctrl+Alt+L");
    noter("LED", "essai-journal éteintes");
    oublier();
    noter("LED", "essai-journal sans cause");
    let l = lignes();
    assert!(l.iter().any(|l| l.ends_with("LED  essai-journal éteintes · Ctrl+Alt+L")), "{l:?}");
    assert!(l.iter().any(|l| l.ends_with("LED  essai-journal sans cause")));
}
