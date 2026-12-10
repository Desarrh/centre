//! Micro : couper tous les micros d'un raccourci, voyant à l'écran, « maintenir pour parler ».
//! (Ébauche : implémentation à venir.)

use socle::theme::Palette as Colors;
use std::time::Duration;

pub struct Module {
    coupe: bool,
}

impl Module {
    pub fn new(_test: bool) -> Self {
        Module { coupe: false }
    }
    pub fn est_coupe(&self) -> bool {
        self.coupe
    }
    pub fn couper(&mut self, c: bool) -> String {
        self.coupe = c;
        String::new()
    }
    pub fn basculer(&mut self) -> String {
        self.couper(!self.coupe)
    }
    pub fn parler(&mut self, _appuye: bool) {}
    pub fn touche_parler(&self) -> u32 {
        0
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
