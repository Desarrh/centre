//! Réglages : `%APPDATA%\HUD\settings.json` (socle::settings).

use serde::{Deserialize, Serialize};

pub const APP: &str = "HUD";

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum Coin {
    HautGauche,
    HautDroite,
    BasGauche,
    BasDroite,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Elements {
    pub images: bool,
    pub temps_image: bool,
    pub gpu: bool,
    pub cpu: bool,
    pub ram: bool,
    pub heure: bool,
    pub ping: bool,
}

impl Default for Elements {
    fn default() -> Self {
        Elements { images: true, temps_image: true, gpu: true, cpu: true, ram: true, heure: true, ping: true }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Reglages {
    pub coin: Coin,
    /// Hauteur de police en pixels.
    pub taille: i32,
    /// 0,2 à 1.
    pub opacite: f32,
    pub elements: Elements,
    /// Hôte du ping ICMP.
    pub hote_ping: String,
    /// Afficher aussi sur tout exe plein écran (borderless), pas seulement les jeux d'Ultimate.
    pub plein_ecran: bool,
    /// Noms d'exe (minuscules) sur lesquels ne jamais s'afficher automatiquement.
    pub exclus: Vec<String>,
    /// Noms d'exe ajoutés à la main comme jeux.
    pub jeux: Vec<String>,
    pub demarrage_windows: bool,
}

impl Default for Reglages {
    fn default() -> Self {
        let exclus = [
            "explorer.exe", "opera.exe", "chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "vlc.exe", "mpv.exe",
            "tube.exe", "lecteur-universel.exe", "explorateur.exe", "vigie.exe", "ultimate.exe", "lanceur.exe",
            "code.exe", "claude.exe", "devenv.exe", "obs64.exe", "applicationframehost.exe", "searchhost.exe",
            "startmenuexperiencehost.exe", "lockapp.exe", "shellexperiencehost.exe",
        ];
        Reglages {
            coin: Coin::HautGauche,
            taille: 16,
            opacite: 0.85,
            elements: Elements::default(),
            hote_ping: "1.1.1.1".into(),
            plein_ecran: true,
            exclus: exclus.iter().map(|s| s.to_string()).collect(),
            jeux: Vec::new(),
            demarrage_windows: true,
        }
    }
}

/// Démarrage avec Windows : valeur `HUD` de `HKCU\...\Run`.
pub fn appliquer_demarrage(oui: bool) -> Result<(), String> {
    use windows_sys::Win32::System::Registry::*;
    let cle: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0".encode_utf16().collect();
    let nom: Vec<u16> = "HUD\0".encode_utf16().collect();
    let mut h = std::ptr::null_mut();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, cle.as_ptr(), 0, KEY_SET_VALUE, &mut h) } != 0 {
        return Err("clé Run inaccessible".into());
    }
    let r = if oui {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let v: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain(Some(0)).collect();
        unsafe { RegSetValueExW(h, nom.as_ptr(), 0, REG_SZ, v.as_ptr() as _, (v.len() * 2) as u32) }
    } else {
        let r = unsafe { RegDeleteValueW(h, nom.as_ptr()) };
        if r == 2 { 0 } else { r } // déjà absente
    };
    unsafe { RegCloseKey(h) };
    if r == 0 { Ok(()) } else { Err(format!("registre : erreur {r}")) }
}
