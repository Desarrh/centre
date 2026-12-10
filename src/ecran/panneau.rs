//! Panneau compact près de l'horloge, et la logique qui décide de l'état de l'écran.
//! Le dessin collecte des actions, appliquées ensuite (convention des apps).

use crate::ecran::{Ecran, Voie};
use crate::model::*;
use crate::tray;
use egui::{Ui, vec2};
use socle::icons::{self, Icon, Look};
use socle::theme::{self, Palette as Colors};
use socle::ui::Command;
use std::time::{Duration, Instant};

pub static UPDATER: socle::update::Updater = socle::update::Updater { repo: "Desarrh/penombre", current: env!("CARGO_PKG_VERSION"), asset_suffix: "windows-x64.zip", exe_name: Some("Penombre.exe") };

pub const LARGEUR: f32 = 380.0;

#[derive(Default)]
pub struct Out {
    pub hide: bool,
    pub quit: bool,
    pub hauteur: Option<f32>,
}

enum Act {
    Choisir(Etat),
    Niveau(usize),
    Cmd(tray::Cmd),
    Apercu(Option<Etat>),
    Reglages,
    Theme,
    Sale,
    Demarrage(bool),
    NouveauProfil,
    SupprimerProfil(usize),
    Installer,
    Quitter,
}

pub struct App {
    pub ecran: Box<dyn Ecran>,
    pub r: Reglages,
    pub pal: Colors,
    dark: bool,
    pub toasts: socle::ui::Toasts,
    pub out: Out,
    orig: u8,
    voie: Voie,
    dernier: Option<Rendu>,
    pause_fin: Option<Instant>,
    apercu: Option<Etat>,
    premier: Option<(String, isize)>,
    plein: bool,
    pub dernier_premier_plan: String,
    sale_depuis: Option<Instant>,
    sale: bool,
    reglages_ouverts: bool,
    maj: Option<socle::update::Release>,
    maj_rx: Option<std::sync::mpsc::Receiver<Option<socle::update::Release>>>,
    bas: f32,
    palette: socle::ui::Palette,
    aide: bool,
    hdr: bool,
    cle: Option<u32>,
    etat_ecrit: String,
}

