//! Affichage : résolution et fréquence en un clic ou par jeu, retour automatique.
//! (Ébauche : implémentation à venir.)

use socle::theme::Palette as Colors;
use std::time::Duration;

pub struct Module {}

impl Module {
    pub fn new(_test: bool) -> Self {
        Module {}
    }
    /// Modes proposés, au format `2560x1440@144`.
    pub fn modes(&self) -> Vec<String> {
        vec![]
    }
    pub fn actuel(&self) -> Option<String> {
        None
    }
    /// Change le mode pour la session (pas enregistré dans Windows). Texte du toast.
    pub fn appliquer(&mut self, _mode: &str) -> Result<String, String> {
        Err(String::new())
    }
    /// Revient au mode enregistré dans Windows, si on l'a changé.
    pub fn retablir(&mut self) -> Option<String> {
        None
    }
    pub fn resume(&self) -> String {
        String::new()
    }
    pub fn cli(&mut self, _args: &[String]) -> Option<Result<String, String>> {
        None
    }
    pub fn ui(&mut self, _ui: &mut egui::Ui, _pal: &Colors) {}
    pub fn tick(&mut self) -> Option<Duration> {
        None
    }
    pub fn flush(&mut self) {}
}
