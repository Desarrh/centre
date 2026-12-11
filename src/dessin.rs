//! Habillage du Centre (socle v0.2.0), sobre : du verre seulement sur la colonne d'onglets et
//! sur le panneau de contenu ; dedans, des sections en aplat séparées par des filets fins.
//! L'app pose l'état de l'habillage dans la mémoire d'egui à chaque image ([`style`]).

use egui::{Color32, CornerRadius, FontId, Id, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use socle::theme::{self, Palette};
use std::ops::RangeInclusive;

/// Arrondi des deux surfaces de verre (net, sans effet « bulle »).
pub const ARRONDI: f32 = 12.0;

/// Ce que le dessin a besoin de savoir de l'habillage, pour l'image en cours.
#[derive(Clone, Copy, Default)]
pub struct Etat {
    pub image: bool,
    pub sombre: bool,
    pub pal: Option<Palette>,
}

fn id() -> Id {
    Id::unique("centre.habillage")
}

fn etat(ctx: &egui::Context) -> Etat {
    ctx.data(|d| d.get_temp::<Etat>(id())).unwrap_or_default()
}

fn pal(ui: &Ui) -> Palette {
    etat(ui.ctx()).pal.unwrap_or_else(|| theme::palette(ui.visuals().dark_mode))
}

pub fn f(t: f32) -> FontId {
    FontId::proportional(t)
}
/// Titres de section et valeurs clés : la famille « affiche » (Segoe UI Black, déjà chargée
/// pour les titres), plutôt que Segoe UI Bold (+1 Mo de RAM).
pub fn fb(t: f32) -> FontId {
    FontId::new(t, theme::display())
}
pub fn fd(t: f32) -> FontId {
    FontId::new(t, theme::display())
}

/// Surface de verre (zone déclarée, rognée au défilement, liseré fin) ; sans image : aplat.
pub fn verre(ui: &Ui, p: &Palette, r: Rect, rayon: f32) {
    let e = etat(ui.ctx());
    if e.image {
        let z = r.intersect(ui.clip_rect());
        if z.is_positive() {
            socle::theme::verre(ui.ctx(), z, rayon);
        }
        let reflet = if e.sombre { Color32::WHITE.gamma_multiply(0.12) } else { Color32::WHITE.gamma_multiply(0.6) };
        ui.painter().rect_stroke(r, CornerRadius::same(rayon as u8), Stroke::new(1.0, reflet), StrokeKind::Inside);
    } else {
        ui.painter().rect(r, CornerRadius::same(rayon as u8), p.surface, Stroke::new(1.0, p.border), StrokeKind::Inside);
    }
}

/// Filet horizontal fin sur toute la largeur.
pub fn filet(ui: &mut Ui) {
    let y = ui.cursor().min.y;
    ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, pal(ui).border));
    ui.add_space(1.0);
}

/// Une section d'onglet : un filet fin la sépare de la précédente, pas de carte.
pub fn section<R>(ui: &mut Ui, contenu: impl FnOnce(&mut Ui) -> R) -> R {
    if ui.min_rect().height() > 2.0 {
        ui.add_space(14.0);
        filet(ui);
        ui.add_space(14.0);
    }
    contenu(ui)
}

/// Curseur horizontal : rail fin, remplissage d'accent, bouton blanc net (sans halo).
/// Clic ou glissé ; flèches au clavier quand il a le focus. `changed()` si la valeur a bougé.
pub fn curseur(ui: &mut Ui, v: &mut f32, plage: RangeInclusive<f32>, largeur: f32) -> egui::Response {
    let p = pal(ui);
    let (r, mut resp) = ui.allocate_exact_size(vec2(largeur, 24.0), Sense::click_and_drag());
    let (a, b) = (*plage.start(), *plage.end());
    let rail = Rect::from_center_size(r.center(), vec2(r.width() - 16.0, 6.0));
    let avant = *v;
    if let Some(pos) = resp.interact_pointer_pos() {
        *v = a + ((pos.x - rail.left()) / rail.width()).clamp(0.0, 1.0) * (b - a);
    }
    if resp.has_focus() {
        let d = ui.input(|i| i.num_presses(egui::Key::ArrowRight) as f32 - i.num_presses(egui::Key::ArrowLeft) as f32);
        if d != 0.0 {
            *v = (*v + d * (b - a) / 100.0).clamp(a, b);
        }
    }
    if *v != avant {
        resp.mark_changed();
    }
    let t = ((*v - a) / (b - a)).clamp(0.0, 1.0);
    ui.painter().rect_filled(rail, CornerRadius::same(3), p.soft);
    let plein = Rect::from_min_max(rail.min, pos2(rail.left() + rail.width() * t, rail.bottom()));
    ui.painter().rect_filled(plein, CornerRadius::same(3), p.accent);
    let c = pos2(plein.right(), rail.center().y);
    let actif = resp.hovered() || resp.dragged() || resp.has_focus();
    ui.painter().circle(c, if actif { 9.0 } else { 8.0 }, Color32::WHITE, Stroke::new(1.0, Color32::BLACK.gamma_multiply(0.25)));
    if resp.has_focus() {
        ui.painter().circle_stroke(c, 11.0, Stroke::new(1.5, p.accent));
    }
    resp
}

/// Interrupteur plat (40 × 22) ; `couleur` quand il est allumé.
pub fn interrupteur(ui: &mut Ui, on: bool, couleur: Color32) -> egui::Response {
    let p = pal(ui);
    let (r, resp) = ui.allocate_exact_size(vec2(40.0, 22.0), Sense::click());
    let t = socle::theme::anim::t(ui.ctx(), resp.id.with("on"), on);
    ui.painter().rect(r, CornerRadius::same(11), theme::blend(p.soft, couleur, t), Stroke::new(1.0, if on { Color32::TRANSPARENT } else { p.border }), StrokeKind::Inside);
    let c = pos2(r.left() + 11.0 + t * 18.0, r.center().y);
    ui.painter().circle_filled(c, 8.0, if on { Color32::WHITE } else { p.muted });
    resp
}

/// Pose l'état de l'image en cours, et des contrôles un peu plus grands (après chaque thème).
pub fn style(ctx: &egui::Context, p: &Palette, image: bool, sombre: bool) {
    ctx.data_mut(|d| d.insert_temp(id(), Etat { image, sombre, pal: Some(*p) }));
    if ctx.style_of(ctx.theme()).spacing.interact_size.y == 28.0 {
        return;
    }
    ctx.all_styles_mut(|s| {
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.interact_size.y = 28.0;
    });
}
