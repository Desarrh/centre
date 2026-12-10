//! Scènes : un bouton = plusieurs réglages d'un coup (Jeu, Film, Dodo, Travail).
//! Une scène active se désactive au deuxième appui : chaque module revient à son état d'avant.
//! Ici : les données, leur édition, la coupure des notifications et l'appel à Vigie.
//! L'application aux modules est dans `app.rs` (elle touche à tous).

use crate::ecran::model::Action;
use serde::{Deserialize, Serialize};
use socle::theme::Palette as Colors;
use socle::tr;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scene {
    /// identifiant stable (`jeu`, `film`…), aussi pour `--scene <id>`
    pub id: String,
    pub nom: String,
    /// écran : comme un profil (Garder = ne rien changer)
    pub ecran: Action,
    /// sortie audio (nom), vide = ne rien changer
    pub sortie: String,
    /// notifications Windows coupées (« Ne pas déranger »)
    pub notifications: bool,
    /// HUD affiché pendant la scène
    pub hud: bool,
    /// plan d'alimentation (nom), vide = ne rien changer
    pub energie: String,
    /// micro coupé pendant la scène
    pub micro: bool,
    /// mise en veille dans N minutes (0 : désactivée)
    pub minuterie: u32,
    /// Vigie `--avant-jeu` / `--apres-jeu`
    pub vigie: bool,
    /// LED : `off`, `#RRGGBB`, `mode:<nom>` ; vide = ne rien changer
    pub led: String,
}

impl Default for Scene {
    fn default() -> Self {
        Scene { id: String::new(), nom: String::new(), ecran: Action::Garder, sortie: String::new(), notifications: false, hud: false, energie: String::new(), micro: false, minuterie: 0, vigie: false, led: String::new() }
    }
}

pub fn defaut() -> Vec<Scene> {
    vec![
        Scene { id: "jeu".into(), nom: "Jeu".into(), ecran: Action::Eclairer, notifications: true, hud: true, vigie: true, ..Default::default() },
        Scene { id: "film".into(), nom: "Film".into(), ecran: Action::Niveau("Soir".into()), notifications: true, ..Default::default() },
        Scene { id: "dodo".into(), nom: "Dodo".into(), ecran: Action::Niveau("Nuit".into()), minuterie: 60, ..Default::default() },
        Scene { id: "travail".into(), nom: "Travail".into(), ecran: Action::Couper, ..Default::default() },
    ]
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reglages {
    pub scenes: Vec<Scene>,
}

impl Default for Reglages {
    fn default() -> Self {
        Reglages { scenes: defaut() }
    }
}

/// Ce qu'il faut rétablir à la fin d'une scène.
#[derive(Default, Debug)]
pub struct Avant {
    pub sortie: Option<String>,
    pub micro: Option<bool>,
    pub notifications: Option<u32>,
    pub energie: bool,
    pub hud: bool,
    pub vigie: bool,
    pub minuterie: bool,
    pub led: bool,
}

pub struct Module {
    pub r: Reglages,
    pub active: Option<usize>,
    pub avant: Avant,
    sale: bool,
}

impl Module {
    pub fn new() -> Self {
        Module { r: crate::stockage::charger("scenes"), active: None, avant: Avant::default(), sale: false }
    }

    /// Scène par identifiant ou par nom (`jeu`, `Jeu`, `game`…).
    pub fn trouver(&self, q: &str) -> Option<usize> {
        let q = crate::son::model::plier(q);
        let alias = match q.as_str() {
            "game" | "gaming" => "jeu",
            "movie" => "film",
            "sleep" | "bedtime" => "dodo",
            "work" => "travail",
            q => q,
        };
        self.r.scenes.iter().position(|s| s.id == alias || crate::son::model::plier(&s.nom) == q || crate::son::model::plier(tr!(&s.nom)) == q)
    }

    pub fn nom(&self, i: usize) -> &str {
        self.r.scenes.get(i).map_or("", |s| tr!(&s.nom))
    }

    pub fn flush(&mut self) {
        if std::mem::take(&mut self.sale) {
            if let Err(e) = crate::stockage::sauver("scenes", &self.r) {
                crate::avis::erreur(e);
            }
        }
    }

    /// Édition des scènes. `niveaux`, `sorties`, `plans` : choix proposés.
    pub fn ui(&mut self, ui: &mut egui::Ui, pal: &Colors, niveaux: &[String], sorties: &[String], plans: &[String]) {
        let mut sale = false;
        for (i, s) in self.r.scenes.iter_mut().enumerate() {
            egui::CollapsingHeader::new(egui::RichText::new(tr!(&s.nom)).size(13.5)).id_salt(("scene", i)).show(ui, |ui| {
                egui::Grid::new(("grille-scene", i)).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label(egui::RichText::new(tr!("Écran")).color(pal.muted));
                    egui::ComboBox::from_id_salt(("sc-ecran", i)).width(220.0).selected_text(action_nom(&s.ecran)).show_ui(ui, |ui| {
                        let mut choix = vec![Action::Garder, Action::Couper, Action::Eclairer];
                        choix.extend(niveaux.iter().map(|n| Action::Niveau(n.clone())));
                        for c in choix {
                            let n = action_nom(&c);
                            sale |= ui.selectable_value(&mut s.ecran, c, n).changed();
                        }
                    });
                    ui.end_row();
                    sale |= choix_texte(ui, pal, tr!("Sortie audio"), egui::IdSalt::new(("sc-sortie", i)), &mut s.sortie, sorties);
                    sale |= choix_texte(ui, pal, tr!("Alimentation"), egui::IdSalt::new(("sc-plan", i)), &mut s.energie, plans);
                    ui.label(egui::RichText::new(tr!("Mise en veille")).color(pal.muted));
                    ui.horizontal(|ui| {
                        sale |= ui.add(egui::DragValue::new(&mut s.minuterie).range(0..=600).suffix(" min")).changed();
                        ui.label(egui::RichText::new(tr!("(0 : désactivée)")).color(pal.muted).size(12.0));
                    });
                    ui.end_row();
                    sale |= champ_led(ui, pal, &mut s.led);
                    ui.end_row();
                });
                ui.horizontal_wrapped(|ui| {
                    sale |= ui.checkbox(&mut s.notifications, tr!("Notifications coupées")).changed();
                    sale |= ui.checkbox(&mut s.hud, tr!("HUD affiché")).changed();
                    sale |= ui.checkbox(&mut s.micro, tr!("Micro coupé")).changed();
                    sale |= ui.checkbox(&mut s.vigie, tr!("Vigie : libérer la mémoire")).changed();
                });
            });
        }
        if sale {
            self.sale = true;
        }
    }
}

