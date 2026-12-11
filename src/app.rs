//! Le Centre : grand panneau à onglets qui réunit les modules, et ce qui les lie entre eux
//! (raccourcis, menu de l'icône, scènes, fiches par jeu, urgence globale).
//! Le dessin collecte des actions, appliquées ensuite (convention des apps).

use crate::raccourcis::{self, Act};
use crate::{affichage, avis, dessin, ecran, energie, hud, jeux, led, micro, presence, rappel, scenes, son, tray};
use egui::{Align2, Color32, CornerRadius, Id, Rect, Sense, Stroke, Ui, pos2, vec2};
use serde::{Deserialize, Serialize};
use socle::icons::{self, Icon, Look};
use socle::theme::{self, Habillage, Palette as Colors, anim, identite};
use socle::tr;
use socle::ui::Command;
use std::time::Duration;

pub static UPDATER: socle::update::Updater = socle::update::Updater { repo: "Desarrh/centre", current: env!("CARGO_PKG_VERSION"), asset_suffix: "windows-x64.zip", exe_name: Some("Centre.exe") };

pub const LARGEUR: f32 = 1200.0;
pub const HAUTEUR: f32 = 760.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Onglet {
    #[default]
    Accueil,
    Ecran,
    Son,
    Micro,
    Jeu,
    Affichage,
    Energie,
    Led,
    Reglages,
}