/// Heure locale (Win32, sans dépendance).
pub fn horloge() -> Horloge {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
    use windows_sys::Win32::System::Time::SystemTimeToFileTime;
    unsafe {
        let (mut l, mut u): (SYSTEMTIME, SYSTEMTIME) = (std::mem::zeroed(), std::mem::zeroed());
        GetLocalTime(&mut l);
        GetSystemTime(&mut u);
        let ft = |s: &SYSTEMTIME| {
            let mut f: FILETIME = std::mem::zeroed();
            SystemTimeToFileTime(s, &mut f);
            ((f.dwHighDateTime as i64) << 32 | f.dwLowDateTime as i64) / 600_000_000
        };
        let (ml, mu) = (ft(&l), ft(&u));
        let bis = l.wYear % 4 == 0 && (l.wYear % 100 != 0 || l.wYear % 400 == 0);
        const CUMUL: [u32; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
        let jour_an = CUMUL[(l.wMonth.clamp(1, 12) - 1) as usize] + l.wDay as u32 + u32::from(bis && l.wMonth > 2);
        Horloge { epoch_min: mu, minute: l.wHour as i32 * 60 + l.wMinute as i32, jour_an, utc: (ml - mu) as i32 }
    }
}

fn texte_position(p: u8) -> String {
    if p > 100 { format!("Rétroéclairage {} %", p - 100) } else { format!("Luminosité {p} % (rétroéclairage au minimum)") }
}

impl App {
    pub fn new(ctx: &egui::Context, ecran: Box<dyn Ecran>, r: Reglages) -> Self {
        theme::install_fonts(ctx);
        let dark = r.sombre.unwrap_or(true);
        let pal = theme::palette(dark);
        theme::apply(ctx, &pal);
        let test = socle::testmode::enabled();
        let orig = ecran.retro_orig().unwrap_or(100);
        let mut a = App {
            ecran,
            r,
            pal,
            dark,
            toasts: Default::default(),
            out: Out::default(),
            orig,
            voie: Voie::Gamma,
            dernier: None,
            pause_fin: None,
            apercu: None,
            premier: None,
            plein: false,
            dernier_premier_plan: String::new(),
            sale_depuis: None,
            sale: false,
            reglages_ouverts: test && std::env::var_os("PENOMBRE_REGLAGES").is_some(),
            maj: None,
            maj_rx: None,
            bas: 0.0,
            palette: Default::default(),
            aide: false,
            hdr: !test && crate::ecran::hdr_actif(),
            cle: if test { Some(256) } else { crate::ecran::cle_gamma() },
            etat_ecrit: String::new(),
        };
        tray::set_niveaux(a.r.niveaux.iter().map(|n| n.nom.clone()).collect());
        a.appliquer();
        a
    }

    // --- décision --------------------------------------------------------------------------------

    /// État de base (manuel ou automatique) et rendu voulu, avec les modificateurs du moment.
    fn calcul(&mut self) -> (Etat, Rendu, Option<Cible>) {
        let h = horloge();
        let auto = etat_auto(&self.r, h, self.orig);
        if let (Some(_), Some((_, _, c))) = (self.r.manuel, auto) {
            // un choix manuel tient jusqu'à la bascule automatique suivante
            if self.r.manuel_cle != h.epoch_min - c.depuis as i64 {
                self.r.manuel = None;
                self.marquer();
            }
        }
        let (mut base, mut rendu) = match (self.r.manuel, auto) {
            (Some(m), _) => (m, m.rendu()),
            (None, Some((fin, rendu, _))) => (fin, rendu),
            (None, None) => (Etat::JOUR, Etat::JOUR.rendu()),
        };
        if let Some((exe, _)) = &self.premier {
            if let Some(p) = profil_de(&self.r.profils, exe, self.plein) {
                if p.action != Action::Garder {
                    base = avec_profil(base, &p.action, &self.r.niveaux);
                    rendu = base.rendu();
                }
            }
        }
        if let Some(e) = self.apercu {
            rendu = e.rendu();
        }
        if self.pause_fin.is_some_and(|t| t > Instant::now()) {
            rendu = Etat::JOUR.rendu();
        }
        (base, rendu, auto.map(|a| a.2))
    }

    /// Envoie à l'écran si quelque chose a changé.
    pub fn appliquer(&mut self) {
        let (base, rendu, cible) = self.calcul();
        if self.dernier != Some(rendu) {
            self.dernier = Some(rendu);
            let v = self.ecran.appliquer(&rendu);
            if v != self.voie {
                self.voie = v;
                if v == Voie::Echec {
                    self.toasts.error("Impossible de régler l'écran");
                }
            }
        }
        self.ecrire_etat(&base, &rendu, cible);
    }

    /// `etat.json` pour `--etat --json` (Stream Deck, Lanceur).
    fn ecrire_etat(&mut self, base: &Etat, rendu: &Rendu, cible: Option<Cible>) {
        let niveau = self.r.niveaux.iter().find(|n| n.etat == *base).map(|n| n.nom.clone());
        let j = serde_json::json!({
            "niveau": niveau,
            "luminosite": (rendu.gain[0] * 100.0).round(),
            "retroeclairage": rendu.retro,
            "teinte": base.teinte.nom(),
            "zero_bleu": base.zero_bleu,
            "auto": self.r.auto.actif,
            "manuel": self.r.manuel.is_some(),
            "prochaine": cible.map(|c| heure(c.prochaine.0)),
            "voie": format!("{:?}", self.voie),
        })
        .to_string();
        if j != self.etat_ecrit {
            let _ = std::fs::create_dir_all(dossier());
            let _ = socle::paths::write_atomic(&dossier().join("etat.json"), j.as_bytes());
            self.etat_ecrit = j;
        }
        tray::set_tip(&format!("Pénombre — {}", self.resume()));
    }

    fn resume(&mut self) -> String {
        let (base, _, cible) = self.calcul();
        let nom = self.r.niveaux.iter().find(|n| n.etat == base).map_or_else(|| texte_position(base.position(self.orig)), |n| n.nom.clone());
        match (cible, self.r.manuel.is_some()) {
            (Some(c), false) if c.t < 1.0 => format!("{nom} (transition {} %)", (c.t * 100.0) as u32),
            (Some(c), m) => format!("{nom}{} · {} à {}", if m { " (manuel)" } else { "" }, self.r.niveaux[c.prochaine.1].nom, heure(c.prochaine.0)),
            (None, _) => nom,
        }
    }

    fn marquer(&mut self) {
        self.sale = true;
    }

    /// Choix manuel (raccourci, panneau, CLI).
    pub fn choisir(&mut self, e: Etat) {
        let h = horloge();
        self.r.manuel_cle = etat_auto(&self.r, h, self.orig).map_or(0, |(_, _, c)| h.epoch_min - c.depuis as i64);
        self.r.manuel = Some(e);
        self.pause_fin = None;
        self.marquer();
        self.appliquer();
    }

    fn base(&mut self) -> Etat {
        self.calcul().0
    }

    pub fn niveau(&mut self, i: usize) -> String {
        let Some(n) = self.r.niveaux.get(i).cloned() else { return "Niveau inconnu".into() };
        self.choisir(n.etat);
        n.nom
    }

    pub fn suivant(&mut self) -> String {
        let b = self.base();
        let i = self.r.niveaux.iter().position(|n| n.etat == b).map_or(0, |i| (i + 1) % self.r.niveaux.len());
        self.niveau(i)
    }

    pub fn pas(&mut self, delta: i32) -> String {
        let e = self.base().pas(delta, self.orig);
        self.choisir(e);
        texte_position(e.position(self.orig))
    }

    pub fn urgence(&mut self) -> String {
        self.apercu = None;
        self.choisir(Etat::JOUR);
        self.dernier = None; // réapplique même si rien n'a changé (l'urgence a pu passer à côté)
        self.appliquer();
        "Écran remis à la normale".into()
    }

    pub fn commande(&mut self, c: tray::Cmd) -> String {
        match c {
            tray::Cmd::Niveau(i) => self.niveau(i),
            tray::Cmd::Urgence => self.urgence(),
            tray::Cmd::Pause => {
                self.pause_fin = Some(Instant::now() + Duration::from_secs(60));
                self.appliquer();
                "Pause d'une minute".into()
            }
            tray::Cmd::Report => {
                let h = horloge();
                self.r.report = if h.epoch_min < self.r.report_fin { self.r.report + 15 } else { 15 };
                self.r.report_fin = h.epoch_min + 12 * 60;
                self.r.manuel = None;
                self.marquer();
                self.appliquer();
                format!("Transition retardée de {} min", self.r.report)
            }
            tray::Cmd::Noir => {
                if !socle::testmode::enabled() {
                    tray::eteindre_ecran();
                }
                "Écran éteint : bouge la souris pour le rallumer".into()
            }
        }
    }

    /// Arguments transmis par la CLI (instance unique).
    pub fn args(&mut self, args: &[String]) -> Option<String> {
        let c = crate::cli::parse(args).ok()?;
        Some(match c {
            crate::cli::Commande::Niveau(q) => match q.as_str() {
                "suivant" => self.suivant(),
                q if q.starts_with(['+', '-']) => self.pas(q.parse().ok()?),
                q => match (trouver_niveau(&self.r.niveaux, q), q.trim_end_matches('%').trim().parse::<u8>()) {
                    (Some(i), _) => self.niveau(i),
                    // un nombre : position du curseur unique (20 = luminosité 20 %)
                    (None, Ok(p)) => {
                        let e = self.base().avec_position(p.clamp(3, 200), self.orig);
                        self.choisir(e);
                        texte_position(e.position(self.orig))
                    }
                    _ => return None,
                },
            },
            crate::cli::Commande::Urgence => self.urgence(),
            crate::cli::Commande::Pause => self.commande(tray::Cmd::Pause),
            crate::cli::Commande::Noir => self.commande(tray::Cmd::Noir),
            crate::cli::Commande::Report => self.commande(tray::Cmd::Report),
        })
    }

    pub fn premier_plan(&mut self, exe: String, hwnd: isize) {
        let k = cle_exe(&exe);
        if k == "penombre" {
            return; // notre panneau ne compte pas
        }
        if !matches!(k.as_str(), "explorer" | "shellexperiencehost" | "searchhost" | "startmenuexperiencehost") {
            self.dernier_premier_plan = k;
        }
        self.plein = tray::plein_ecran(hwnd);
        self.premier = Some((exe, hwnd));
        self.appliquer();
    }

    /// Réveils : transition en cours, pause, plein écran surveillé, enregistrement.
    pub fn tick(&mut self) -> Option<Duration> {
        // un profil « plein écran » au premier plan : on vérifie chaque seconde (rien sinon)
        let mut reveil = Duration::from_secs(30);
        if let Some((exe, h)) = self.premier.clone() {
            if self.r.profils.iter().any(|p| p.plein_ecran && cle_exe(&p.exe) == cle_exe(&exe)) {
                self.plein = tray::plein_ecran(h);
                reveil = Duration::from_secs(1);
            }
        }
        if let Some(t) = self.pause_fin {
            if t <= Instant::now() {
                self.pause_fin = None;
            } else {
                reveil = reveil.min(t - Instant::now());
            }
        }
        self.appliquer();
        if let (Some(c), None) = (self.calcul().2, self.r.manuel) {
            if c.t < 1.0 {
                reveil = reveil.min(Duration::from_secs(5));
            }
        }
        if self.sale {
            let t = *self.sale_depuis.get_or_insert_with(Instant::now);
            let reste = Duration::from_secs(1).saturating_sub(t.elapsed());
            if reste.is_zero() {
                self.flush();
            } else {
                reveil = reveil.min(reste);
            }
        }
        Some(reveil)
    }

    pub fn flush(&mut self) {
        if !self.sale {
            return;
        }
        self.sale = false;
        self.sale_depuis = None;
        if let Err(e) = socle::settings::save_to(&chemin(), &self.r) {
            self.toasts.error(format!("Réglages non enregistrés : {e}"));
        }
    }

    pub fn on_show(&mut self) {
        if socle::update::due(0) && self.maj_rx.is_none() && !socle::testmode::enabled() {
            let (tx, rx) = std::sync::mpsc::channel();
            self.maj_rx = Some(rx);
            std::thread::spawn(move || {
                let _ = tx.send(UPDATER.check().ok().flatten());
            });
        }
    }

    /// Fin propre : écran remis à la normale.
    pub fn quitter(&mut self) {
        self.flush();
        self.ecran.appliquer(&Etat::JOUR.rendu());
        let _ = std::fs::remove_file(dossier().join("etat.json"));
    }

    fn statut(&self) -> Option<(String, bool)> {
        Some(match self.voie {
            Voie::Gamma => return None,
            Voie::Echec => ("Réglage de l'écran impossible".into(), true),
            Voie::Loupe if self.hdr => ("HDR actif : teinte par la loupe Windows (sans effet en plein écran exclusif)".into(), false),
            Voie::Loupe if self.cle == Some(256) => ("Clé gamma posée : rouvre ta session Windows pour un réglage plus fin et actif en jeu".into(), false),
            Voie::Loupe => ("Clé GdiIcmGammaRange absente : repli sur la loupe Windows (sans effet en plein écran exclusif)".into(), false),
        })
    }

    fn commandes(&self) -> Vec<Command> {
        let mut v: Vec<Command> = self.r.niveaux.iter().enumerate().map(|(i, n)| Command::new(format!("n{i}"), format!("Niveau : {}", n.nom)).group("Niveaux")).collect();
        v.extend([
            Command::new("suivant", "Niveau suivant").keys("Ctrl+Alt+Fin").group("Niveaux"),
            Command::new("plus", "Plus lumineux (+5)").keys("Ctrl+Alt+↑").group("Niveaux"),
            Command::new("moins", "Plus sombre (−5)").keys("Ctrl+Alt+↓").group("Niveaux"),
            Command::new("urgence", "Urgence : tout normal").keys("Ctrl+Alt+Pause").group("Actions"),
            Command::new("report", "Encore 15 min").group("Actions"),
            Command::new("pause", "Pause 1 min").group("Actions"),
            Command::new("noir", "Noir pur (écran éteint)").group("Actions"),
            Command::new("reglages", "Réglages et profils").group("Fenêtre"),
            Command::new("theme", "Thème clair / sombre").group("Fenêtre"),
            Command::new("aide", "Aide").keys("F1").group("Fenêtre"),
            Command::new("fermer", "Fermer le panneau").keys("Échap").group("Fenêtre"),
            Command::new("molette", "Molette sur l'icône : ±5").group("Fenêtre").enabled(false),
            Command::new("quitter", "Quitter Pénombre").group("Fenêtre"),
        ]);
        v
    }

    // --- dessin ----------------------------------------------------------------------------------

    pub fn frame(&mut self, ui: &mut Ui) {
        if let Some(rx) = &self.maj_rx {
            if let Ok(r) = rx.try_recv() {
                self.maj = r;
            }
        }
        let ctx = ui.ctx().clone();
        let cmds = self.commandes();
        self.palette.handle_shortcut(&ctx);
        if ctx.input(|i| i.key_pressed(egui::Key::F1)) {
            self.aide = !self.aide;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !self.palette.is_open() && !self.aide {
            self.out.hide = true;
        }
        let mut act = vec![];
        let pal = self.pal.clone();
        let haut = ui.cursor().top();
        egui::Frame::new().fill(pal.bg).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
            ui.set_width(LARGEUR - 20.0);
            self.dessiner(ui, &mut act);
        });
        let h = ui.min_rect().bottom() - haut;
        if (h - self.bas).abs() > 0.5 {
            self.bas = h;
            self.out.hauteur = Some(h);
        }
        if let Some(id) = self.palette.show(&ctx, &pal, &cmds) {
            match id.as_str() {
                "suivant" => drop(self.suivant()),
                "plus" => drop(self.pas(5)),
                "moins" => drop(self.pas(-5)),
                "urgence" => act.push(Act::Cmd(tray::Cmd::Urgence)),
                "report" => act.push(Act::Cmd(tray::Cmd::Report)),
                "pause" => act.push(Act::Cmd(tray::Cmd::Pause)),
                "noir" => act.push(Act::Cmd(tray::Cmd::Noir)),
                "reglages" => act.push(Act::Reglages),
                "theme" => act.push(Act::Theme),
                "aide" => self.aide = true,
                "fermer" => self.out.hide = true,
                "quitter" => act.push(Act::Quitter),
                n => {
                    if let Some(i) = n.strip_prefix('n').and_then(|i| i.parse().ok()) {
                        act.push(Act::Niveau(i));
                    }
                }
            }
        }
        socle::ui::help_window(&ctx, &pal, &mut self.aide, &cmds);
        self.toasts.ui(ui, &pal);
        for a in act {
            self.agir(a, &ctx);
        }
    }

    fn agir(&mut self, a: Act, ctx: &egui::Context) {
        match a {
            Act::Choisir(e) => self.choisir(e),
            Act::Niveau(i) => drop(self.niveau(i)),
            Act::Cmd(c) => {
                let t = self.commande(c);
                self.toasts.info(t);
            }
            Act::Apercu(e) => {
                if self.apercu != e {
                    self.apercu = e;
                    self.appliquer();
                }
            }
            Act::Reglages => self.reglages_ouverts = !self.reglages_ouverts,
            Act::Theme => {
                self.dark = !self.dark;
                self.r.sombre = Some(self.dark);
                self.pal = theme::palette(self.dark);
                theme::apply(ctx, &self.pal);
                self.marquer();
            }
            Act::Sale => {
                self.marquer();
                tray::set_niveaux(self.r.niveaux.iter().map(|n| n.nom.clone()).collect());
                self.appliquer();
            }
            Act::Demarrage(on) => {
                self.r.demarrage_windows = on;
                if !socle::testmode::enabled() {
                    tray::autostart(on);
                }
                self.marquer();
            }
            Act::NouveauProfil => {
                let exe = if self.dernier_premier_plan.is_empty() { "jeu".to_string() } else { self.dernier_premier_plan.clone() };
                self.r.profils.push(Profil { exe, action: Action::Couper, plein_ecran: false });
                self.marquer();
            }
            Act::SupprimerProfil(i) => {
                if i < self.r.profils.len() {
                    self.r.profils.remove(i);
                    self.marquer();
                    self.appliquer();
                }
            }
            Act::Installer => {
                if let Some(m) = self.maj.take() {
                    self.flush();
                    match UPDATER.install(&m, &|_| {}).and_then(|exe| socle::update::relaunch(&exe)) {
                        Ok(()) => self.out.quit = true,
                        Err(e) => self.toasts.error(format!("Mise à jour : {e}")),
                    }
                }
            }
            Act::Quitter => self.out.quit = true,
        }
    }

    fn dessiner(&mut self, ui: &mut Ui, act: &mut Vec<Act>) {
        let pal = self.pal.clone();
        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
        let base = self.base();
        let resume = self.resume();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("PÉNOMBRE").size(11.0).color(pal.muted));
            ui.label(egui::RichText::new(resume).size(12.5).color(pal.text));
        });
        // niveaux : clic = choisir, survol = aperçu
        let mut survol = None;
        ui.horizontal(|ui| {
            let n = self.r.niveaux.len().max(1) as f32;
            let w = (LARGEUR - 20.0 - 8.0 * (n - 1.0)) / n;
            for (i, niv) in self.r.niveaux.iter().enumerate() {
                let r = ui.add_sized([w, 30.0], egui::Button::selectable(niv.etat == base, &niv.nom));
                if r.hovered() {
                    survol = Some(niv.etat);
                }
                if r.clicked() {
                    act.push(Act::Niveau(i));
                }
            }
        });
        if survol != self.apercu {
            act.push(Act::Apercu(survol));
        }
        // curseur unique
        let mut p = base.position(self.orig) as f32;
        ui.spacing_mut().slider_width = LARGEUR - 20.0;
        let r = ui.add(egui::Slider::new(&mut p, 3.0..=200.0).show_value(false));
        ui.spacing_mut().slider_width = 160.0;
        ui.label(egui::RichText::new(texte_position(p as u8)).size(12.5).color(pal.muted));
        if r.changed() {
            act.push(Act::Choisir(base.avec_position(p as u8, self.orig)));
        }
        // teinte
        ui.horizontal(|ui| {
            let mut t = Teinte::TOUTES.iter().position(|t| *t == base.teinte).unwrap_or(0);
            let items: Vec<(Option<Icon>, &str)> = Teinte::TOUTES.iter().map(|t| (None, t.nom())).collect();
            if socle::ui::segmented(ui, &pal, &mut t, &items) {
                act.push(Act::Choisir(Etat { teinte: Teinte::TOUTES[t], ..base }));
            }
            let mut zb = base.zero_bleu;
            if ui.checkbox(&mut zb, "Zéro bleu").changed() {
                act.push(Act::Choisir(Etat { zero_bleu: zb, ..base }));
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Encore 15 min").on_hover_text("Retarde la prochaine bascule automatique").clicked() {
                act.push(Act::Cmd(tray::Cmd::Report));
            }
            if ui.button("Pause 1 min").on_hover_text("Couleurs normales une minute, pour juger une image").clicked() {
                act.push(Act::Cmd(tray::Cmd::Pause));
            }
            if ui.button("Noir pur").on_hover_text("Éteint l'écran ; la souris le rallume").clicked() {
                act.push(Act::Cmd(tray::Cmd::Noir));
            }
            if ui.button("Urgence").on_hover_text("Tout normal (Ctrl+Alt+Pause)").clicked() {
                act.push(Act::Cmd(tray::Cmd::Urgence));
            }
        });
        if let Some((s, err)) = self.statut() {
            ui.label(egui::RichText::new(s).size(12.0).color(if err { pal.del } else { pal.muted }));
        }
        if self.reglages_ouverts {
            self.dessiner_reglages(ui, act);
        }
        ui.horizontal(|ui| {
            let look = if self.reglages_ouverts { Look::active(&pal) } else { Look::tool(&pal) };
            if icons::button(ui, Icon::Settings, 26.0, look, "Réglages et profils").clicked() {
                act.push(Act::Reglages);
            }
            if icons::button(ui, if self.dark { Icon::Sun } else { Icon::Moon }, 26.0, Look::tool(&pal), "Thème clair / sombre").clicked() {
                act.push(Act::Theme);
            }
            if let Some(m) = &self.maj {
                if ui.small_button(format!("Mettre à jour ({})", m.tag)).clicked() {
                    act.push(Act::Installer);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icons::button(ui, Icon::Power, 26.0, Look::tool(&pal), "Quitter Pénombre (écran remis à la normale)").clicked() {
                    act.push(Act::Quitter);
                }
                ui.label(egui::RichText::new(format!("v{} · socle {}", env!("CARGO_PKG_VERSION"), socle::VERSION)).size(11.0).color(pal.muted));
            });
        });
    }

    fn dessiner_reglages(&mut self, ui: &mut Ui, act: &mut Vec<Act>) {
        let pal = self.pal.clone();
        let mut sale = false;
        socle::ui::section_header(ui, &pal, "AUTOMATIQUE");
        let a = &mut self.r.auto;
        ui.horizontal(|ui| {
            sale |= ui.checkbox(&mut a.actif, "Actif").changed();
            let mut m = if a.mode == Mode::Soleil { 1 } else { 0 };
            if socle::ui::segmented(ui, &pal, &mut m, &[(None, "Heure perso"), (None, "Coucher du soleil")]) {
                a.mode = if m == 1 { Mode::Soleil } else { Mode::HeurePerso };
                sale = true;
            }
        });
        let champ = |ui: &mut Ui, s: &mut String, label: &str| -> bool {
            ui.label(egui::RichText::new(label).color(pal.muted));
            let r = ui.add(egui::TextEdit::singleline(s).desired_width(50.0));
            r.changed() && parse_heure(s).is_some()
        };
        ui.horizontal(|ui| {
            if a.mode == Mode::HeurePerso {
                sale |= champ(ui, &mut a.soir, "Soir");
            }
            sale |= champ(ui, &mut a.nuit, "Nuit");
            if a.mode == Mode::HeurePerso {
                sale |= champ(ui, &mut a.matin, "Matin");
            }
        });
        if a.mode == Mode::Soleil {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Lat.").color(pal.muted));
                sale |= ui.add(egui::DragValue::new(&mut a.lat).range(-66.0..=66.0).speed(0.05)).changed();
                ui.label(egui::RichText::new("Long.").color(pal.muted));
                sale |= ui.add(egui::DragValue::new(&mut a.lon).range(-180.0..=180.0).speed(0.05)).changed();
                ui.label(egui::RichText::new("Décalage").color(pal.muted));
                sale |= ui.add(egui::DragValue::new(&mut a.decalage).range(-180..=240).suffix(" min")).changed();
            });
        }
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Transition").color(pal.muted));
            sale |= ui.add(egui::DragValue::new(&mut a.transition_min).range(0..=120).suffix(" min")).changed();
            sale |= ui.checkbox(&mut a.tardif, "Encore plus sombre après minuit").changed();
        });
        socle::ui::section_header(ui, &pal, "JEUX ET APPS (AU PREMIER PLAN)");
        let noms: Vec<String> = self.r.niveaux.iter().map(|n| n.nom.clone()).collect();
        for (i, p) in self.r.profils.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                sale |= ui.add(egui::TextEdit::singleline(&mut p.exe).desired_width(76.0)).changed();
                egui::ComboBox::from_id_salt(("action", i)).selected_text(p.action.nom()).width(130.0).show_ui(ui, |ui| {
                    let mut choix = vec![Action::Garder, Action::Couper, Action::Eclairer];
                    choix.extend(noms.iter().map(|n| Action::Niveau(n.clone())));
                    for c in choix {
                        let n = c.nom();
                        sale |= ui.selectable_value(&mut p.action, c, n).changed();
                    }
                });
                sale |= ui.checkbox(&mut p.plein_ecran, "Plein écran").changed();
                if icons::button(ui, Icon::Trash, 22.0, Look::tool(&pal), "Supprimer").clicked() {
                    act.push(Act::SupprimerProfil(i));
                }
            });
        }
        let dernier = if self.dernier_premier_plan.is_empty() { String::new() } else { format!(" ({})", self.dernier_premier_plan) };
        if ui.button(format!("Ajouter l'app d'avant{dernier}")).clicked() {
            act.push(Act::NouveauProfil);
        }
        socle::ui::section_header(ui, &pal, "NIVEAUX");
        for n in self.r.niveaux.iter_mut().skip(1) {
            ui.horizontal(|ui| {
                ui.add_sized([60.0, 20.0], egui::Label::new(&n.nom));
                let mut l = (n.etat.lum * 100.0).round();
                if ui.add(egui::Slider::new(&mut l, 3.0..=100.0).suffix(" %")).changed() {
                    n.etat.lum = l / 100.0;
                    sale = true;
                }
            });
        }
        let mut d = self.r.demarrage_windows;
        if ui.checkbox(&mut d, "Démarrer avec Windows").changed() {
            act.push(Act::Demarrage(d));
        }
        if sale {
            act.push(Act::Sale);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ecran::Faux;

    struct Partage(std::rc::Rc<std::cell::RefCell<Faux>>);
    impl Ecran for Partage {
        fn retro_orig(&self) -> Option<u8> {
            self.0.borrow().retro_orig()
        }
        fn appliquer(&mut self, r: &Rendu) -> Voie {
            self.0.borrow_mut().appliquer(r)
        }
    }

    fn app() -> (App, std::rc::Rc<std::cell::RefCell<Faux>>) {
        let dir = std::env::temp_dir().join(format!("penombre-test-{}-{:?}", std::process::id(), std::thread::current().id()));
        unsafe { std::env::set_var("PENOMBRE_DIR", &dir) };
        let f = std::rc::Rc::new(std::cell::RefCell::new(Faux::default()));
        let mut r = Reglages::default();
        r.auto.actif = false;
        let a = App::new(&egui::Context::default(), Box::new(Partage(f.clone())), r);
        (a, f)
    }

    #[test]
    fn niveaux_urgence_et_pas() {
        let (mut a, f) = app();
        assert!(f.borrow().dernier.unwrap().neutre());
        assert_eq!(a.niveau(2), "Nuit");
        let r = f.borrow().dernier.unwrap();
        assert_eq!((r.retro, r.gain[2]), (Some(0), 0.0));
        assert_eq!(a.suivant(), "Grotte");
        assert_eq!(a.suivant(), "Jour");
        a.pas(-15);
        assert_eq!(f.borrow().dernier.unwrap().retro, Some(0));
        a.niveau(3);
        a.urgence();
        assert!(f.borrow().dernier.unwrap().neutre());
    }

    #[test]
    fn profil_tube_plein_ecran_et_pause() {
        let (mut a, f) = app();
        a.niveau(2);
        a.premier = Some((r"C:\x\Tube.exe".into(), 0));
        a.plein = true;
        a.appliquer();
        let r = f.borrow().dernier.unwrap();
        assert_eq!((r.retro, r.gain[0], r.gain[2]), (None, 1.0, 0.0));
        a.plein = false;
        a.appliquer();
        assert!(f.borrow().dernier.unwrap().gain[0] < 0.5);
        a.commande(tray::Cmd::Pause);
        assert!(f.borrow().dernier.unwrap().neutre());
    }

    #[test]
    fn cli_vers_app() {
        let (mut a, f) = app();
        let s = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(a.args(&s(&["--niveau", "nuit"])).as_deref(), Some("Nuit"));
        assert_eq!(a.args(&s(&["--niveau", "suivant"])).as_deref(), Some("Grotte"));
        a.args(&s(&["--urgence"]));
        assert!(f.borrow().dernier.unwrap().neutre());
        assert!(a.args(&s(&["--niveau", "inconnu"])).is_none());
        a.args(&s(&["--niveau", "20"]));
        let r = f.borrow().dernier.unwrap();
        assert_eq!((r.retro, (r.gain[0] * 100.0).round()), (Some(0), 20.0));
    }
}