pub fn action_nom(a: &Action) -> String {
    match a {
        Action::Garder => tr!("Ne rien changer").into(),
        Action::Couper => tr!("Normal").into(),
        Action::Eclairer => tr!("Éclairer (teinte gardée)").into(),
        Action::Niveau(n) => crate::ecran::panneau::nom_niveau(n).into(),
    }
}

/// Champ « LED » (scènes, fiches) : vérifié à la sortie du champ. Renvoie vrai si changé.
pub fn champ_led(ui: &mut egui::Ui, pal: &Colors, v: &mut String) -> bool {
    ui.label(egui::RichText::new(tr!("LED")).color(pal.muted));
    let r = ui.add(egui::TextEdit::singleline(v).desired_width(220.0).hint_text("off, #FF0000, mode:Rainbow"));
    if !r.lost_focus() {
        return false;
    }
    match crate::led::Effet::lire(v) {
        Ok(e) => *v = e.map(|e| e.texte()).unwrap_or_default(),
        Err(e) => crate::avis::erreur(e),
    }
    true
}

/// Liste déroulante « ne rien changer » + choix. Renvoie vrai si changé.
pub fn choix_texte(ui: &mut egui::Ui, pal: &Colors, label: &str, id: egui::IdSalt, v: &mut String, choix: &[String]) -> bool {
    let mut change = false;
    ui.label(egui::RichText::new(label).color(pal.muted));
    egui::ComboBox::from_id_salt(id).width(220.0).selected_text(if v.is_empty() { tr!("Ne rien changer") } else { v.as_str() }).show_ui(ui, |ui| {
        change |= ui.selectable_value(v, String::new(), tr!("Ne rien changer")).changed();
        for c in choix {
            change |= ui.selectable_value(v, c.clone(), c).changed();
        }
    });
    ui.end_row();
    change
}

// --- notifications -----------------------------------------------------------------------------

/// « Ne pas déranger » de Windows : pas d'API publique. On passe par l'état WNF de l'assistant
/// de concentration (0 = désactivé, 1 = prioritaires seulement, 2 = alarmes seulement).
/// Méthode non documentée : un refus de Windows est ignoré en silence.
pub mod notifications {
    #[repr(C)]
    struct WnfStateName(u64);
    const QUIETHOURS: WnfStateName = WnfStateName(0x0D83_063E_A3BF_1C75);

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtUpdateWnfStateData(name: *const WnfStateName, buf: *const u8, len: u32, type_id: *const u8, scope: *const u8, stamp: u32, check: u32) -> i32;
        fn NtQueryWnfStateData(name: *const WnfStateName, type_id: *const u8, scope: *const u8, stamp: *mut u32, buf: *mut u8, len: *mut u32) -> i32;
    }

    /// Valeur actuelle, si Windows la donne.
    pub fn lire() -> Option<u32> {
        let mut v = 0u32;
        let mut len = 4u32;
        let mut stamp = 0u32;
        // SAFETY : tampon de 4 octets, taille passée ; aucune autre mémoire touchée.
        let r = unsafe { NtQueryWnfStateData(&QUIETHOURS, std::ptr::null(), std::ptr::null(), &mut stamp, &mut v as *mut u32 as *mut u8, &mut len) };
        (r >= 0 && len == 4).then_some(v)
    }

    pub fn ecrire(v: u32) -> bool {
        // SAFETY : tampon de 4 octets lu par Windows.
        unsafe { NtUpdateWnfStateData(&QUIETHOURS, &v as *const u32 as *const u8, 4, std::ptr::null(), std::ptr::null(), 0, 0) >= 0 }
    }
}

// --- Vigie -------------------------------------------------------------------------------------

/// Vigie à côté des autres apps (`<Dev>\vigie\dist\Vigie.exe`). Absente : rien.
pub fn vigie(avant: bool) {
    if socle::testmode::enabled() {
        return; // règle n° 0
    }
    let Some(exe) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.parent()?.parent()?.join(r"vigie\dist\Vigie.exe"))).filter(|p| p.is_file()) else { return };
    let _ = std::process::Command::new(exe).arg(if avant { "--avant-jeu" } else { "--apres-jeu" }).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trouver_scenes() {
        let m = Module { r: Reglages::default(), active: None, avant: Avant::default(), sale: false };
        assert_eq!(m.trouver("jeu"), Some(0));
        assert_eq!(m.trouver("Game"), Some(0));
        assert_eq!(m.trouver("film"), Some(1));
        assert_eq!(m.trouver("dodo"), Some(2));
        assert_eq!(m.trouver("inconnue"), None);
    }
}