impl Onglet {
    pub const TOUS: [Onglet; 9] = [Onglet::Accueil, Onglet::Ecran, Onglet::Son, Onglet::Micro, Onglet::Jeu, Onglet::Affichage, Onglet::Energie, Onglet::Led, Onglet::Reglages];
    pub fn nom(self) -> &'static str {
        match self {
            Onglet::Accueil => tr!("Accueil"),
            Onglet::Ecran => tr!("Écran"),
            Onglet::Son => tr!("Son"),
            Onglet::Micro => tr!("Micro"),
            Onglet::Jeu => tr!("Jeu"),
            Onglet::Affichage => tr!("Affichage"),
            Onglet::Energie => tr!("Énergie"),
            Onglet::Led => tr!("LED"),
            Onglet::Reglages => tr!("Réglages"),
        }
    }
    fn icone(self) -> Option<Icon> {
        Some(match self {
            Onglet::Accueil => Icon::Home,
            Onglet::Ecran => Icon::Sun,
            Onglet::Son => Icon::Volume,
            Onglet::Micro | Onglet::Led => return None,
            Onglet::Jeu => Icon::Gamepad,
            Onglet::Affichage => Icon::Fullscreen,
            Onglet::Energie => Icon::Bolt,
            Onglet::Reglages => Icon::Settings,
        })
    }
    fn id(self) -> &'static str {
        match self {
            Onglet::Accueil => "accueil",
            Onglet::Ecran => "ecran",
            Onglet::Son => "son",
            Onglet::Micro => "micro",
            Onglet::Jeu => "jeu",
            Onglet::Affichage => "affichage",
            Onglet::Energie => "energie",
            Onglet::Led => "led",
            Onglet::Reglages => "reglages",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reglages {
    pub sombre: Option<bool>,
    /// "" = langue de Windows
    pub langue: String,
    pub onglet: Onglet,
    pub raccourcis: Vec<(Act, String)>,
    pub demarrage_windows: bool,
    /// dernière recherche de mise à jour (secondes Unix)
    pub derniere_maj: u64,
    /// fond d'image, verre, accent, animations (socle v0.2.0)
    pub apparence: socle::theme::Apparence,
}

impl Default for Reglages {
    fn default() -> Self {
        Reglages { sombre: None, langue: String::new(), onglet: Onglet::Accueil, raccourcis: raccourcis::defauts(), demarrage_windows: true, derniere_maj: 0, apparence: Default::default() }
    }
}

/// Ce que l'app demande à la boucle de fenêtre.
#[derive(Default)]
pub struct Out {
    pub hide: bool,
    pub quit: bool,
}

/// Identifiants du menu de l'icône.
mod menu {
    pub const OUVRIR: u32 = 1;
    pub const URGENCE: u32 = 2;
    pub const QUITTER: u32 = 3;
    pub const SORTIE: u32 = 4;
    pub const MICRO: u32 = 5;
    pub const HUD: u32 = 6;
    pub const MINUTERIE: u32 = 7;
    pub const LED: u32 = 8;
    pub const NIVEAU: u32 = 100;
    pub const SCENE: u32 = 200;
}

pub struct App {
    pub ecran: ecran::Module,
    pub son: son::Module,
    pub micro: micro::Module,
    pub hud: hud::Module,
    pub affichage: affichage::Module,
    pub energie: energie::Module,
    pub scenes: scenes::Module,
    pub jeux: jeux::Module,
    pub led: led::Module,
    pub r: Reglages,
    /// fond, verre et accent ; `composer` remplit le tampon avant le rendu d'egui
    pub hab: Habillage,
    sale: bool,
    pub pal: Colors,
    dark: bool,
    pub toasts: socle::ui::Toasts,
    pub out: Out,
    palette: socle::ui::Palette,
    aide: bool,
    maj: Option<socle::update::Release>,
    maj_rx: Option<std::sync::mpsc::Receiver<Option<socle::update::Release>>>,
    /// édition des raccourcis (texte en cours)
    touches: Vec<String>,
    pub visible: bool,
    tip: String,
    a_retablir: serde_json::Value,
    pub presence: presence::Module,
    /// prochaine vérification de la présence (au plus toutes les 15 s)
    presence_suivante: std::time::Instant,
    /// micro coupé par l'absence (à rallumer au retour)
    micro_absent: bool,
    /// fin d'un calcul d'IA, redite au retour de l'utilisateur
    calcul_fini: Option<String>,
    /// rappel du soir dans le HUD jusqu'à cet instant
    rappel_hud: Option<std::time::Instant>,
}

impl App {
    pub fn new(ctx: &egui::Context, test: bool) -> Self {
        let mut r: Reglages = crate::stockage::charger("centre");
        raccourcis::completer(&mut r.raccourcis);
        // tests : toujours en français (les textes attendus sont les clés)
        socle::i18n::init(&crate::LANGUES, if cfg!(test) { "fr" } else { &r.langue });
        theme::install_fonts(ctx);
        theme::install_display(ctx);
        let dark = r.sombre.unwrap_or_else(|| theme::system_dark(ctx));
        let mut hab = Habillage::new(ctx, identite::CENTRE, r.apparence.clone(), dark);
        if test {
            // règle n° 0 : jamais le cache des fonds de la vraie appli
            hab.set_dossier_cache("CentreTest");
        }
        let pal = *hab.palette();
        // règle n° 0 : en mode test, jamais le vrai écran ni le vrai son
        let ecran_hw: Box<dyn ecran::ecran::Ecran> = if test { Box::new(ecran::ecran::Faux::default()) } else { Box::new(ecran::ecran::Win::new()) };
        let mut re: ecran::model::Reglages = socle::settings::load_from(&ecran::model::chemin());
        re.migrer();
        let audio: Box<dyn son::audio::Audio> = if test {
            Box::new(son::audio::Faux::demo())
        } else {
            match son::audio::wasapi::Wasapi::new() {
                Ok(w) => Box::new(w),
                Err(e) => {
                    avis::erreur(tr!("Audio indisponible : {e}", e = e));
                    Box::new(son::audio::Faux::demo())
                }
            }
        };
        let rs: son::model::Reglages = socle::settings::load_from(&son::model::chemin());
        let mut a = App {
            ecran: ecran::Module::new(ecran_hw, re),
            son: son::Module::new(audio, rs),
            micro: micro::Module::new(test),
            hud: hud::Module::new(test),
            affichage: affichage::Module::new(test),
            energie: energie::Module::new(test),
            scenes: scenes::Module::new(),
            jeux: jeux::Module::new(),
            led: led::Module::new(test),
            touches: r.raccourcis.iter().map(|(_, t)| t.clone()).collect(),
            r,
            hab,
            sale: false,
            pal,
            dark,
            toasts: Default::default(),
            out: Out::default(),
            palette: Default::default(),
            aide: false,
            maj: None,
            maj_rx: None,
            visible: false,
            tip: String::new(),
            a_retablir: serde_json::Value::Null,
            presence: presence::Module::new(test),
            presence_suivante: std::time::Instant::now(),
            micro_absent: false,
            calcul_fini: None,
            rappel_hud: None,
        };
        a.jeux.importer(&a.ecran.r.profils.clone(), &a.son.moteur.reglages.profils.clone(), &a.hud.r.jeux.clone(), &a.hud.r.exclus.clone());
        a.distribuer();
        if !test {
            a.reprendre();
            a.enregistrer_raccourcis();
            tray::set_parler(a.micro.touche_parler());
        }
        a.maj_tray();
        a
    }

    // --- liens entre modules -----------------------------------------------------------------

    /// Fiches par jeu → profils de l'écran et du son, listes du HUD.
    fn distribuer(&mut self) {
        let d = self.jeux.deriver();
        if self.ecran.r.profils != d.ecran {
            self.ecran.r.profils = d.ecran;
            self.ecran.appliquer();
        }
        // profils de Mixeur sans déclencheur (`--profil <nom>`) gardés ; noms d'origine conservés
        let avant = std::mem::take(&mut self.son.moteur.reglages.profils);
        let mut profils: Vec<son::model::Profil> = avant.iter().filter(|p| p.declencheur.is_empty()).cloned().collect();
        for mut p in d.son {
            if let Some(a) = avant.iter().find(|a| a.declencheur == p.declencheur) {
                p.nom = a.nom.clone();
            }
            profils.push(p);
        }
        if profils != avant {
            self.son.moteur.sale = true;
        }
        self.son.moteur.reglages.profils = profils;
        self.hud.set_fiches(d.hud_jeux, d.hud_exclus);
    }

    pub fn enregistrer_raccourcis(&mut self) {
        let liste: Vec<tray::Touche> = self.r.raccourcis.iter().map(|(a, t)| raccourcis::parse(t).map_or((0, 0, false), |(m, vk)| (m, vk, a.repete()))).collect();
        let urgence = self.r.raccourcis.iter().position(|(a, _)| *a == Act::Urgence);
        tray::set_raccourcis(liste, urgence);
    }

    /// Action d'un raccourci global. Renvoie le texte du toast.
    pub fn raccourci(&mut self, i: usize) -> Option<String> {
        let act = self.r.raccourcis.get(i)?.0;
        Some(match act {
            Act::Panneau => return None, // géré par la boucle de fenêtre
            Act::EcranSuivant => self.ecran.suivant(),
            Act::EcranPlus => self.ecran.pas(5),
            Act::EcranMoins => self.ecran.pas(-5),
            Act::Urgence => self.urgence(),
            Act::SortieSuivante => self.son.sortie_suivante(),
            Act::Hud => self.hud.basculer(),
            Act::Micro => self.micro.basculer(),
            Act::ModeJeu => self.basculer_scene(self.scenes.trouver("jeu")?),
            Act::Led => self.led.basculer(),
            Act::ModeIa => self.basculer_scene(self.scenes.trouver("ia")?),
        })
    }

    pub fn raccourci_refuse(&self, i: usize) -> String {
        let (a, t) = self.r.raccourcis.get(i).cloned().unwrap_or((Act::Panneau, String::new()));
        tr!("Raccourci {k} ({a}) déjà pris par une autre app", k = socle::i18n::keys(&t), a = a.nom())
    }

    /// Tout à la normale : écran, résolution, alimentation, micro, scène, LED.
    pub fn urgence(&mut self) -> String {
        if let Some(i) = self.scenes.active {
            self.basculer_scene(i);
        }
        self.ecran.urgence();
        self.affichage.retablir();
        self.energie.urgence();
        self.micro.urgence();
        self.led.urgence();
        tr!("Tout est remis à la normale").into()
    }

    /// Active la scène `i`, ou la désactive si c'est déjà elle. Texte du toast.
    pub fn basculer_scene(&mut self, i: usize) -> String {
        let fin = self.scenes.active.take();
        if let Some(j) = fin {
            self.fin_scene(j);
            if j == i {
                return tr!("Scène {s} terminée", s = self.scenes.nom(i));
            }
        }
        let Some(s) = self.scenes.r.scenes.get(i).cloned() else { return String::new() };
        let test = socle::testmode::enabled();
        let mut avant = scenes::Avant::default();
        if s.ecran != ecran::model::Action::Garder {
            self.ecran.scene = Some(s.ecran.clone());
            self.ecran.appliquer();
        }
        if !s.sortie.is_empty() {
            avant.sortie = self.son.sortie_actuelle();
            if self.son.sortie_nommee(&s.sortie).is_none() {
                avis::erreur(tr!("Sortie introuvable : {s}", s = s.sortie));
            }
        }
        if s.micro {
            avant.micro = Some(self.micro.est_coupe());
            self.micro.couper(true);
        }
        if s.notifications && !test {
            avant.notifications = scenes::notifications::lire();
            scenes::notifications::ecrire(2);
        }
        if s.hud {
            avant.hud = true;
            self.hud.forcer(Some(true));
        }
        // « max » : le plan le plus performant (Performances optimales gardé s'il est actif)
        let plan = if s.energie == "max" { self.energie.plus_performant() } else { Some(s.energie.clone()).filter(|p| !p.is_empty()) };
        if let Some(p) = plan {
            match self.energie.activer(&p) {
                Ok(_) => avant.energie = true,
                Err(e) => avis::erreur(e),
            }
        }
        if s.fin_video && self.presence.lecture() {
            self.energie.minuterie_video();
            avant.minuterie = true;
        } else if s.minuterie > 0 {
            self.energie.minuterie(s.minuterie);
            avant.minuterie = true;
        }
        if s.anti_veille {
            self.energie.anti_veille(None);
            avant.anti_veille = true;
        }
        if s.medias {
            avant.medias = self.presence.pause_medias();
        }
        if s.hud_masque {
            self.hud.forcer(Some(false));
            avant.hud_masque = true;
        }
        if s.priorites {
            avant.priorites = self.presence.priorites();
        }
        if s.fermer {
            self.flush();
            self.presence.fermer_applis();
        }
        if s.ecran_eteint && !test {
            tray::eteindre_ecran();
        }
        if s.vigie {
            scenes::vigie(true);
            avant.vigie = true;
        }
        if let Some(e) = led::Effet::lire(&s.led).ok().flatten() {
            self.led.effet_scene(Some(e));
            avant.led = true;
        }
        self.scenes.avant = avant;
        self.scenes.active = Some(i);
        self.maj_tray();
        tr!("Scène {s}", s = self.scenes.nom(i))
    }

    fn fin_scene(&mut self, _i: usize) {
        let a = std::mem::take(&mut self.scenes.avant);
        if self.ecran.scene.take().is_some() {
            self.ecran.appliquer();
        }
        if let Some(s) = a.sortie {
            self.son.sortie_nommee(&s);
        }
        if let Some(m) = a.micro {
            self.micro.couper(m);
        }
        if let Some(n) = a.notifications {
            scenes::notifications::ecrire(n);
        }
        if a.hud {
            self.hud.forcer(None);
        }
        if a.energie {
            self.energie.retablir();
        }
        if a.minuterie {
            self.energie.annuler_minuterie();
        }
        if a.anti_veille {
            self.energie.arreter_anti_veille();
        }
        self.presence.reprendre_medias(&a.medias);
        if a.hud_masque {
            self.hud.forcer(None);
        }
        self.presence.retablir_priorites(&a.priorites);
        if a.vigie {
            scenes::vigie(false);
        }
        if a.led {
            self.led.effet_scene(None);
        }
        self.maj_tray();
    }

    pub fn menu(&mut self, id: u32) -> Option<String> {
        Some(match id {
            menu::URGENCE => self.urgence(),
            menu::SORTIE => self.son.sortie_suivante(),
            menu::MICRO => self.micro.basculer(),
            menu::HUD => self.hud.basculer(),
            menu::LED => self.led.basculer(),
            menu::MINUTERIE => self.energie.annuler_minuterie()?,
            menu::QUITTER => {
                self.out.quit = true;
                return None;
            }
            i if (menu::SCENE..menu::SCENE + 50).contains(&i) => self.basculer_scene((i - menu::SCENE) as usize),
            i if (menu::NIVEAU..menu::NIVEAU + 50).contains(&i) => self.ecran.niveau((i - menu::NIVEAU) as usize),
            _ => return None,
        })
    }

    /// Menu de l'icône et infobulle, refaits quand l'état change.
    pub fn maj_tray(&mut self) {
        let mut m = vec![tray::Item::new(menu::OUVRIR, tr!("Ouvrir le Centre")), tray::Item::sep()];
        let actuel = self.ecran.niveau_actuel();
        for (i, n) in self.ecran.r.niveaux.iter().enumerate() {
            m.push(tray::Item::new(menu::NIVEAU + i as u32, ecran::panneau::nom_niveau(&n.nom)).coche(actuel == Some(i)));
        }
        m.push(tray::Item::sep());
        for (i, s) in self.scenes.r.scenes.iter().enumerate() {
            m.push(tray::Item::new(menu::SCENE + i as u32, tr!("Scène {s}", s = tr!(&s.nom))).coche(self.scenes.active == Some(i)));
        }
        m.push(tray::Item::sep());
        m.push(tray::Item::new(menu::SORTIE, tr!("Sortie audio suivante")));
        m.push(tray::Item::new(menu::MICRO, tr!("Micro coupé")).coche(self.micro.est_coupe()));
        m.push(tray::Item::new(menu::HUD, tr!("Afficher ou masquer le HUD")));
        m.push(tray::Item::new(menu::LED, tr!("LED allumées")).coche(self.led.allumees()));
        m.push(tray::Item::sep());
        m.push(tray::Item::new(menu::URGENCE, tr!("Urgence : tout remettre à la normale")));
        m.push(tray::Item::new(menu::QUITTER, tr!("Quitter le Centre")));
        tray::set_menu(m);
        let mut tip = format!("Centre — {} · {}", self.ecran.resume(), self.son.resume());
        if let Some(i) = self.scenes.active {
            tip.push_str(&format!(" · {}", tr!("scène {s}", s = self.scenes.nom(i))));
        }
        if self.micro.est_coupe() {
            tip.push_str(&format!(" · {}", tr!("micro coupé")));
        }
        let p = self.presence.resume();
        if !p.is_empty() {
            tip.push_str(&format!(" · {p}"));
        }
        if tip != self.tip {
            tray::set_tip(&tip);
            self.tip = tip;
            // état pour `--etat --json`
            let j = serde_json::json!({
                "lance": true,
                "scene": self.scenes.active.and_then(|i| self.scenes.r.scenes.get(i)).map(|s| s.id.clone()),
                "micro_coupe": self.micro.est_coupe(),
            });
            let _ = std::fs::create_dir_all(crate::stockage::dossier());
            let _ = socle::paths::write_atomic(&crate::stockage::dossier().join("centre-etat.json"), j.to_string().as_bytes());
        }
    }

    /// Ce que le Centre a changé et qu'il faudrait remettre s'il plantait (plan, notifications,
    /// résolution) : `a-retablir.json`, relu au lancement suivant.
    fn noter_a_retablir(&mut self) {
        let j = serde_json::json!({
            "plan": self.energie.avant,
            "notifications": self.scenes.avant.notifications,
            "affichage": self.affichage.change(),
        });
        let vide = self.energie.avant.is_none() && self.scenes.avant.notifications.is_none() && !self.affichage.change();
        let f = crate::stockage::dossier().join("a-retablir.json");
        if vide {
            if f.exists() {
                let _ = std::fs::remove_file(f);
            }
        } else if self.a_retablir != j {
            let _ = std::fs::create_dir_all(crate::stockage::dossier());
            let _ = socle::paths::write_atomic(&f, j.to_string().as_bytes());
        }
        self.a_retablir = j;
    }

    /// Lancement après un plantage : remet ce que le Centre avait changé.
    fn reprendre(&mut self) {
        let f = crate::stockage::dossier().join("a-retablir.json");
        let Some(j) = std::fs::read(&f).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else { return };
        if let Some(p) = j["plan"].as_str() {
            self.energie.avant = Some(p.to_string());
            self.energie.retablir();
        }
        if let Some(n) = j["notifications"].as_u64() {
            scenes::notifications::ecrire(n as u32);
        }
        if j["affichage"].as_bool() == Some(true) {
            self.affichage.revenir_defaut();
        }
        let _ = std::fs::remove_file(f);
        avis::info(tr!("Réglages remis comme avant le dernier arrêt du Centre"));
    }

    pub fn premier_plan(&mut self, pid: u32, exe: String, hwnd: isize) -> Option<String> {
        if let Some(f) = self.jeux.premier_plan(pid, &exe) {
            if !f.affichage.is_empty() {
                if let Err(e) = self.affichage.appliquer(&f.affichage) {
                    avis::erreur(e);
                }
            }
            if !f.energie.is_empty() {
                if let Err(e) = self.energie.activer(&f.energie) {
                    avis::erreur(e);
                }
            }
            tray::attendre_fin(pid);
        }
        let t = self.son.premier_plan(pid, &exe);
        self.led.effet_jeu(self.jeux.led(&exe));
        self.ecran.premier_plan(exe, hwnd);
        t
    }

    pub fn fin(&mut self, pid: u32) {
        self.son.fin(pid);
        if let Some(e) = self.jeux.fin(pid) {
            // un autre jeu à fiche encore lancé, ou la scène active, garde la main
            if e.affichage {
                match self.jeux.autre(true).map(|f| f.affichage.clone()) {
                    Some(m) => drop(self.affichage.appliquer(&m)),
                    None => drop(self.affichage.retablir()),
                }
            }
            if e.energie {
                let scene = self.scenes.active.and_then(|i| self.scenes.r.scenes.get(i)).map(|s| s.energie.clone()).filter(|p| !p.is_empty());
                match self.jeux.autre(false).map(|f| f.energie.clone()).or(scene) {
                    Some(p) => drop(self.energie.activer(&p)),
                    None => drop(self.energie.retablir()),
                }
            }
        }
    }

    /// Commande de la ligne de commande (instance unique ou relais). (code, texte).
    pub fn args(&mut self, args: &[String]) -> (i32, String) {
        let r = crate::cli::executer(self, args);
        self.maj_tray();
        r
    }

    pub fn tick(&mut self) -> Option<Duration> {
        let p = self.tick_presence();
        let mut t = [self.ecran.tick(), self.son.tick(), self.micro.tick(), self.affichage.tick(), self.energie.tick(), p].into_iter().flatten().min();
        if self.sale {
            self.sale = false;
            if let Err(e) = crate::stockage::sauver("centre", &self.r) {
                avis::erreur(e);
            }
        }
        self.scenes.flush();
        self.jeux.flush();
        self.hud.flush();
        // infobulle : la transition de l'écran avance toute seule
        if t.is_some_and(|d| d > Duration::from_secs(30)) || t.is_none() {
            t = Some(Duration::from_secs(30));
        }
        // LED : suivent le niveau de l'écran (s'il tombe juste sur un niveau)
        let n = self.ecran.niveau_actuel().and_then(|i| self.ecran.r.niveaux.get(i)).map(|n| n.nom.clone());
        self.led.tick(n.as_deref());
        self.maj_tray();
        self.noter_a_retablir();
        t
    }

    pub fn flush(&mut self) {
        self.ecran.flush();
        self.son.flush();
        self.micro.flush();
        self.affichage.flush();
        self.energie.flush();
        self.scenes.flush();
        self.jeux.flush();
        self.hud.flush();
        self.led.flush();
        self.presence.flush();
        if std::mem::take(&mut self.sale) {
            let _ = crate::stockage::sauver("centre", &self.r);
        }
    }

    pub fn on_show(&mut self) {
        self.son.on_show();
        // au plus une recherche par 24 h (le Centre reste lancé des jours)
        if socle::update::due(self.r.derniere_maj) && self.maj_rx.is_none() && !socle::testmode::enabled() {
            self.r.derniere_maj = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            self.sale = true;
            let (tx, rx) = std::sync::mpsc::channel();
            self.maj_rx = Some(rx);
            std::thread::spawn(move || {
                let _ = tx.send(UPDATER.check().ok().flatten());
            });
        }
    }

    pub fn on_hide(&mut self) {
        self.ecran.fin_apercu();
        self.flush();
    }

    /// Fin propre : tout à la normale.
    pub fn quitter(&mut self) {
        if let Some(i) = self.scenes.active.take() {
            self.fin_scene(i);
        }
        self.affichage.retablir();
        self.energie.urgence();
        self.micro.urgence();
        self.flush();
        if !socle::testmode::enabled() {
            // rétroéclairage d'origine remis tout de suite (le thread DDC ne survit pas à la sortie)
            ecran::ecran::urgence();
        }
        self.ecran.quitter();
        self.hud.arreter();
        self.led.quitter();
        let _ = std::fs::remove_file(crate::stockage::dossier().join("a-retablir.json"));
    }

    // --- présence : absent, calcul d'IA, soir -------------------------------------------------

    /// Toutes les 15 s au plus (et à chaque verrouillage) : ce que la présence demande.
    fn tick_presence(&mut self) -> Option<Duration> {
        let now = std::time::Instant::now();
        if self.rappel_hud.is_some_and(|t| now >= t) {
            self.rappel_hud = None;
            hud::overlay::message(None);
            self.hud.forcer(None);
        }
        let r = self.presence.reveil()?;
        if now >= self.presence_suivante {
            self.presence_suivante = now + r;
            let a = self.presence.tick();
            self.appliquer_presence(a);
        }
        Some(self.presence_suivante.saturating_duration_since(now))
    }

    pub fn session(&mut self, verrou: bool) -> Option<String> {
        let a = self.presence.session(verrou);
        self.appliquer_presence(a);
        None
    }

    fn appliquer_presence(&mut self, actions: Vec<presence::Action>) {
        let test = socle::testmode::enabled();
        for a in actions {
            match a {
                presence::Action::Partir => {
                    self.led.absent = self.presence.r.absent_led;
                    if self.presence.r.absent_micro && !self.micro.est_coupe() {
                        self.micro.couper(true);
                        self.micro_absent = true;
                    }
                }
                presence::Action::Revenir => {
                    self.led.absent = false;
                    if std::mem::take(&mut self.micro_absent) {
                        self.micro.couper(false);
                    }
                    // le calcul d'IA tournait pour l'absence : tout revient
                    let ia = self.scenes.trouver("ia");
                    if ia.is_some() && self.scenes.active == ia {
                        self.basculer_scene(ia.unwrap());
                    }
                    self.presence.ia_auto = false;
                    if let Some(m) = self.calcul_fini.take() {
                        avis::ok(m);
                    }
                }
                presence::Action::EteindreEcran => {
                    if !test {
                        tray::eteindre_ecran();
                    }
                }
                presence::Action::IaDebut => {
                    if let Some(i) = self.scenes.trouver("ia").filter(|_| self.scenes.active.is_none()) {
                        self.basculer_scene(i);
                    } else {
                        self.presence.ia_auto = false;
                    }
                }
                presence::Action::IaFin(d) => {
                    let m = tr!("Calcul d'IA terminé, après {d}", d = duree(d));
                    if self.presence.ia_auto {
                        if let Some(i) = self.scenes.trouver("ia").filter(|i| self.scenes.active == Some(*i)) {
                            self.basculer_scene(i);
                        }
                        self.presence.ia_auto = false;
                    }
                    avis::ok(m.clone());
                    self.calcul_fini = Some(m);
                }
                presence::Action::Rappel(t, sursis) => {
                    rappel::montrer(&t, sursis);
                    if self.presence.r.baisse > 0 {
                        self.ecran.pas(-self.presence.r.baisse);
                    }
                }
                presence::Action::RappelHud(t) => {
                    hud::overlay::message(Some(t));
                    self.hud.forcer(Some(true));
                    self.rappel_hud = Some(std::time::Instant::now() + Duration::from_secs(60));
                }
            }
        }
        self.maj_tray();
    }

    /// Clic sur le rappel du soir.
    pub fn rappel(&mut self, n: u8) -> Option<String> {
        Some(match n {
            0 if self.presence.sursis() => tr!("Encore 10 min").into(),
            0 => tr!("Plus de sursis ce soir").into(),
            _ => self.rituel(),
        })
    }

    /// Rituel du soir : scène Dodo (état enregistré, applis du soir fermées, écran Grotte, LED
    /// éteintes, veille à la fin de la vidéo), plus de rappel ce soir.
    pub fn rituel(&mut self) -> String {
        self.presence.rituel_fait();
        rappel::cacher();
        let Some(i) = self.scenes.trouver("dodo") else { return String::new() };
        if self.scenes.active == Some(i) {
            return tr!("Rituel du soir déjà lancé").into();
        }
        self.basculer_scene(i);
        tr!("Rituel du soir : bonne nuit").into()
    }

    pub fn ouvrir_onglet(&mut self, o: Onglet) {
        if self.r.onglet != o {
            self.r.onglet = o;
            self.sale = true;
        }
    }

    // --- palette ----------------------------------------------------------------------------

    fn commandes(&self) -> Vec<Command> {
        let mut v: Vec<Command> = Onglet::TOUS.iter().map(|o| Command::new(format!("onglet.{}", o.id()), tr!("Aller à : {o}", o = o.nom())).group(tr!("Onglets"))).collect();
        for (i, s) in self.scenes.r.scenes.iter().enumerate() {
            v.push(Command::new(format!("scene.{i}"), tr!("Scène {s}", s = tr!(&s.nom))).group(tr!("Scènes")));
        }
        for (id, nom) in self.ecran.commandes() {
            v.push(Command::new(id, nom).group(tr!("Écran")));
        }
        for (id, nom) in self.led.commandes() {
            v.push(Command::new(id, nom).group(tr!("LED")));
        }
        for (a, t) in &self.r.raccourcis {
            if *a != Act::Panneau {
                v.push(Command::new(format!("act.{a:?}"), a.nom()).keys(socle::i18n::keys(t)).group(tr!("Actions")));
            }
        }
        v.push(Command::new("theme", tr!("Thème clair / sombre")).group(tr!("Fenêtre")));
        v.extend(self.hab.commandes());
        v.extend(socle::i18n::commands());
        v.push(Command::new("aide", tr!("Aide")).keys("F1").group(tr!("Fenêtre")));
        v.push(Command::new("fermer", tr!("Fermer le panneau")).keys(socle::i18n::keys("Échap")).group(tr!("Fenêtre")));
        v.push(Command::new("molette", tr!("Molette sur l'icône : volume général")).group(tr!("Fenêtre")).enabled(false));
        v.push(Command::new("rituel", tr!("Rituel du soir")).group(tr!("Scènes")));
        v.push(Command::new("quitter", tr!("Quitter le Centre")).group(tr!("Fenêtre")));
        v
    }

    fn commande(&mut self, id: &str, ctx: &egui::Context) {
        match self.hab.executer(ctx, id) {
            Some(socle::theme::Retour::OuvrirApparence) => return self.ouvrir_onglet(Onglet::Reglages),
            Some(socle::theme::Retour::Fait) => return,
            None => {}
        }
        if let Some(o) = id.strip_prefix("onglet.").and_then(|o| Onglet::TOUS.into_iter().find(|x| x.id() == o)) {
            return self.ouvrir_onglet(o);
        }
        if let Some(i) = id.strip_prefix("scene.").and_then(|i| i.parse().ok()) {
            let t = self.basculer_scene(i);
            return avis::info(t);
        }
        if let Some(t) = self.ecran.commande_id(id).or_else(|| self.led.commande_id(id)) {
            return avis::info(t);
        }
        if let Some(a) = id.strip_prefix("act.").and_then(|a| Act::TOUS.into_iter().find(|x| format!("{x:?}") == a)) {
            if let Some(i) = self.r.raccourcis.iter().position(|(b, _)| *b == a) {
                if let Some(t) = self.raccourci(i) {
                    avis::info(t);
                }
            }
            return;
        }
        if let Some(code) = socle::i18n::run_command(id) {
            self.r.langue = code.into();
            self.sale = true;
            self.maj_tray();
            return;
        }
        match id {
            "theme" => self.theme(ctx),
            "aide" => self.aide = true,
            "fermer" => self.out.hide = true,
            "quitter" => self.out.quit = true,
            "rituel" => avis::info(self.rituel()),
            _ => {}
        }
    }

    fn theme(&mut self, ctx: &egui::Context) {
        self.dark = !self.dark;
        self.r.sombre = Some(self.dark);
        self.hab.set_sombre(ctx, self.dark);
        self.pal = *self.hab.palette();
        self.sale = true;
    }

    // --- dessin -----------------------------------------------------------------------------

    pub fn frame(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.hab.debut(&ctx);
        self.pal = *self.hab.palette();
        dessin::style(&ctx, &self.pal, self.hab.avec_image(), self.dark);
        if let Some(r) = self.maj_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.maj = r;
            self.maj_rx = None;
        }
        for (g, t) in avis::prendre() {
            match g {
                avis::Genre::Info => self.toasts.info(t),
                avis::Genre::Ok => self.toasts.ok(t),
                avis::Genre::Erreur => self.toasts.error(t),
            }
        }
        let cmds = self.commandes();
        self.palette.handle_shortcut(&ctx);
        if ctx.input(|i| i.key_pressed(egui::Key::F1)) {
            self.aide = !self.aide;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !self.palette.is_open() && !self.aide {
            self.out.hide = true;
        }
        // Ctrl+1…9 : onglets (touche physique, marche en AZERTY)
        if let Some(o) = socle::keys::consume_ctrl_digit(&ctx).and_then(|d| Onglet::TOUS.get((d as usize).wrapping_sub(1))) {
            self.ouvrir_onglet(*o);
        }
        // une image déposée sur la fenêtre devient le fond (l'onglet Réglages le gère lui-même)
        if self.r.onglet != Onglet::Reglages {
            self.hab.gerer_depot(&ctx);
        }
        let pal = self.pal;
        let s = ui.max_rect();
        let m = 12.0;
        let col = Rect::from_min_size(s.min + vec2(m, m), vec2(206.0, s.height() - 2.0 * m));
        self.colonne(ui, col, &pal);
        // panneau de contenu : la deuxième (et dernière) surface de verre
        let panneau = Rect::from_min_max(pos2(col.right() + 10.0, s.top() + m), pos2(s.right() - m, s.bottom() - m));
        dessin::verre(ui, &pal, panneau, dessin::ARRONDI);
        let dedans = panneau.shrink2(vec2(28.0, 20.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(dedans), |ui| {
            let (titre, resume) = self.entete();
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(titre).font(dessin::fd(26.0)).color(pal.text));
                ui.add_space(10.0);
                ui.add(egui::Label::new(egui::RichText::new(resume).size(13.5).color(pal.muted)).truncate());
            });
            ui.add_space(12.0);
            dessin::filet(ui);
            ui.add_space(12.0);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.contenu(ui, &pal));
        });
        if let Some(id) = self.palette.show(&ctx, &pal, &cmds) {
            self.commande(&id, &ctx);
        }
        socle::ui::help_window(&ctx, &pal, &mut self.aide, &cmds);
        self.toasts.ui(ui, &pal);
        if self.hab.modifie() {
            self.r.apparence = self.hab.apparence.clone();
            self.sale = true;
        }
    }

    /// Titre de l'onglet et son état en une ligne (des informations réelles, pas de formule).
    fn entete(&mut self) -> (String, String) {
        let o = self.r.onglet;
        let resume = match o {
            Onglet::Accueil => {
                let mut v = vec![];
                if let Some(i) = self.scenes.active {
                    v.push(tr!("scène {s}", s = self.scenes.nom(i)));
                }
                v.push(self.micro.resume());
                v.push(self.hud.resume());
                v.join(" · ")
            }
            Onglet::Ecran => self.ecran.resume(),
            Onglet::Son => self.son.resume(),
            Onglet::Micro => self.micro.resume(),
            Onglet::Jeu => self.hud.resume(),
            Onglet::Affichage => self.affichage.resume(),
            Onglet::Energie => self.energie.resume(),
            Onglet::Led => self.led.resume(),
            Onglet::Reglages => tr!("Ctrl+K : toutes les commandes · F1 : aide").into(),
        };
        (o.nom().to_string(), resume)
    }

    /// Colonne d'onglets en verre : logo, 9 onglets (Ctrl+1…9), outils et version en bas.
    fn colonne(&mut self, ui: &mut Ui, col: Rect, pal: &Colors) {
        dessin::verre(ui, pal, col, dessin::ARRONDI);
        let logo = Rect::from_min_size(pos2(col.left() + 16.0, col.top() + 16.0), vec2(30.0, 30.0));
        ui.painter().rect_filled(logo, CornerRadius::same(7), theme::hex(0x0F1B2D));
        for (k, c) in [0xF2A65Au32, 0x6FA8FF, 0x7FD49C].iter().enumerate() {
            let x = logo.left() + 8.0 + k as f32 * 7.0;
            ui.painter().vline(x, logo.top() + 7.0..=logo.bottom() - 7.0, Stroke::new(1.5, Color32::WHITE.gamma_multiply(0.3)));
            ui.painter().circle_filled(pos2(x, logo.top() + 11.0 + k as f32 * 4.0), 2.6, theme::hex(*c));
        }
        ui.painter().text(pos2(logo.right() + 10.0, logo.center().y), Align2::LEFT_CENTER, "Centre", dessin::fd(18.0), pal.text);
        let mut y = col.top() + 66.0;
        for (i, o) in Onglet::TOUS.into_iter().enumerate() {
            let r = Rect::from_min_size(pos2(col.left() + 8.0, y), vec2(col.width() - 16.0, 36.0));
            y += 38.0;
            let actif = self.r.onglet == o;
            let resp = ui.interact(r, Id::unique(("onglet", i)), Sense::click());
            if actif {
                ui.painter().rect_filled(r, CornerRadius::same(7), pal.accent);
            } else {
                anim::fond(ui, r, &resp, false, pal.hover_bg, pal.sel_bg, CornerRadius::same(7));
            }
            let c = if actif { pal.on_accent } else { pal.text };
            let ic = Rect::from_center_size(pos2(r.left() + 20.0, r.center().y), vec2(17.0, 17.0));
            match o.icone() {
                Some(i) => icons::paint(ui.painter(), ic, i, c),
                None if o == Onglet::Led => led_icone(ui.painter(), ic),
                None => crate::micro_icone(ui.painter(), ic, c, false),
            }
            ui.painter().text(pos2(r.left() + 40.0, r.center().y), Align2::LEFT_CENTER, o.nom(), if actif { dessin::fb(14.0) } else { dessin::f(14.0) }, c);
            ui.painter().text(pos2(r.right() - 10.0, r.center().y), Align2::RIGHT_CENTER, format!("{}", i + 1), dessin::f(11.0), if actif { c.gamma_multiply(0.75) } else { pal.muted });
            if resp.on_hover_text(format!("Ctrl+{}", i + 1)).clicked() {
                self.ouvrir_onglet(o);
            }
        }
        let bas = Rect::from_min_max(pos2(col.left() + 12.0, col.bottom() - 120.0), pos2(col.right() - 12.0, col.bottom() - 10.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(bas).layout(egui::Layout::bottom_up(egui::Align::Min)), |ui| {
            ui.label(egui::RichText::new(tr!(socle::i18n::txt::VERSIONS, app = "Centre", v = env!("CARGO_PKG_VERSION"), s = socle::VERSION)).size(11.0).color(pal.muted));
            ui.horizontal(|ui| {
                if icons::button(ui, if self.dark { Icon::Sun } else { Icon::Moon }, 28.0, Look::tool(pal), tr!("Thème clair / sombre")).clicked() {
                    let ctx = ui.ctx().clone();
                    self.theme(&ctx);
                }
                if icons::button(ui, Icon::Command, 28.0, Look::tool(pal), tr!("Palette de commandes (Ctrl+K)")).clicked() {
                    self.palette.open();
                }
                if icons::button(ui, Icon::Help, 28.0, Look::tool(pal), tr!("Aide (F1)")).clicked() {
                    self.aide = true;
                }
                if icons::button(ui, Icon::Power, 28.0, Look::tool(pal), tr!("Quitter le Centre (tout revient à la normale)")).clicked() {
                    self.out.quit = true;
                }
            });
            if let Some(m) = self.maj.clone() {
                if ui.button(tr!(socle::i18n::txt::MAJ_DISPO, v = m.tag)).on_hover_text(tr!(socle::i18n::txt::MAJ_INFOBULLE)).clicked() {
                    self.flush();
                    match UPDATER.install(&m, &|_| {}).and_then(|exe| socle::update::relaunch(&exe)) {
                        Ok(()) => self.out.quit = true,
                        Err(e) => avis::erreur(tr!(socle::i18n::txt::MAJ_IMPOSSIBLE, e = e)),
                    }
                }
            }
        });
    }

    fn contenu(&mut self, ui: &mut Ui, pal: &Colors) {
        let niveaux: Vec<String> = self.ecran.r.niveaux.iter().map(|n| n.nom.clone()).collect();
        let plans: Vec<String> = self.energie.plans().into_iter().map(|(_, n)| n).collect();
        let sorties: Vec<String> = self.son.sorties.iter().map(|s| son::model::nom_court(&s.nom).to_string()).collect();
        match self.r.onglet {
            Onglet::Accueil => self.accueil(ui, pal),
            Onglet::Ecran => self.ecran.ui(ui, pal),
            Onglet::Son => self.son.ui(ui, pal),
            Onglet::Micro => self.micro.ui(ui, pal),
            Onglet::Jeu => {
                dessin::section(ui, |ui| self.boutons_scenes(ui, pal, true));
                dessin::section(ui, |ui| {
                    socle::ui::section_header(ui, pal, tr!("HUD"));
                    self.hud.ui(ui, pal);
                });
                let modes = self.affichage.modes();
                let change = dessin::section(ui, |ui| {
                    socle::ui::section_header(ui, pal, tr!("FICHES PAR JEU"));
                    self.jeux.ui(ui, pal, &niveaux, &modes, &plans)
                });
                if change {
                    self.distribuer();
                }
            }
            Onglet::Affichage => self.affichage.ui(ui, pal),
            Onglet::Energie => {
                self.energie.ui(ui, pal);
                if self.presence.en_soiree() {
                    dessin::section(ui, |ui| {
                        if ui.button(tr!("Rituel du soir")).clicked() {
                            avis::info(self.rituel());
                        }
                    });
                }
                self.presence.ui(ui, pal);
            }
            Onglet::Led => self.led.ui(ui, pal, &niveaux),
            Onglet::Reglages => {
                self.reglages(ui, pal);
                dessin::section(ui, |ui| {
                    socle::ui::section_header(ui, pal, tr!("SCÈNES"));
                    self.scenes.ui(ui, pal, &niveaux, &sorties, &plans);
                });
            }
        }
    }

    fn boutons_scenes(&mut self, ui: &mut Ui, pal: &Colors, jeu_seul: bool) {
        let mut clic = None;
        ui.horizontal_wrapped(|ui| {
            for (i, s) in self.scenes.r.scenes.iter().enumerate() {
                if jeu_seul && s.id != "jeu" {
                    continue;
                }
                let actif = self.scenes.active == Some(i);
                let texte = if jeu_seul { tr!("Mode jeu").to_string() } else { tr!(&s.nom).to_string() };
                let b = egui::Button::new(egui::RichText::new(texte).size(15.0).color(if actif { pal.on_accent } else { pal.text })).fill(if actif { pal.accent } else { pal.soft });
                let mut r = ui.add_sized([150.0, 40.0], b);
                if s.id == "jeu" {
                    let k = self.r.raccourcis.iter().find(|(a, _)| *a == Act::ModeJeu).map(|(_, t)| socle::i18n::keys(t)).unwrap_or_default();
                    r = r.on_hover_text(tr!("Activer ou terminer ({k})", k = k));
                }
                if r.clicked() {
                    clic = Some(i);
                }
            }
        });
        if let Some(i) = self.scenes.active {
            ui.label(egui::RichText::new(tr!("Scène active : {s}. Un deuxième clic la termine et remet tout comme avant.", s = self.scenes.nom(i))).size(12.0).color(pal.live));
        }
        if let Some(i) = clic {
            let t = self.basculer_scene(i);
            avis::info(t);
        }
    }

    /// Raccourci réglé pour une action, à afficher (« Ctrl+Alt+M »).
    fn touche(&self, a: Act) -> String {
        self.r.raccourcis.iter().find(|(b, _)| *b == a).map(|(_, t)| socle::i18n::keys(t)).unwrap_or_default()
    }

    /// Accueil : ce qui sert le plus en haut et en grand (écran, son), puis scènes et bascules,
    /// puis le reste en colonnes étroites. Sections en aplat, filets fins ; un titre de section
    /// ouvre son onglet.
    fn accueil(&mut self, ui: &mut Ui, p: &Colors) {
        let mut t: Option<String> = None;
        let mut aller = None;

        colonnes(ui, &[0.54, 0.46], |i, ui| match i {
            0 => {
                entete(ui, p, tr!("Écran"), Onglet::Ecran, &self.touche(Act::EcranSuivant), &mut aller);
                let niveaux: Vec<String> = self.ecran.r.niveaux.iter().map(|n| ecran::panneau::nom_niveau(&n.nom).to_string()).collect();
                let items: Vec<(Option<Icon>, &str)> = niveaux.iter().map(|n| (None, n.as_str())).collect();
                let mut k = self.ecran.niveau_actuel().unwrap_or(usize::MAX);
                if socle::ui::segmented(ui, p, &mut k, &items) {
                    t = Some(self.ecran.niveau(k));
                }
                ui.add_space(10.0);
                let pos = self.ecran.position();
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(if pos > 100 { tr!("Rétroéclairage") } else { tr!("Luminosité (rétroéclairage au minimum)") }).color(p.muted));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(format!("{} %", if pos > 100 { pos - 100 } else { pos })).font(dessin::fd(22.0)).color(p.text));
                    });
                });
                let mut v = pos as f32;
                if dessin::curseur(ui, &mut v, 3.0..=200.0, ui.available_width()).on_hover_text(tr!("Luminosité, puis rétroéclairage ({k})", k = self.touche(Act::EcranPlus))).changed() && v.round() as u8 != pos {
                    self.ecran.regler_position(v.round() as u8);
                }
                ui.label(egui::RichText::new(self.ecran.resume()).size(12.5).color(p.muted));
            }
            _ => {
                entete(ui, p, tr!("Son"), Onglet::Son, &self.touche(Act::SortieSuivante), &mut aller);
                let (g, muet) = self.son.general();
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(tr!("Général")).color(p.muted));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let v = if muet { tr!("muet").to_string() } else { format!("{} %", (g * 100.0).round()) };
                        ui.label(egui::RichText::new(v).font(dessin::fd(22.0)).color(p.text));
                    });
                });
                let mut v = g * 100.0;
                if dessin::curseur(ui, &mut v, 0.0..=100.0, ui.available_width()).on_hover_text(tr!("Molette sur l'icône : volume général")).changed() {
                    self.son.regler_general(v / 100.0);
                }
                ui.add_space(4.0);
                let w = ui.available_width();
                for s in self.son.sorties.clone() {
                    let r = ui.add_sized([w, 30.0], egui::Button::selectable(s.defaut, son::model::nom_court(&s.nom)));
                    if r.on_hover_text(&s.nom).clicked() && !s.defaut {
                        t = Some(self.son.choisir_sortie(&s));
                    }
                }
                if self.son.sorties.is_empty() {
                    ui.label(egui::RichText::new(tr!("Aucune sortie audio active")).color(p.muted));
                } else if ui.small_button(tr!("Sortie suivante")).clicked() {
                    t = Some(self.son.sortie_suivante());
                }
            }
        });
        ui.add_space(14.0);
        dessin::filet(ui);
        ui.add_space(14.0);

        colonnes(ui, &[0.54, 0.46], |i, ui| match i {
            0 => {
                entete(ui, p, tr!("Scènes"), Onglet::Reglages, "", &mut aller);
                let mut clic = None;
                let n = self.scenes.r.scenes.len().max(1) as f32;
                let bw = ((ui.available_width() - 12.0 * (n - 1.0)) / n - 1.0).max(72.0);
                ui.horizontal_wrapped(|ui| {
                    for (i, s) in self.scenes.r.scenes.iter().enumerate() {
                        let on = self.scenes.active == Some(i);
                        let b = egui::Button::new(egui::RichText::new(tr!(&s.nom)).size(14.5).color(if on { p.on_accent } else { p.text })).fill(if on { p.accent } else { p.soft });
                        let k = match s.id.as_str() {
                            "jeu" => self.touche(Act::ModeJeu),
                            "ia" => self.touche(Act::ModeIa),
                            _ => String::new(),
                        };
                        let r = ui.add_sized([bw, 36.0], b);
                        let r = if k.is_empty() { r } else { r.on_hover_text(tr!("Activer ou terminer ({k})", k = k)) };
                        if r.clicked() {
                            clic = Some(i);
                        }
                    }
                });
                if let Some(i) = clic {
                    t = Some(self.basculer_scene(i));
                }
                ui.label(egui::RichText::new(tr!("Un deuxième clic termine la scène et remet tout comme avant.")).size(12.0).color(p.muted));
            }
            _ => {
                let jeu = self.scenes.trouver("jeu");
                let jeu_on = jeu.is_some() && self.scenes.active == jeu;
                let coupe = self.micro.est_coupe();
                let cafe = self.energie.anti_veille_active();
                let lignes = [
                    ("micro", tr!("Micro coupé"), self.touche(Act::Micro), coupe, theme::hex(0xE53B3B)),
                    ("jeu", tr!("Mode jeu"), self.touche(Act::ModeJeu), jeu_on, p.accent),
                    ("hud", tr!("HUD affiché"), self.touche(Act::Hud), self.hud.affiche(), p.accent),
                    ("cafe", tr!("Anti-veille"), String::new(), cafe, p.accent),
                ];
                for (cle, nom, k, on, couleur) in lignes {
                    ui.horizontal(|ui| {
                        ui.set_height(32.0);
                        ui.label(egui::RichText::new(nom).size(14.5).color(p.text));
                        ui.label(egui::RichText::new(k).size(12.0).color(p.muted));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if dessin::interrupteur(ui, on, couleur).clicked() {
                                t = Some(match cle {
                                    "micro" => self.micro.basculer(),
                                    "jeu" => jeu.map(|j| self.basculer_scene(j)).unwrap_or_default(),
                                    "hud" => self.hud.basculer(),
                                    _ if cafe => self.energie.arreter_anti_veille().unwrap_or_default(),
                                    _ => self.energie.anti_veille(None),
                                });
                            }
                        });
                    });
                }
            }
        });
        ui.add_space(14.0);
        dessin::filet(ui);
        ui.add_space(14.0);

        colonnes(ui, &[0.34, 0.36, 0.30], |i, ui| match i {
            0 => {
                entete(ui, p, tr!("Énergie"), Onglet::Energie, "", &mut aller);
                ui.label(egui::RichText::new(self.energie.plan_actif().unwrap_or_else(|| "—".into())).font(dessin::fb(17.0)).color(p.text));
                let veille = self.energie.veille();
                if !veille.is_empty() {
                    ui.label(egui::RichText::new(veille.join(" · ")).size(12.5).color(p.live));
                }
                ui.add_space(4.0);
                ui.label(egui::RichText::new(tr!("Veille dans")).size(12.5).color(p.muted));
                ui.horizontal(|ui| {
                    for m in [30u32, 60, 90] {
                        if ui.button(tr!("{n} min", n = m)).on_hover_text(tr!("Veille dans {n} min", n = m)).clicked() {
                            t = Some(self.energie.minuterie(m));
                        }
                    }
                });
            }
            1 => {
                entete(ui, p, tr!("LED"), Onglet::Led, &self.touche(Act::Led), &mut aller);
                ui.add(egui::Label::new(egui::RichText::new(self.led.resume()).size(12.5).color(p.muted)).wrap());
                ui.add_space(4.0);
                let actuelle = match &self.led.r.normal {
                    Some(led::Effet::Couleur(c)) => Some(*c),
                    _ => None,
                };
                ui.horizontal(|ui| {
                    for c in [[255, 255, 255], [255, 64, 32], [255, 150, 30], [250, 210, 40], [40, 220, 110], [30, 200, 230], [50, 90, 255], [160, 70, 255]] {
                        let (r, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
                        ui.painter().circle(r.center(), 9.0, Color32::from_rgb(c[0], c[1], c[2]), Stroke::new(1.0, p.border));
                        if actuelle == Some(c) {
                            ui.painter().circle_stroke(r.center(), 11.5, Stroke::new(1.5, p.text));
                        }
                        if resp.on_hover_text(tr!("Cette couleur partout")).clicked() {
                            t = Some(self.led.couleur_partout(c));
                        }
                    }
                });
                let allume = self.led.allumees();
                if ui.add(egui::Button::selectable(!allume, if allume { tr!("Tout éteindre") } else { tr!("Rallumer") })).on_hover_text(tr!("Ctrl+Alt+L, jusqu'au prochain niveau de l'écran")).clicked() {
                    t = Some(self.led.basculer());
                }
            }
            _ => {
                entete(ui, p, tr!("Affichage"), Onglet::Affichage, "", &mut aller);
                let resume = self.affichage.resume();
                ui.label(egui::RichText::new(if resume.is_empty() { "—".to_string() } else { resume }).font(dessin::fb(15.0)).color(p.text));
                if self.affichage.change() && ui.small_button(tr!("Rétablir")).clicked() {
                    t = self.affichage.retablir();
                }
                ui.add_space(8.0);
                entete(ui, p, tr!("Jeu en cours"), Onglet::Jeu, "", &mut aller);
                let dernier = self.jeux.dernier.clone();
                let (nom, detail) = match self.jeux.fiche(&dernier) {
                    Some(f) => (dernier.clone(), resume_fiche(f)),
                    None if dernier.is_empty() => (tr!("Aucun").to_string(), tr!("Fiches par jeu : {n}", n = self.jeux.r.fiches.len())),
                    None => (dernier.clone(), tr!("pas de fiche pour cette appli").to_string()),
                };
                ui.label(egui::RichText::new(nom).font(dessin::fb(15.0)).color(p.text));
                ui.add(egui::Label::new(egui::RichText::new(detail).size(12.5).color(p.muted)).wrap());
            }
        });

        if let Some(t) = t.filter(|t| !t.is_empty()) {
            avis::info(t);
        }
        if let Some(o) = aller {
            self.ouvrir_onglet(o);
        }
    }

    fn reglages(&mut self, ui: &mut Ui, pal: &Colors) {
        dessin::section(ui, |ui| {
            socle::ui::section_header(ui, pal, tr!("GÉNÉRAL"));
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(tr!(socle::i18n::txt::LANGUE)).color(pal.muted));
                if socle::i18n::setting(ui, &mut self.r.langue) {
                    self.sale = true;
                    self.maj_tray();
                }
            });
            let mut d = self.r.demarrage_windows;
            if ui.checkbox(&mut d, tr!("Démarrer avec Windows")).changed() {
                self.r.demarrage_windows = d;
                self.sale = true;
                if !socle::testmode::enabled() {
                    tray::autostart(d);
                }
            }
        });
        dessin::section(ui, |ui| {
            socle::ui::section_header(ui, pal, tr!("APPARENCE"));
            if self.hab.reglages(ui) {
                self.r.apparence = self.hab.apparence.clone();
                self.sale = true;
            }
        });
        dessin::section(ui, |ui| {
            socle::ui::section_header(ui, pal, tr!("RACCOURCIS GLOBAUX"));
            ui.label(egui::RichText::new(tr!("Exemples : Ctrl+Alt+S, Ctrl+Maj+F5. Laisser vide pour désactiver.")).size(12.0).color(pal.muted));
            self.touches.resize(self.r.raccourcis.len(), String::new());
            let mut change = false;
            egui::Grid::new("raccourcis").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                for (i, (a, t)) in self.r.raccourcis.iter_mut().enumerate() {
                    ui.label(a.nom());
                    let r = ui.add(egui::TextEdit::singleline(&mut self.touches[i]).desired_width(160.0));
                    if r.lost_focus() && self.touches[i] != *t {
                        match raccourcis::parse(&self.touches[i]) {
                            Some(_) => {
                                *t = self.touches[i].trim().to_string();
                                change = true;
                            }
                            None => {
                                avis::erreur(tr!("Raccourci invalide : « {k} » (ex. Ctrl+Alt+S)", k = self.touches[i]));
                                self.touches[i] = t.clone();
                            }
                        }
                    }
                    ui.end_row();
                }
            });
            if change {
                self.sale = true;
                if !socle::testmode::enabled() {
                    self.enregistrer_raccourcis();
                }
            }
        });
    }
}

