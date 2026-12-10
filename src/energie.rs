//! Énergie : mode d'alimentation (par jeu, par scène), minuterie de mise en veille, anti-veille.
//! (Ébauche : implémentation à venir.)

use socle::theme::Palette as Colors;
use std::time::Duration;

pub struct Module {}

impl Module {
    pub fn new(_test: bool) -> Self {
        Module {}
    }
    /// Plans d'alimentation : (GUID, nom).
    pub fn plans(&self) -> Vec<(String, String)> {
        vec![]
    }
    pub fn plan_actif(&self) -> Option<String> {
        None
    }
    /// Active un plan (GUID ou nom). Le plan d'avant est noté pour `retablir`.
    pub fn activer(&mut self, _plan: &str) -> Result<String, String> {
        Err(String::new())
    }
    pub fn retablir(&mut self) -> Option<String> {
        None
    }
    /// Minuterie de mise en veille dans `min` minutes (alerte annulable 60 s avant).
    pub fn minuterie(&mut self, _min: u32) -> String {
        String::new()
    }
    pub fn annuler_minuterie(&mut self) -> Option<String> {
        None
    }
    pub fn resume(&self) -> String {
        String::new()
    }
    pub fn urgence(&mut self) {}
    pub fn cli(&mut self, _args: &[String]) -> Option<Result<String, String>> {
        None
    }
    pub fn ui(&mut self, _ui: &mut egui::Ui, _pal: &Colors) {}
    pub fn tick(&mut self) -> Option<Duration> {
        None
    }
    pub fn flush(&mut self) {}
}
