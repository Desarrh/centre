//! Raccourcis globaux du Centre : tous en Ctrl+Alt par défaut, tous réglables.

use serde::{Deserialize, Serialize};
use socle::tr;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Act {
    Panneau,
    EcranSuivant,
    EcranPlus,
    EcranMoins,
    Urgence,
    SortieSuivante,
    Hud,
    Micro,
    ModeJeu,
    Led,
}

impl Act {
    pub const TOUS: [Act; 10] = [Act::Panneau, Act::EcranSuivant, Act::EcranPlus, Act::EcranMoins, Act::Urgence, Act::SortieSuivante, Act::Hud, Act::Micro, Act::ModeJeu, Act::Led];

    pub fn defaut(self) -> &'static str {
        match self {
            Act::Panneau => "Ctrl+Alt+C",
            Act::EcranSuivant => "Ctrl+Alt+Fin",
            Act::EcranPlus => "Ctrl+Alt+↑",
            Act::EcranMoins => "Ctrl+Alt+↓",
            Act::Urgence => "Ctrl+Alt+Pause",
            Act::SortieSuivante => "Ctrl+Alt+S",
            Act::Hud => "Ctrl+Alt+H",
            Act::Micro => "Ctrl+Alt+M",
            Act::ModeJeu => "Ctrl+Alt+G",
            Act::Led => "Ctrl+Alt+L",
        }
    }

    pub fn nom(self) -> &'static str {
        match self {
            Act::Panneau => tr!("Ouvrir ou fermer le Centre"),
            Act::EcranSuivant => tr!("Écran : niveau suivant"),
            Act::EcranPlus => tr!("Écran : plus lumineux"),
            Act::EcranMoins => tr!("Écran : plus sombre"),
            Act::Urgence => tr!("Urgence : tout remettre à la normale"),
            Act::SortieSuivante => tr!("Son : sortie suivante"),
            Act::Hud => tr!("Afficher ou masquer le HUD"),
            Act::Micro => tr!("Couper ou rétablir le micro"),
            Act::ModeJeu => tr!("Mode jeu"),
            Act::Led => tr!("LED : allumer ou éteindre"),
        }
    }

    /// Répétition permise quand la touche reste enfoncée.
    pub fn repete(self) -> bool {
        matches!(self, Act::EcranPlus | Act::EcranMoins)
    }
}

pub fn defauts() -> Vec<(Act, String)> {
    Act::TOUS.iter().map(|a| (*a, a.defaut().to_string())).collect()
}

/// Complète une liste enregistrée avec les actions ajoutées depuis (et retire les inconnues).
pub fn completer(liste: &mut Vec<(Act, String)>) {
    for a in Act::TOUS {
        if !liste.iter().any(|(b, _)| *b == a) {
            liste.push((a, a.defaut().to_string()));
        }
    }
}

const ALT: u32 = 1;
const CTRL: u32 = 2;
const SHIFT: u32 = 4;
const WIN: u32 = 8;

/// Touche seule (sans modificateur) → code de touche virtuelle. Noms français et anglais.
pub fn touche(k: &str) -> Option<u32> {
    let k = k.trim().to_uppercase();
    Some(match k.as_str() {
        "↑" | "HAUT" | "UP" => 0x26,
        "↓" | "BAS" | "DOWN" => 0x28,
        "←" | "GAUCHE" | "LEFT" => 0x25,
        "→" | "DROITE" | "RIGHT" => 0x27,
        "FIN" | "END" => 0x23,
        "DÉBUT" | "DEBUT" | "HOME" => 0x24,
        "PAUSE" => 0x13,
        "INSER" | "INSERT" | "INS" => 0x2D,
        "SUPPR" | "DELETE" | "DEL" => 0x2E,
        "PGPRÉC" | "PGPREC" | "PAGEUP" => 0x21,
        "PGSUIV" | "PAGEDOWN" => 0x22,
        "ESPACE" | "SPACE" => 0x20,
        "VERRMAJ" | "CAPSLOCK" => 0x14,
        "ARRÊTDÉFIL" | "SCROLLLOCK" => 0x91,
        "SOURIS3" | "MOUSE3" | "CLIC MOLETTE" | "MIDDLE" => 0x04,
        "SOURIS4" | "MOUSE4" | "XBUTTON1" => 0x05,
        "SOURIS5" | "MOUSE5" | "XBUTTON2" => 0x06,
        k if k.chars().count() == 1 && k.chars().all(|c| c.is_ascii_alphanumeric()) => k.as_bytes()[0] as u32,
        k if k.starts_with('F') && k[1..].parse::<u32>().is_ok_and(|n| (1..=24).contains(&n)) => 0x6F + k[1..].parse::<u32>().ok()?,
        _ => return None,
    })
}

/// `Ctrl+Alt+S` → (modificateurs MOD_*, touche virtuelle). Il faut au moins un modificateur.
/// Chaîne vide → (0, 0) : raccourci désactivé.
pub fn parse(s: &str) -> Option<(u32, u32)> {
    if s.trim().is_empty() {
        return Some((0, 0));
    }
    let mut m = 0;
    let mut vk = None;
    for p in s.split('+') {
        match p.trim().to_uppercase().as_str() {
            "CTRL" | "CTL" | "CONTROL" => m |= CTRL,
            "ALT" => m |= ALT,
            "SHIFT" | "MAJ" => m |= SHIFT,
            "WIN" => m |= WIN,
            k => vk = Some(touche(k)?),
        }
    }
    (m != 0).then_some(())?;
    // avec Ctrl, la touche Pause envoie « Break » (VK_CANCEL), pas VK_PAUSE
    vk.map(|v| (m, if v == 0x13 && m & CTRL != 0 { 0x03 } else { v }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn analyse() {
        assert_eq!(parse("Ctrl+Alt+S"), Some((3, b'S' as u32)));
        assert_eq!(parse("ctrl+alt+↑"), Some((3, 0x26)));
        assert_eq!(parse("Ctrl+Alt+Pause"), Some((3, 0x03)));
        assert_eq!(parse("Alt+Pause"), Some((1, 0x13)));
        assert_eq!(parse("Ctrl+Maj+F5"), Some((6, 0x74)));
        assert_eq!(parse("S"), None);
        assert_eq!(parse("Ctrl+Truc"), None);
        assert_eq!(parse(""), Some((0, 0)));
        for a in Act::TOUS {
            assert!(parse(a.defaut()).is_some_and(|(m, v)| m != 0 && v != 0), "{a:?}");
        }
        assert_eq!(touche("Souris4"), Some(5));
    }
}