/// Colonnes de largeurs différentes (fractions), séparées par des filets verticaux fins.
fn colonnes(ui: &mut Ui, parts: &[f32], mut f: impl FnMut(usize, &mut Ui)) {
    let gap = 32.0;
    let haut = ui.cursor().min;
    let w = ui.available_width() - gap * (parts.len() - 1) as f32;
    let (mut x, mut bas) = (haut.x, haut.y);
    let mut filets = vec![];
    for (i, frac) in parts.iter().enumerate() {
        if i > 0 {
            filets.push(x - gap / 2.0);
        }
        let r = Rect::from_min_size(pos2(x, haut.y), vec2(w * frac, ui.available_height().max(10.0)));
        let rep = ui.scope_builder(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
            ui.set_width(r.width());
            f(i, ui)
        });
        bas = bas.max(rep.response.rect.bottom());
        x += w * frac + gap;
    }
    let trait_ = Stroke::new(1.0, dessin_pal(ui).border);
    for fx in filets {
        ui.painter().vline(fx, haut.y..=bas, trait_);
    }
    ui.advance_cursor_after_rect(Rect::from_min_max(haut, pos2(haut.x + ui.available_width(), bas)));
}

fn dessin_pal(ui: &Ui) -> Colors {
    theme::palette(ui.visuals().dark_mode)
}

