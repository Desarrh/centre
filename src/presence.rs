//! Présence : « Je reviens » (absent), calcul d'IA sans l'utilisateur, rituel du soir.
//! Ici : les réglages et les décisions, testées sur un faux système. Ce qui touche aux autres
//! modules (LED, micro, écran, scènes, HUD) est appliqué par `app.rs`.
//! Sondage lent (15 s) seulement si l'absence ou le soir est activé : jamais de boucle serrée.

mod win;

use serde::{Deserialize, Serialize};
use socle::theme::Palette as Colors;
use socle::tr;
use std::time::{Duration, Instant};

pub const SONDAGE: Duration = Duration::from_secs(15);

/// Ce que le module demande à Windows (faux en essai : jamais de vraie pause, priorité ni
/// fermeture).
pub trait Systeme: Send {
    fn maintenant(&self) -> Instant;
    /// (jour de la semaine, 0 = dimanche ; heure ; minute)
    fn local(&self) -> (u32, u32, u32);
    /// depuis la dernière entrée clavier ou souris
    fn inactif(&self) -> Duration;
    /// une fenêtre en plein écran (vidéo, jeu) est au premier plan
    fn plein_ecran(&self) -> bool;
    /// charge du GPU (en %) des processus listés (clés d'exe), toutes cartes confondues
    fn gpu(&mut self, exes: &[String]) -> f32;
    /// met en pause ce qui joue ; renvoie les sessions mises en pause (pour reprendre)
    fn pause_medias(&mut self) -> Vec<String>;
    fn reprendre_medias(&mut self, sessions: &[String]);
    /// priorités : renvoie (pid, ancienne classe) pour les rétablir
    fn priorites(&mut self, hautes: &[String], basses: &[String]) -> Vec<(u32, u32)>;
    fn retablir_priorites(&mut self, v: &[(u32, u32)]);
    /// demande poliment (WM_CLOSE) aux fenêtres de ces applis de se fermer
    fn fermer(&mut self, exes: &[String]);
    /// une lecture est en cours dans le panneau média
    fn lecture(&mut self) -> bool;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reglages {
    // --- « Je reviens »
    pub absent: bool,
    /// minutes sans clavier ni souris
    pub inactivite_min: u32,
    /// écran éteint après N minutes d'absence (0 : jamais)
    pub ecran_min: u32,
    pub absent_medias: bool,
    pub absent_led: bool,
    pub absent_micro: bool,
    // --- calcul d'IA
    /// la scène IA démarre seule quand l'utilisateur est absent et qu'une IA charge le GPU
    pub ia_auto: bool,
    pub ia_exes: Vec<String>,
    /// charge du GPU (%) qui compte comme un calcul
    pub ia_seuil: u32,
    /// applis maison passées en priorité basse pendant le calcul
    pub ia_basses: Vec<String>,
    // --- soir ([semaine, week-end] ; le week-end = soirées du vendredi et du samedi)
    pub soir: bool,
    pub coucher: [String; 2],
    pub reveil: [String; 2],
    pub jours: [bool; 2],
    /// minutes entre deux rappels : d'abord, puis après `insister_apres` minutes
    pub rappel: [u32; 2],
    pub insister_apres: u32,
    /// « Encore 10 min » possibles
    pub sursis: u32,
    /// baisse de l'écran à chaque rappel (points)
    pub baisse: i32,
    /// applis maison fermées par le rituel
    pub fermer: Vec<String>,
}

impl Default for Reglages {
    fn default() -> Self {
        let v = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
        Reglages {
            absent: true,
            inactivite_min: 2,
            ecran_min: 5,
            absent_medias: true,
            absent_led: true,
            absent_micro: true,
            ia_auto: true,
            ia_exes: v(&["python", "pythonw", "ollama", "ollama_llama_server", "llama-server", "koboldcpp", "lm studio", "lms", "comfyui"]),
            ia_seuil: 40,
            ia_basses: v(&["tube", "lecteur", "memoire", "bilan"]),
            soir: true,
            coucher: ["23:30".into(), "00:30".into()],
            reveil: ["07:30".into(), "09:30".into()],
            jours: [true, true],
            rappel: [10, 5],
            insister_apres: 30,
            sursis: 2,
            baisse: 5,
            fermer: v(&["tube", "lecteur"]),
        }
    }
}

/// « 23:30 » → minutes depuis minuit.
pub fn minutes(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once([':', 'h', 'H'])?;
    let (h, m): (u32, u32) = (h.trim().parse().ok()?, if m.trim().is_empty() { 0 } else { m.trim().parse().ok()? });
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Ce que `app.rs` doit faire.
#[derive(Debug, PartialEq)]
pub enum Action {
    /// l'utilisateur vient de partir
    Partir,
    /// il revient : tout reprend comme avant
    Revenir,
    EteindreEcran,
    /// une IA charge le GPU pendant l'absence : scène IA
    IaDebut,
    /// le GPU est retombé : fin du calcul, après cette durée
    IaFin(Duration),
    /// rappel du soir : texte, « Encore 10 min » encore possible
    Rappel(String, bool),
    /// même rappel, mais un jeu ou une vidéo est en plein écran : dans le HUD
    RappelHud(String),
}

#[derive(Default)]
struct Absence {
    depuis: Option<Instant>,
    ecran: bool,
}

#[derive(Default)]
struct Soir {
    /// soirée en cours : jour de départ ; (prochain rappel en minutes depuis le coucher)
    jour: Option<u32>,
    prochain: u32,
    sursis_pris: u32,
    fini: bool,
}

pub struct Module {
    pub r: Reglages,
    sale: bool,
    sys: Box<dyn Systeme>,
    verrou: bool,
    absence: Absence,
    /// calcul d'IA vu : depuis quand, échantillons bas de suite
    calcul: Option<(Instant, u32)>,
    /// scène IA démarrée par le Centre (pas à la main)
    pub ia_auto: bool,
    soir: Soir,
    /// sessions média mises en pause par le Centre
    pub medias: Vec<String>,
}

impl Module {
    pub fn new(test: bool) -> Self {
        let sys: Box<dyn Systeme> = if test { Box::new(Faux::default()) } else { Box::new(win::Win::default()) };
        Self::avec(sys, crate::stockage::charger("presence"))
    }

    fn avec(sys: Box<dyn Systeme>, r: Reglages) -> Self {
        Module { r, sale: false, sys, verrou: false, absence: Absence::default(), calcul: None, ia_auto: false, soir: Soir::default(), medias: vec![] }
    }

    pub fn absent(&self) -> bool {
        self.absence.depuis.is_some()
    }

    /// Verrouillage / déverrouillage de la session (événement de Windows).
    pub fn session(&mut self, verrou: bool) -> Vec<Action> {
        self.verrou = verrou;
        self.tick()
    }

    /// Prochaine vérification, et ce qu'il faut faire maintenant.
    pub fn tick(&mut self) -> Vec<Action> {
        let mut a = vec![];
        let now = self.sys.maintenant();
        // --- absence
        if self.r.absent {
            let inactif = self.sys.inactif();
            let parti = self.verrou || (inactif >= Duration::from_secs(self.r.inactivite_min.max(1) as u64 * 60) && !self.sys.plein_ecran());
            match (self.absence.depuis, parti) {
                (None, true) => {
                    self.absence = Absence { depuis: Some(now), ecran: false };
                    if self.r.absent_medias {
                        self.medias = self.sys.pause_medias();
                    }
                    a.push(Action::Partir);
                }
                // retour : session déverrouillée et activité récente
                (Some(_), false) if !self.verrou && inactif < SONDAGE * 2 => {
                    self.absence = Absence::default();
                    let m = std::mem::take(&mut self.medias);
                    self.sys.reprendre_medias(&m);
                    if self.calcul.is_some() {
                        self.calcul = None;
                    }
                    a.push(Action::Revenir);
                }
                _ => {}
            }
            if let Some(d) = self.absence.depuis {
                if self.r.ecran_min > 0 && !self.absence.ecran && now.saturating_duration_since(d) >= Duration::from_secs(self.r.ecran_min as u64 * 60) {
                    self.absence.ecran = true;
                    a.push(Action::EteindreEcran);
                }
            }
        }
        // --- calcul d'IA : seulement pendant l'absence (ou la scène IA déjà lancée)
        if self.absent() || self.ia_auto {
            let charge = self.sys.gpu(&self.r.ia_exes);
            let haut = charge >= self.r.ia_seuil as f32;
            match (&mut self.calcul, haut) {
                (None, true) => {
                    self.calcul = Some((now, 0));
                    if self.r.ia_auto && self.absent() {
                        self.ia_auto = true;
                        a.push(Action::IaDebut);
                    }
                }
                (Some((_, bas)), true) => *bas = 0,
                // trois mesures basses de suite (~45 s) : calcul fini
                (Some((d, bas)), false) => {
                    *bas += 1;
                    if *bas >= 3 {
                        let duree = now.saturating_duration_since(*d);
                        self.calcul = None;
                        a.push(Action::IaFin(duree));
                    }
                }
                (None, false) => {}
            }
        }
        // --- soir
        if let Some(x) = self.tick_soir() {
            a.push(x);
        }
        a
    }

    /// Faut-il un réveil régulier ?
    pub fn reveil(&self) -> Option<Duration> {
        (self.r.absent || self.r.soir || self.ia_auto).then_some(SONDAGE)
    }

    /// Soirée en cours : (jour de la soirée, week-end, minutes depuis le coucher, minutes de
    /// sommeil d'ici le réveil). Un coucher après minuit (avant midi) appartient à la veille ;
    /// le réveil est le lendemain de la soirée.
    fn soiree(&self) -> Option<(u32, bool, u32, u32)> {
        let (jour, h, m) = self.sys.local();
        let t = h * 60 + m;
        for (decalage, j) in [(0, jour), (1440, (jour + 6) % 7)] {
            let we = matches!(j, 5 | 6) as usize;
            let (Some(c), Some(rv)) = (minutes(&self.r.coucher[we]), minutes(&self.r.reveil[we])) else { continue };
            // minutes depuis le minuit du jour de la soirée
            let (c, rv, t) = (c + if c < 720 { 1440 } else { 0 }, rv + 1440, t + decalage);
            if self.r.jours[we] && c <= t && t < rv {
                return Some((j, we == 1, t - c, rv - t));
            }
        }
        None
    }

    fn tick_soir(&mut self) -> Option<Action> {
        if !self.r.soir {
            return None;
        }
        let Some((jour, _, depuis, sommeil)) = self.soiree() else {
            self.soir = Soir::default();
            return None;
        };
        if self.soir.jour != Some(jour) {
            self.soir = Soir { jour: Some(jour), ..Default::default() };
        }
        if self.soir.fini || self.absent() || depuis < self.soir.prochain {
            return None;
        }
        let pas = if depuis >= self.r.insister_apres { self.r.rappel[1] } else { self.r.rappel[0] };
        self.soir.prochain = depuis + pas.max(1);
        let (_, h, m) = self.sys.local();
        let texte = tr!("Il est {h}:{m} — {s} de sommeil avant le réveil", h = h, m = format!("{m:02}"), s = format!("{} h {:02}", sommeil / 60, sommeil % 60));
        Some(if self.sys.plein_ecran() { Action::RappelHud(texte) } else { Action::Rappel(texte, self.soir.sursis_pris < self.r.sursis) })
    }

    /// « Encore 10 min ». Faux s'il n'en reste plus.
    pub fn sursis(&mut self) -> bool {
        if self.soir.sursis_pris >= self.r.sursis || self.soir.jour.is_none() {
            return false;
        }
        self.soir.sursis_pris += 1;
        if let Some((_, _, depuis, _)) = self.soiree() {
            self.soir.prochain = depuis + 10;
        }
        true
    }

    /// Le rituel a été lancé : plus de rappel ce soir.
    pub fn rituel_fait(&mut self) {
        self.soir.fini = true;
    }

    pub fn en_soiree(&self) -> bool {
        self.r.soir && self.soiree().is_some()
    }

    // --- pour la scène IA et le rituel ---------------------------------------------------------

    pub fn pause_medias(&mut self) -> Vec<String> {
        self.sys.pause_medias()
    }
    pub fn reprendre_medias(&mut self, s: &[String]) {
        self.sys.reprendre_medias(s);
    }
    pub fn priorites(&mut self) -> Vec<(u32, u32)> {
        let (h, b) = (self.r.ia_exes.clone(), self.r.ia_basses.clone());
        self.sys.priorites(&h, &b)
    }
    pub fn retablir_priorites(&mut self, v: &[(u32, u32)]) {
        self.sys.retablir_priorites(v);
    }
    pub fn fermer_applis(&mut self) {
        let f = self.r.fermer.clone();
        self.sys.fermer(&f);
    }
    pub fn lecture(&mut self) -> bool {
        self.sys.lecture()
    }

    pub fn flush(&mut self) {
        if std::mem::take(&mut self.sale) {
            if let Err(e) = crate::stockage::sauver("presence", &self.r) {
                crate::avis::erreur(e);
            }
        }
    }

    pub fn resume(&self) -> String {
        let mut v = vec![];
        if self.absent() {
            v.push(tr!("absent").to_string());
        }
        if self.ia_auto {
            v.push(tr!("calcul d'IA").to_string());
        }
        if self.en_soiree() {
            v.push(tr!("soirée").to_string());
        }
        v.join(" · ")
    }

    // --- onglet (dans Énergie) ----------------------------------------------------------------

    pub fn ui(&mut self, ui: &mut egui::Ui, pal: &Colors) {
        let r = &mut self.r;
        let mut sale = false;
        let muet = |t: &str| egui::RichText::new(t).size(12.0).color(pal.muted);
        // texte en cours gardé à part : la liste n'est relue qu'à la sortie du champ
        let liste = |ui: &mut egui::Ui, v: &mut Vec<String>, id: &str| -> bool {
            let cle = egui::Id::unique(("presence-liste", id));
            let mut t = ui.data_mut(|d| d.get_temp::<String>(cle)).unwrap_or_else(|| v.join(", "));
            let rep = ui.add(egui::TextEdit::singleline(&mut t).desired_width(420.0).id_salt(id));
            if rep.lost_focus() {
                *v = t.split(',').map(|s| crate::tray::cle(s.trim())).filter(|s| !s.is_empty()).collect();
                ui.data_mut(|d| d.remove::<String>(cle));
                return true;
            }
            if rep.has_focus() {
                ui.data_mut(|d| d.insert_temp(cle, t));
            }
            false
        };
        crate::dessin::section(ui, |_| ());
        socle::ui::section_header(ui, pal, tr!("JE REVIENS"));
        sale |= ui.checkbox(&mut r.absent, tr!("Quand je quitte le PC (verrouillage ou inactivité), mettre en pause et baisser")).changed();
        ui.horizontal(|ui| {
            ui.label(tr!("Absent après"));
            sale |= ui.add(egui::DragValue::new(&mut r.inactivite_min).range(1..=120).suffix(" min")).changed();
            ui.label(tr!("sans clavier ni souris ; écran éteint après"));
            sale |= ui.add(egui::DragValue::new(&mut r.ecran_min).range(0..=120).suffix(" min")).changed();
        });
        ui.horizontal_wrapped(|ui| {
            sale |= ui.checkbox(&mut r.absent_medias, tr!("Pause des médias")).changed();
            sale |= ui.checkbox(&mut r.absent_led, tr!("LED tamisées")).changed();
            sale |= ui.checkbox(&mut r.absent_micro, tr!("Micro coupé")).changed();
        });
        ui.label(muet(tr!("Jamais pendant un jeu ou une vidéo en plein écran. Au retour, tout reprend ; la lecture ne repart que si le Centre l'avait mise en pause.")));
        crate::dessin::section(ui, |_| ());
        socle::ui::section_header(ui, pal, tr!("CALCUL D'IA"));
        sale |= ui.checkbox(&mut r.ia_auto, tr!("Scène IA automatique quand je suis absent et qu'une IA charge le GPU")).changed();
        ui.horizontal(|ui| {
            ui.label(tr!("Seuil"));
            sale |= ui.add(egui::DragValue::new(&mut r.ia_seuil).range(5..=100).suffix(" %")).changed();
        });
        ui.label(muet(tr!("Programmes d'IA (priorité au-dessus de la normale) :")));
        sale |= liste(ui, &mut r.ia_exes, "ia-exes");
        ui.label(muet(tr!("Applis passées en priorité basse pendant le calcul :")));
        sale |= liste(ui, &mut r.ia_basses, "ia-basses");
        ui.label(muet(tr!("Limites de puissance et fréquences du GPU : jamais touchées.")));
        crate::dessin::section(ui, |_| ());
        socle::ui::section_header(ui, pal, tr!("RITUEL DU SOIR"));
        sale |= ui.checkbox(&mut r.soir, tr!("Me rappeler l'heure à partir de l'heure du coucher")).changed();
        egui::Grid::new("soir").num_columns(3).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label("");
            ui.label(egui::RichText::new(tr!("Semaine")).color(pal.muted));
            ui.label(egui::RichText::new(tr!("Vendredi et samedi")).color(pal.muted));
            ui.end_row();
            for (nom, v) in [(tr!("Actif"), None), (tr!("Coucher"), Some(0)), (tr!("Réveil"), Some(1))] {
                ui.label(nom);
                for we in 0..2 {
                    match v {
                        None => sale |= ui.checkbox(&mut r.jours[we], "").changed(),
                        Some(k) => {
                            let champ = if k == 0 { &mut r.coucher[we] } else { &mut r.reveil[we] };
                            let rep = ui.add(egui::TextEdit::singleline(champ).desired_width(60.0));
                            if rep.lost_focus() {
                                if minutes(champ).is_none() {
                                    crate::avis::erreur(tr!("Heure invalide : {h} (ex. 23:30)", h = champ.clone()));
                                }
                                sale = true;
                            }
                        }
                    }
                }
                ui.end_row();
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(tr!("Rappel toutes les"));
            sale |= ui.add(egui::DragValue::new(&mut r.rappel[0]).range(1..=60).suffix(" min")).changed();
            ui.label(tr!("puis toutes les"));
            sale |= ui.add(egui::DragValue::new(&mut r.rappel[1]).range(1..=60).suffix(" min")).changed();
            ui.label(tr!("après"));
            sale |= ui.add(egui::DragValue::new(&mut r.insister_apres).range(0..=240).suffix(" min")).changed();
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(tr!("« Encore 10 min » possibles"));
            sale |= ui.add(egui::DragValue::new(&mut r.sursis).range(0..=5)).changed();
            ui.label(tr!("Baisse de l'écran à chaque rappel"));
            sale |= ui.add(egui::DragValue::new(&mut r.baisse).range(0..=20)).changed();
        });
        ui.label(muet(tr!("Applis fermées par le rituel :")));
        sale |= liste(ui, &mut r.fermer, "soir-fermer");
        if sale {
            self.sale = true;
        }
    }
}

// --- faux système des essais ---------------------------------------------------------------------

#[derive(Default)]
pub struct Faux {
    pub t: std::sync::Arc<std::sync::Mutex<FauxEtat>>,
}

#[derive(Default)]
pub struct FauxEtat {
    pub secondes: u64,
    pub local: (u32, u32, u32),
    pub inactif: u64,
    pub plein_ecran: bool,
    pub gpu: f32,
    pub joue: bool,
    pub pauses: u32,
    pub reprises: Vec<String>,
    pub fermes: Vec<String>,
}

impl Systeme for Faux {
    fn maintenant(&self) -> Instant {
        static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        *T0.get_or_init(Instant::now) + Duration::from_secs(self.t.lock().unwrap().secondes)
    }
    fn local(&self) -> (u32, u32, u32) {
        self.t.lock().unwrap().local
    }
    fn inactif(&self) -> Duration {
        Duration::from_secs(self.t.lock().unwrap().inactif)
    }
    fn plein_ecran(&self) -> bool {
        self.t.lock().unwrap().plein_ecran
    }
    fn gpu(&mut self, _: &[String]) -> f32 {
        self.t.lock().unwrap().gpu
    }
    fn pause_medias(&mut self) -> Vec<String> {
        let mut t = self.t.lock().unwrap();
        if !std::mem::take(&mut t.joue) {
            return vec![];
        }
        t.pauses += 1;
        vec!["lecteur".into()]
    }
    fn reprendre_medias(&mut self, s: &[String]) {
        self.t.lock().unwrap().reprises.extend_from_slice(s);
    }
    fn priorites(&mut self, _: &[String], _: &[String]) -> Vec<(u32, u32)> {
        vec![(42, 0x20)]
    }
    fn retablir_priorites(&mut self, _: &[(u32, u32)]) {}
    fn fermer(&mut self, exes: &[String]) {
        self.t.lock().unwrap().fermes.extend_from_slice(exes);
    }
    fn lecture(&mut self) -> bool {
        self.t.lock().unwrap().joue
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m() -> (Module, std::sync::Arc<std::sync::Mutex<FauxEtat>>) {
        let f = Faux::default();
        let t = f.t.clone();
        (Module::avec(Box::new(f), Reglages { soir: false, ..Default::default() }), t)
    }

    #[test]
    fn absent_puis_retour() {
        let (mut p, t) = m();
        t.lock().unwrap().joue = true;
        t.lock().unwrap().inactif = 60;
        assert!(p.tick().is_empty());
        // plein écran (vidéo, jeu) : jamais absent
        t.lock().unwrap().inactif = 300;
        t.lock().unwrap().plein_ecran = true;
        assert!(p.tick().is_empty());
        t.lock().unwrap().plein_ecran = false;
        assert_eq!(p.tick(), [Action::Partir]);
        assert_eq!(t.lock().unwrap().pauses, 1);
        // écran éteint après 5 min d'absence, une fois
        t.lock().unwrap().secondes = 301;
        assert_eq!(p.tick(), [Action::EteindreEcran]);
        assert!(p.tick().is_empty());
        // retour : la lecture mise en pause par le Centre reprend
        t.lock().unwrap().inactif = 1;
        assert_eq!(p.tick(), [Action::Revenir]);
        assert_eq!(t.lock().unwrap().reprises, ["lecteur"]);
        // verrouillage : absent tout de suite, même actif ; retour au déverrouillage
        assert_eq!(p.session(true), [Action::Partir]);
        assert_eq!(p.session(false), [Action::Revenir]);
        assert_eq!(t.lock().unwrap().reprises.len(), 1, "rien mis en pause la 2e fois : rien à reprendre");
    }

    #[test]
    fn calcul_d_ia() {
        let (mut p, t) = m();
        p.r.ecran_min = 0;
        t.lock().unwrap().gpu = 90.0;
        assert!(p.tick().is_empty(), "présent : jamais de scène IA automatique");
        t.lock().unwrap().inactif = 600;
        assert_eq!(p.tick(), [Action::Partir, Action::IaDebut]);
        assert!(p.ia_auto);
        t.lock().unwrap().gpu = 5.0;
        t.lock().unwrap().secondes = 3600;
        assert!(p.tick().is_empty() && p.tick().is_empty());
        assert!(matches!(p.tick()[..], [Action::IaFin(d)] if d >= Duration::from_secs(3600)));
        assert!(p.tick().is_empty(), "une seule fin");
    }

    #[test]
    fn rappels_du_soir() {
        let (mut p, t) = m();
        p.r.soir = true;
        p.r.absent = false;
        // jeudi 23:00 : rien ; 23:30 (coucher en semaine) : rappel avec sursis possible
        t.lock().unwrap().local = (4, 23, 0);
        assert!(p.tick().is_empty());
        t.lock().unwrap().local = (4, 23, 30);
        assert!(matches!(&p.tick()[..], [Action::Rappel(s, true)] if s.contains("8 h 00")));
        assert!(p.tick().is_empty(), "pas avant 10 min");
        // deux sursis, puis plus de « Encore 10 min »
        t.lock().unwrap().local = (4, 23, 40);
        assert!(matches!(&p.tick()[..], [Action::Rappel(_, true)]));
        assert!(p.sursis() && p.sursis() && !p.sursis());
        t.lock().unwrap().local = (4, 23, 50);
        assert!(matches!(&p.tick()[..], [Action::Rappel(_, false)]));
        // après minuit (vendredi 00:10) : même soirée, rappels toutes les 5 min, dans le HUD si jeu
        t.lock().unwrap().local = (5, 0, 10);
        t.lock().unwrap().plein_ecran = true;
        assert!(matches!(&p.tick()[..], [Action::RappelHud(s)] if s.contains("7 h 20")));
        t.lock().unwrap().local = (5, 0, 14);
        assert!(p.tick().is_empty());
        t.lock().unwrap().local = (5, 0, 15);
        assert_eq!(p.tick().len(), 1);
        // rituel fait : plus rien ce soir
        p.rituel_fait();
        t.lock().unwrap().local = (5, 0, 40);
        assert!(p.tick().is_empty());
        // vendredi soir : horaire du week-end (00:30)
        t.lock().unwrap().local = (5, 23, 50);
        assert!(p.tick().is_empty());
        t.lock().unwrap().local = (6, 0, 30);
        assert!(matches!(&p.tick()[..], [Action::RappelHud(s)] if s.contains("9 h 00")));
        // jours désactivés
        p.r.jours = [false, false];
        t.lock().unwrap().local = (6, 0, 45);
        assert!(p.tick().is_empty());
    }

    #[test]
    fn heures() {
        assert_eq!(minutes("23:30"), Some(1410));
        assert_eq!(minutes("7h"), Some(420));
        assert_eq!(minutes("24:00"), None);
    }
}
