//! Quel jeu est au premier plan ? Bibliothèque d'Ultimate (dossiers d'installation), exe
//! ajoutés à la main, ou tout exe en plein écran fenêtré (si activé), moins les exclusions.

use std::path::PathBuf;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Premier {
    pub hwnd: isize,
    pub pid: u32,
    /// Chemin complet en minuscules.
    pub exe: String,
    pub plein_ecran: bool,
}

/// Dossiers d'installation des jeux d'Ultimate (minuscules, avec `\` final).
/// Les entrées marquées « Logiciel » (Godot…) sont ignorées. Ultimate absent → liste vide.
pub fn bibliotheque() -> Vec<String> {
    #[derive(serde::Deserialize)]
    struct Jeu {
        #[serde(rename = "installPath")]
        install_path: Option<String>,
        #[serde(default)]
        tags: Vec<String>,
    }
    let Some(p) = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("dev.local.launcher\\library.json")) else { return vec![] };
    let Ok(b) = std::fs::read(p) else { return vec![] };
    let Ok(v) = serde_json::from_slice::<Vec<Jeu>>(&b) else { return vec![] };
    v.into_iter()
        .filter(|j| !j.tags.iter().any(|t| t == "Logiciel"))
        .filter_map(|j| j.install_path)
        .filter(|p| p.len() > 3)
        .map(|p| {
            let mut p = p.to_lowercase().replace('/', "\\");
            if !p.ends_with('\\') {
                p.push('\\');
            }
            p
        })
        .collect()
}

pub fn nom_exe(chemin: &str) -> &str {
    chemin.rsplit('\\').next().unwrap_or(chemin)
}

/// Règle d'affichage automatique (pure, testée).
pub fn est_jeu(p: &Premier, dossiers: &[String], jeux: &[String], exclus: &[String], plein_ecran_auto: bool) -> bool {
    let nom = nom_exe(&p.exe);
    // applis renommées : l'exclusion enregistrée sous l'ancien nom vaut pour le nouveau
    let ancien = match nom {
        "files.exe" => "explorateur.exe",
        "viewer.exe" => "lecteur-universel.exe",
        "lookout.exe" => "vigie.exe",
        "launcher.exe" => "lanceur.exe",
        _ => nom,
    };
    if exclus.iter().any(|e| e == nom || e == ancien) || p.exe.starts_with("c:\\windows\\") {
        return false;
    }
    jeux.iter().any(|j| j == nom) || dossiers.iter().any(|d| p.exe.starts_with(d.as_str())) || (plein_ecran_auto && p.plein_ecran)
}

pub fn premier_plan() -> Option<Premier> {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_null() {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == 0 || pid == GetCurrentProcessId() {
            return None;
        }
        Some(Premier { hwnd: h as isize, pid, exe: chemin_exe(pid)?, plein_ecran: couvre_ecran(h) })
    }
}

pub fn chemin_exe(pid: u32) -> Option<String> {
    unsafe {
        let ph = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if ph.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(ph, 0, buf.as_mut_ptr(), &mut n);
        CloseHandle(ph);
        (ok != 0).then(|| String::from_utf16_lossy(&buf[..n as usize]).to_lowercase())
    }
}

/// La fenêtre couvre tout son écran (plein écran fenêtré) ?
fn couvre_ecran(h: HWND) -> bool {
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        if GetWindowRect(h, &mut r) == 0 {
            return false;
        }
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
            return false;
        }
        let m = mi.rcMonitor;
        let mut cls = [0u16; 64];
        let n = GetClassNameW(h, cls.as_mut_ptr(), 64) as usize;
        let cls = String::from_utf16_lossy(&cls[..n]);
        // Le bureau couvre aussi l'écran.
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom && cls != "Progman" && cls != "WorkerW"
    }
}

/// Un jeu est en plein écran exclusif : aucune fenêtre ne peut s'afficher par-dessus.
pub fn plein_ecran_exclusif() -> bool {
    use windows_sys::Win32::UI::Shell::*;
    let mut s = 0;
    unsafe { SHQueryUserNotificationState(&mut s) == 0 && s == QUNS_RUNNING_D3D_FULL_SCREEN }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(exe: &str, fs: bool) -> Premier {
        Premier { hwnd: 1, pid: 1, exe: exe.into(), plein_ecran: fs }
    }

    #[test]
    fn regles() {
        let d = vec!["c:\\jeux\\a short hike\\".to_string()];
        let j = vec!["valorant-win64-shipping.exe".to_string()];
        let x = vec!["opera.exe".to_string()];
        assert!(est_jeu(&p("c:\\jeux\\a short hike\\ash.exe", false), &d, &j, &x, false));
        assert!(est_jeu(&p("d:\\riot\\valorant-win64-shipping.exe", false), &d, &j, &x, false));
        assert!(!est_jeu(&p("c:\\autre\\x.exe", false), &d, &j, &x, false));
        assert!(est_jeu(&p("c:\\autre\\x.exe", true), &d, &j, &x, true));
        assert!(!est_jeu(&p("c:\\autre\\x.exe", true), &d, &j, &x, false));
        assert!(!est_jeu(&p("c:\\program files\\opera\\opera.exe", true), &d, &j, &x, true));
        assert!(!est_jeu(&p("c:\\windows\\explorer.exe", true), &d, &j, &x, true));
        // un dossier préfixe d'un autre ne doit pas déborder
        assert!(!est_jeu(&p("c:\\jeux\\a short hike 2\\b.exe", false), &d, &j, &x, false));
    }
}