/// Titre d'une section de l'accueil (un clic ouvre l'onglet), raccourci à droite.
fn entete(ui: &mut Ui, p: &Colors, titre: &str, o: Onglet, droite: &str, aller: &mut Option<Onglet>) {
    ui.horizontal(|ui| {
        let r = ui.add(egui::Label::new(egui::RichText::new(titre).font(dessin::fb(15.0)).color(p.text)).sense(Sense::click()));
        if r.on_hover_text(tr!("Ouvrir l'onglet")).clicked() {
            *aller = Some(o);
        }
        if !droite.is_empty() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(droite).size(12.0).color(p.muted));
            });
        }
    });
    ui.add_space(6.0);
}

/// « écran Soir · 1920 × 1080 · HUD toujours » : ce que change une fiche par jeu.
fn resume_fiche(f: &jeux::Fiche) -> String {
    let mut v = vec![];
    if f.ecran != ecran::model::Action::Garder {
        v.push(tr!("écran {n}", n = crate::scenes::action_nom(&f.ecran)));
    }
    for s in [&f.affichage, &f.energie] {
        if !s.is_empty() {
            v.push(s.clone());
        }
    }
    match f.hud {
        jeux::Hud::Toujours => v.push(tr!("HUD toujours").into()),
        jeux::Hud::Jamais => v.push(tr!("HUD jamais").into()),
        jeux::Hud::Auto => {}
    }
    if !f.led.is_empty() {
        v.push(tr!("LED {e}", e = f.led));
    }
    if v.is_empty() { tr!("fiche sans réglage").into() } else { tr!("fiche : {r}", r = v.join(" · ")) }
}

