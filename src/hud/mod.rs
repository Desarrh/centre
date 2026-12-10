//! Jeu : HUD en jeu (ex-HUD), overlay GDI sans injection.
//! (Ébauche : portage de l'overlay à venir, voir `overlay_origine.rs`.)

use socle::theme::Palette as Colors;

pub mod reglages;

pub struct Module {
    pub r: reglages::Reglages,
}

impl Module {
    pub fn new(_test: bool) -> Self {
        Module { r: crate::stockage::charger("hud") }
    }
    pub fn basculer(&mut self) -> String {
        String::new()
    }
    /// Force l'affichage (scène Jeu) ou rend la main à l'automatique (`None`).
    pub fn forcer(&mut self, _v: Option<bool>) {}
    pub fn resume(&self) -> String {
        String::new()
    }
    /// Jeux et exclusions venus des fiches par jeu.
    pub fn set_fiches(&mut self, _jeux: Vec<String>, _exclus: Vec<String>) {}
    pub fn cli(&mut self, _args: &[String]) -> Option<Result<String, String>> {
        None
    }
    pub fn ui(&mut self, _ui: &mut egui::Ui, _pal: &Colors) {}
    pub fn flush(&mut self) {}
}