/// « 1 h 23 » ou « 45 min ».
fn duree(d: Duration) -> String {
    let m = d.as_secs() / 60;
    if m >= 60 { format!("{} h {:02}", m / 60, m % 60) } else { tr!("{n} min", n = m) }
}

/// Icône de l'onglet LED (absente du socle) : trois points rouge, vert, bleu.
fn led_icone(p: &egui::Painter, r: egui::Rect) {
    for (i, c) in [egui::Color32::from_rgb(229, 59, 59), egui::Color32::from_rgb(60, 190, 90), egui::Color32::from_rgb(60, 120, 240)].into_iter().enumerate() {
        let a = std::f32::consts::TAU * i as f32 / 3.0 - std::f32::consts::FRAC_PI_2;
        p.circle_filled(r.center() + vec2(a.cos(), a.sin()) * r.width() * 0.26, r.width() * 0.2, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        crate::essai::dossier("app");
        App::new(&egui::Context::default(), true)
    }

    #[test]
    fn scene_puis_retour() {
        let mut a = app();
        let jeu = a.scenes.trouver("jeu").unwrap();
        let film = a.scenes.trouver("film").unwrap();
        a.micro.couper(false);
        a.basculer_scene(jeu);
        assert_eq!(a.scenes.active, Some(jeu));
        assert_eq!(a.ecran.scene, Some(ecran::model::Action::Eclairer));
        // une autre scène remplace la première
        a.basculer_scene(film);
        assert_eq!(a.scenes.active, Some(film));
        assert_eq!(a.ecran.scene, Some(ecran::model::Action::Niveau("Soir".into())));
        // deuxième appui : fin, tout revient
        a.basculer_scene(film);
        assert_eq!((a.scenes.active, a.ecran.scene.clone()), (None, None));
    }

    #[test]
    fn urgence_termine_la_scene_sans_rallumer_un_micro_coupe_par_l_utilisateur() {
        let mut a = app();
        let jeu = a.scenes.trouver("jeu").unwrap();
        a.basculer_scene(jeu);
        a.urgence();
        assert_eq!((a.scenes.active, a.ecran.scene.clone()), (None, None));
        // micro coupé par le Centre : l'urgence le rétablit
        a.micro.couper(true);
        a.urgence();
        assert!(!a.micro.est_coupe());
    }

    #[test]
    fn led_scene_fiche_urgence_et_cli() {
        let mut a = app();
        let film = a.scenes.trouver("film").unwrap();
        a.scenes.r.scenes[film].led = "#102030".into();
        a.basculer_scene(film);
        assert_eq!(a.led.scene, Some(led::Effet::Couleur([16, 32, 48])));
        a.basculer_scene(film);
        assert_eq!(a.led.scene, None);
        // fiche par jeu : au premier plan seulement
        a.jeux.r.fiches = vec![jeux::Fiche { exe: "valorant".into(), led: "mode:Rainbow".into(), ..Default::default() }];
        a.premier_plan(1, r"C:\Riot\VALORANT.exe".into(), 0);
        assert_eq!(a.led.jeu, Some(led::Effet::Mode("Rainbow".into())));
        a.premier_plan(2, r"C:\x\notepad.exe".into(), 0);
        assert_eq!(a.led.jeu, None);
        // CLI puis urgence : l'état normal revient
        let s = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(a.args(&s(&["--led", "off"])).0, 0);
        assert!(!a.led.allumees());
        a.urgence();
        assert!(a.led.allumees());
        assert_eq!(a.args(&s(&["--led", "vert"])).0, 1);
        // une scène à LED passe devant un raccourci ; l'urgence tient après le tick suivant
        a.args(&s(&["--led", "off"]));
        a.basculer_scene(film);
        assert!(a.led.allumees(), "la scène prend la main");
        a.urgence();
        a.tick();
        assert_eq!(a.led.effectif().0, a.led.r.normal);
    }

    #[test]
    fn absent_ia_retour_et_rituel() {
        use presence::Action as P;
        let mut a = app();
        let ia = a.scenes.trouver("ia").unwrap();
        a.micro.couper(false);
        a.appliquer_presence(vec![P::Partir, P::IaDebut]);
        assert!(a.led.absent && a.micro.est_coupe());
        assert_eq!(a.scenes.active, Some(ia));
        assert_eq!(a.led.effectif().0, Some(led::Effet::Eteint), "scène IA : LED éteintes");
        assert!(a.energie.resume().contains("anti-veille"));
        // fin du calcul pendant l'absence : la scène s'arrête, le message attend le retour
        a.presence.ia_auto = true;
        a.appliquer_presence(vec![P::IaFin(Duration::from_secs(5000))]);
        assert_eq!(a.scenes.active, None);
        assert!(!a.energie.resume().contains("anti-veille"));
        a.appliquer_presence(vec![P::Revenir]);
        assert!(!a.led.absent && !a.micro.est_coupe() && a.calcul_fini.is_none());
        // rituel : scène Dodo (Grotte, LED éteintes), une seule fois
        let dodo = a.scenes.trouver("dodo").unwrap();
        a.rituel();
        assert_eq!(a.scenes.active, Some(dodo));
        assert_eq!(a.ecran.scene, Some(ecran::model::Action::Niveau("Grotte".into())));
        assert_eq!(a.led.effectif().0, Some(led::Effet::Eteint));
        a.rituel();
        assert_eq!(a.scenes.active, Some(dodo), "deuxième appel : la scène reste");
        assert_eq!(duree(Duration::from_secs(5000)), "1 h 23");
    }

    #[test]
    fn profils_de_mixeur_gardes() {
        let mut a = app();
        a.son.moteur.reglages.profils = vec![son::model::Profil { nom: "Soirée".into(), declencheur: String::new(), regles: vec![] }, son::model::Profil { nom: "Valo".into(), declencheur: "valorant".into(), regles: vec![] }];
        a.jeux.r.fiches = vec![jeux::Fiche { exe: "valorant".into(), son: "discord 80".into(), ..Default::default() }];
        a.distribuer();
        let noms: Vec<_> = a.son.moteur.reglages.profils.iter().map(|p| p.nom.as_str()).collect();
        assert_eq!(noms, ["Soirée", "Valo"]);
    }
}
