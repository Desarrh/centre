//! HUD : overlay en jeu sans injection. Fenêtre séparée, toujours au-dessus, transparente à la
//! souris et sans focus, dessinée en GDI deux fois par seconde.
#![windows_subsystem = "windows"]

mod capteurs;
mod etw;
mod images;
mod jeux;
mod ping;
mod reglages;

use reglages::{APP, Coin, Reglages};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::{Instant, SystemTime};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_CLI: u32 = WM_APP + 1;
const WM_ICONE: u32 = WM_APP + 2;
const TICK_MS: u32 = 500;
const MARGE: i32 = 12;

// Couleurs GDI (0x00BBGGRR), palette sombre « bleu nuit » du socle.
const FOND: u32 = 0x2D1B0F;
const TEXTE: u32 = 0xF4ECE7;
const ACCENT: u32 = 0xFFA86F;
const ATTENU: u32 = 0xA89A8A;
const ROUGE: u32 = 0x3B3BE5;

static CTRL: AtomicIsize = AtomicIsize::new(0);
/// Le HUD est visible et affiche le ping : le thread de ping ne travaille que dans ce cas.
static PING_ACTIF: AtomicBool = AtomicBool::new(false);

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Options de test (règle §0) : `--test-hors-ecran`, `--pid <n>` (cible forcée au lieu du
/// premier plan), `--journal <fichier>` (une ligne JSON par rafraîchissement), `--duree <s>`.
#[derive(Default)]
struct Test {
    actif: bool,
    pid: Option<u32>,
    journal: Option<std::path::PathBuf>,
    duree: Option<f32>,
    capture: Option<std::path::PathBuf>,
}

struct App {
    overlay: HWND,
    r: Reglages,
    r_mtime: Option<SystemTime>,
    dossiers: Vec<String>,
    capteurs: capteurs::Capteurs,
    /// Forçage manuel (raccourci, CLI) : valable tant que le même processus est au premier plan.
    force: Option<bool>,
    force_pid: u32,
    visible: bool,
    cible: Option<jeux::Premier>,
    lignes: Vec<(String, String, u32)>,
    police: HFONT,
    taille: (i32, i32),
    test: Test,
    debut: Instant,
    raccourci: bool,
}

thread_local! {
    static APPLI: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn avec<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APPLI.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    socle::crash::install(APP, env!("CARGO_PKG_VERSION"));
    let test = lire_test(&args);
    if test.actif {
        socle::testmode::low_priority();
    }
    let cli: Vec<String> = args.iter().filter(|a| matches!(a.as_str(), "--basculer" | "--afficher" | "--masquer" | "--quitter")).cloned().collect();
    // Les tests ont leur propre instance : ils ne parlent jamais au HUD de l'utilisateur.
    let instance = if test.actif {
        None
    } else {
        match socle::instance::start(APP, &cli) {
            socle::instance::Start::Forwarded => return,
            socle::instance::Start::Primary(i) => Some(i),
            socle::instance::Start::Alone => None,
        }
    };
    if cli.iter().any(|a| a == "--quitter") {
        return;
    }
    unsafe { windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };

    let r: Reglages = socle::settings::load(APP);
    if r.demarrage_windows && !test.actif && !exe_de_dev() {
        let _ = reglages::appliquer_demarrage(true);
    }
    ping::regler_hote(&r.hote_ping);
    etw::demarrer();
    ping::demarrer(|| PING_ACTIF.load(Ordering::Relaxed));

    let (ctrl, overlay) = unsafe { creer_fenetres(test.actif) };
    CTRL.store(ctrl as isize, Ordering::Relaxed);
    if let Some(i) = instance {
        i.listen(|a| {
            let code = match a.first().map(String::as_str) {
                Some("--basculer") => 1,
                Some("--masquer") => 3,
                Some("--quitter") => 4,
                _ => 2,
            };
            unsafe { PostMessageW(CTRL.load(Ordering::Relaxed) as HWND, WM_CLI, code, 0) };
        });
    }
    let raccourci = !test.actif && unsafe { RegisterHotKey(ctrl, 1, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, 'H' as u32) } != 0;
    let mut app = App {
        overlay,
        r_mtime: mtime(),
        dossiers: jeux::bibliotheque(),
        capteurs: capteurs::Capteurs::new(),
        force: None,
        force_pid: 0,
        visible: false,
        cible: None,
        lignes: Vec::new(),
        police: std::ptr::null_mut(),
        taille: (0, 0),
        test,
        debut: Instant::now(),
        raccourci,
        r,
    };
    app.police = police(app.r.taille);
    if cli.iter().any(|a| a == "--basculer" || a == "--afficher") {
        app.force = Some(true);
        app.force_pid = jeux::premier_plan().map(|p| p.pid).unwrap_or(0);
    }
    let icone = !app.test.actif;
    APPLI.with(|a| *a.borrow_mut() = Some(app));
    if icone {
        unsafe { icone_notif(ctrl, NIM_ADD) };
    }
    unsafe {
        SetTimer(ctrl, 1, TICK_MS, None);
        tick();
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        if icone {
            icone_notif(ctrl, NIM_DELETE);
        }
    }
    etw::arreter();
}

fn lire_test(args: &[String]) -> Test {
    let val = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    Test {
        actif: socle::testmode::enabled(),
        pid: val("--pid").and_then(|v| v.parse().ok()),
        journal: val("--journal").map(Into::into),
        duree: val("--duree").and_then(|v| v.parse().ok()),
        capture: val("--capture").map(Into::into),
    }
}

/// Exe lancé depuis `target\` : pas d'écriture du démarrage avec Windows.
fn exe_de_dev() -> bool {
    std::env::current_exe().map(|p| p.to_string_lossy().to_lowercase().contains("\\target\\")).unwrap_or(true)
}

fn mtime() -> Option<SystemTime> {
    std::fs::metadata(socle::settings::path(APP)).and_then(|m| m.modified()).ok()
}

fn police(taille: i32) -> HFONT {
    let nom = w("Consolas");
    unsafe { CreateFontW(-taille, 0, 0, 0, FW_BOLD as i32, 0, 0, 0, DEFAULT_CHARSET as u32, OUT_DEFAULT_PRECIS as u32, CLIP_DEFAULT_PRECIS as u32, CLEARTYPE_QUALITY as u32, (FF_MODERN as u32) | (FIXED_PITCH as u32), nom.as_ptr()) }
}

unsafe fn creer_fenetres(test: bool) -> (HWND, HWND) {
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let icone = LoadIconW(inst, 1 as _);
        let c1 = w("HUD-ctrl");
        let c2 = w("HUD-overlay");
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.hInstance = inst;
        wc.hIcon = icone;
        wc.lpfnWndProc = Some(proc_ctrl);
        wc.lpszClassName = c1.as_ptr();
        RegisterClassW(&wc);
        wc.lpfnWndProc = Some(proc_overlay);
        wc.lpszClassName = c2.as_ptr();
        wc.hCursor = std::ptr::null_mut();
        RegisterClassW(&wc);
        let titre = w("HUD");
        // Fenêtre de contrôle jamais affichée : icône de notification, raccourci, minuterie.
        let ctrl = CreateWindowExW(WS_EX_TOOLWINDOW, c1.as_ptr(), titre.as_ptr(), WS_POPUP, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
        let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | if test { 0 } else { WS_EX_TOPMOST };
        let ov = CreateWindowExW(ex, c2.as_ptr(), titre.as_ptr(), WS_POPUP, 0, 0, 10, 10, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
        if test {
            // Règle §0 : opacité 0, au fond de la pile, jamais au premier plan.
            socle::testmode::hide(ov as isize);
            ShowWindow(ov, SW_HIDE);
        }
        (ctrl, ov)
    }
}

unsafe fn icone_notif(ctrl: HWND, op: u32) {
    unsafe {
        let mut n: NOTIFYICONDATAW = std::mem::zeroed();
        n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        n.hWnd = ctrl;
        n.uID = 1;
        n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        n.uCallbackMessage = WM_ICONE;
        n.hIcon = LoadIconW(GetModuleHandleW(std::ptr::null()), 1 as _);
        let tip = w("HUD : Ctrl+Maj+H pour afficher ou masquer");
        n.szTip[..tip.len()].copy_from_slice(&tip);
        Shell_NotifyIconW(op, &n);
    }
}

// --- rafraîchissement -------------------------------------------------------------------------

fn fmt1(v: f64) -> String {
    format!("{v:.1}").replace('.', ",")
}

fn go(o: u64) -> String {
    fmt1(o as f64 / (1u64 << 30) as f64)
}

fn tick() {
    let fin = avec(|a| {
        // Réglages modifiés à la main (bloc-notes) : rechargés à chaud.
        let m = mtime();
        if m != a.r_mtime {
            a.r_mtime = m;
            a.r = socle::settings::load(APP);
            a.police = remplacer_police(a.police, a.r.taille);
            ping::regler_hote(&a.r.hote_ping);
        }
        let premier = match a.test.pid {
            Some(pid) => Some(jeux::Premier { hwnd: 0, pid, exe: jeux::chemin_exe(pid).unwrap_or_default(), plein_ecran: true }),
            None => jeux::premier_plan(),
        };
        let pid = premier.as_ref().map(|p| p.pid).unwrap_or(0);
        if a.force.is_some() && pid != a.force_pid {
            a.force = None;
        }
        let auto = a.test.pid.is_some() || premier.as_ref().is_some_and(|p| jeux::est_jeu(p, &a.dossiers, &a.r.jeux, &a.r.exclus, a.r.plein_ecran));
        a.visible = a.force.unwrap_or(auto) && !jeux::plein_ecran_exclusif();
        a.cible = premier;
        PING_ACTIF.store(a.visible && a.r.elements.ping, Ordering::Relaxed);
        if a.visible {
            mesurer(a);
            unsafe { placer(a) };
        } else {
            unsafe { ShowWindow(a.overlay, SW_HIDE) };
        }
        if let Some(j) = &a.test.journal {
            journal(a, j);
        }
        if a.visible && a.debut.elapsed().as_secs_f32() > 2.0 && let Some(c) = a.test.capture.take() {
            capturer(a.overlay, &c);
        }
        a.test.duree.is_some_and(|d| a.debut.elapsed().as_secs_f32() >= d)
    });
    if fin == Some(true) {
        unsafe { PostQuitMessage(0) };
    }
}

fn remplacer_police(ancienne: HFONT, taille: i32) -> HFONT {
    unsafe { DeleteObject(ancienne) };
    police(taille)
}

fn mesurer(a: &mut App) {
    let e = a.r.elements.clone();
    let mut l: Vec<(String, String, u32)> = Vec::new();
    let pid = a.cible.as_ref().map(|c| c.pid).unwrap_or(0);
    if e.images || e.temps_image {
        let im = etw::images(pid);
        match (etw::etat(), im) {
            (_, Some(i)) => {
                if e.images {
                    let v = if e.temps_image { format!("{:.0}  {} ms", i.fps, fmt1(i.ms as f64)) } else { format!("{:.0}", i.fps) };
                    l.push(("IPS".into(), v, TEXTE));
                }
                if e.temps_image {
                    l.push(("1 %".into(), format!("{:.0}", i.bas1), TEXTE));
                }
            }
            (etw::Etat::Refuse, _) => l.push(("IPS".into(), "— (droits ETW)".into(), ATTENU)),
            (etw::Etat::Erreur(c), _) => l.push(("IPS".into(), format!("— (ETW {c})"), ATTENU)),
            _ => l.push(("IPS".into(), "—".into(), ATTENU)),
        }
    }
    if e.gpu {
        let g = a.capteurs.gpu();
        let mut v = g.charge.map(|c| format!("{c:.0} %")).unwrap_or_else(|| "—".into());
        if let Some(t) = g.temp {
            v += &format!("  {t:.0} °C");
        }
        if let Some((u, t)) = g.vram {
            v += &if t > 0 { format!("  {}/{:.0} Go", go(u), t as f64 / (1u64 << 30) as f64) } else { format!("  {} Go", go(u)) };
        }
        let chaud = g.temp.is_some_and(|t| t >= 83.0);
        l.push(("GPU".into(), v, if chaud { ROUGE } else { TEXTE }));
    }
    if e.cpu {
        l.push(("CPU".into(), format!("{:.0} %", a.capteurs.cpu()), TEXTE));
    }
    if e.ram {
        let (u, t) = capteurs::ram();
        l.push(("RAM".into(), format!("{}/{:.0} Go", go(u), t as f64 / (1u64 << 30) as f64), TEXTE));
    }
    if e.ping {
        let v = match ping::dernier() {
            Some(ms) => format!("{ms} ms ({})", a.r.hote_ping),
            None => format!("— ({})", a.r.hote_ping),
        };
        l.push(("PING".into(), v, TEXTE));
    }
    if e.heure {
        let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = unsafe { std::mem::zeroed() };
        unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
        l.push((String::new(), format!("{:02}:{:02}", t.wHour, t.wMinute), TEXTE));
    }
    a.lignes = l;
}

fn journal(a: &App, chemin: &std::path::Path) {
    use std::io::Write;
    let im = a.cible.as_ref().and_then(|c| etw::images(c.pid));
    let v = serde_json::json!({
        "t": a.debut.elapsed().as_secs_f32(),
        "visible": a.visible,
        "etw": format!("{:?}", etw::etat()),
        "gpu_source": a.capteurs.source_gpu(),
        "fps": im.map(|i| i.fps), "ms": im.map(|i| i.ms), "bas1": im.map(|i| i.bas1),
        "lignes": a.lignes.iter().map(|(k, v, _)| format!("{k} {v}")).collect::<Vec<_>>(),
    });
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(chemin) {
        let _ = writeln!(f, "{v}");
    }
}

/// Taille, position (coin de l'écran du jeu), opacité, puis redessin.
unsafe fn placer(a: &mut App) {
    unsafe {
        let dc = GetDC(a.overlay);
        let vieille = SelectObject(dc, a.police);
        let mut tm: TEXTMETRICW = std::mem::zeroed();
        GetTextMetricsW(dc, &mut tm);
        let larg = |s: &str| {
            let v: Vec<u16> = s.encode_utf16().collect();
            let mut sz = SIZE { cx: 0, cy: 0 };
            GetTextExtentPoint32W(dc, v.as_ptr(), v.len() as i32, &mut sz);
            sz.cx
        };
        let c1 = a.lignes.iter().map(|(k, _, _)| larg(k)).max().unwrap_or(0);
        let c2 = a.lignes.iter().map(|(_, v, _)| larg(v)).max().unwrap_or(0);
        SelectObject(dc, vieille);
        ReleaseDC(a.overlay, dc);
        let pad = tm.tmHeight / 2;
        let gout = if c1 > 0 { tm.tmAveCharWidth * 2 } else { 0 };
        let (lw, lh) = (pad * 2 + c1 + gout + c2, pad * 2 + tm.tmHeight * a.lignes.len() as i32);
        let mon = {
            let h = a.cible.as_ref().map(|c| c.hwnd as HWND).filter(|h| !h.is_null()).unwrap_or(a.overlay);
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY), &mut mi);
            mi.rcMonitor
        };
        let x = match a.r.coin {
            Coin::HautGauche | Coin::BasGauche => mon.left + MARGE,
            _ => mon.right - MARGE - lw,
        };
        let y = match a.r.coin {
            Coin::HautGauche | Coin::HautDroite => mon.top + MARGE,
            _ => mon.bottom - MARGE - lh,
        };
        if (lw, lh) != a.taille {
            a.taille = (lw, lh);
            SetWindowRgn(a.overlay, CreateRoundRectRgn(0, 0, lw + 1, lh + 1, 10, 10), 1);
        }
        if a.test.actif {
            SetWindowPos(a.overlay, HWND_BOTTOM, x, y, lw, lh, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        } else {
            SetLayeredWindowAttributes(a.overlay, 0, (a.r.opacite.clamp(0.2, 1.0) * 255.0) as u8, LWA_ALPHA);
            // Remis au-dessus à chaque fois : certains jeux se placent eux aussi « toujours au-dessus ».
            SetWindowPos(a.overlay, HWND_TOPMOST, x, y, lw, lh, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
        InvalidateRect(a.overlay, std::ptr::null(), 0);
    }
}

unsafe fn dessiner(a: &App, hwnd: HWND) {
    unsafe {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(hwnd, &mut ps);
        let (lw, lh) = a.taille;
        // Double tampon : pas de scintillement.
        let mem = CreateCompatibleDC(dc);
        let bmp = CreateCompatibleBitmap(dc, lw.max(1), lh.max(1));
        let old_bmp = SelectObject(mem, bmp);
        let fond = CreateSolidBrush(FOND);
        let r = RECT { left: 0, top: 0, right: lw, bottom: lh };
        FillRect(mem, &r, fond);
        DeleteObject(fond);
        let old_f = SelectObject(mem, a.police);
        SetBkMode(mem, TRANSPARENT as i32);
        let mut tm: TEXTMETRICW = std::mem::zeroed();
        GetTextMetricsW(mem, &mut tm);
        let pad = tm.tmHeight / 2;
        let larg = |s: &str| {
            let v: Vec<u16> = s.encode_utf16().collect();
            let mut sz = SIZE { cx: 0, cy: 0 };
            GetTextExtentPoint32W(mem, v.as_ptr(), v.len() as i32, &mut sz);
            sz.cx
        };
        let c1 = a.lignes.iter().map(|(k, _, _)| larg(k)).max().unwrap_or(0);
        let gout = if c1 > 0 { tm.tmAveCharWidth * 2 } else { 0 };
        for (i, (k, v, coul)) in a.lignes.iter().enumerate() {
            let y = pad + i as i32 * tm.tmHeight;
            let kw: Vec<u16> = k.encode_utf16().collect();
            let vw: Vec<u16> = v.encode_utf16().collect();
            SetTextColor(mem, ACCENT);
            TextOutW(mem, pad, y, kw.as_ptr(), kw.len() as i32);
            SetTextColor(mem, *coul);
            TextOutW(mem, pad + c1 + gout, y, vw.as_ptr(), vw.len() as i32);
        }
        BitBlt(dc, 0, 0, lw, lh, mem, 0, 0, SRCCOPY);
        SelectObject(mem, old_f);
        SelectObject(mem, old_bmp);
        DeleteObject(bmp);
        DeleteDC(mem);
        EndPaint(hwnd, &ps);
    }
}

// --- commandes --------------------------------------------------------------------------------

fn basculer(code: usize) {
    avec(|a| {
        let voulu = match code {
            1 => !a.visible,
            2 => true,
            _ => false,
        };
        a.force = Some(voulu);
        a.force_pid = a.cible.as_ref().map(|c| c.pid).unwrap_or(0);
    });
    tick();
}

const ID_BASCULER: usize = 100;
const ID_COIN: usize = 110;
const ID_TAILLE: usize = 120;
const ID_OPACITE: usize = 130;
const ID_ELEM: usize = 140;
const ID_PLEIN_ECRAN: usize = 150;
const ID_DEMARRAGE: usize = 151;
const ID_REGLAGES: usize = 160;
const ID_QUITTER: usize = 199;
const TAILLES: [(i32, &str); 3] = [(13, "Petite"), (16, "Moyenne"), (22, "Grande")];
const OPACITES: [f32; 4] = [0.4, 0.6, 0.85, 1.0];
const COINS: [(Coin, &str); 4] = [(Coin::HautGauche, "En haut à gauche"), (Coin::HautDroite, "En haut à droite"), (Coin::BasGauche, "En bas à gauche"), (Coin::BasDroite, "En bas à droite")];
const ELEMS: [&str; 7] = ["Images par seconde", "Temps d'image et 1 % bas", "GPU", "CPU", "RAM", "Ping", "Heure"];

fn elem(e: &mut reglages::Elements, i: usize) -> &mut bool {
    match i {
        0 => &mut e.images,
        1 => &mut e.temps_image,
        2 => &mut e.gpu,
        3 => &mut e.cpu,
        4 => &mut e.ram,
        5 => &mut e.ping,
        _ => &mut e.heure,
    }
}

unsafe fn menu(ctrl: HWND) {
    let Some((r, visible, info, raccourci)) = avec(|a| {
        let etw = match etw::etat() {
            etw::Etat::Actif => "actif".to_string(),
            etw::Etat::Demarrage => "démarrage".to_string(),
            etw::Etat::Refuse => "refusé (droits admin ou groupe « Utilisateurs du journal de performances »)".to_string(),
            etw::Etat::Erreur(c) => format!("erreur {c}"),
        };
        (a.r.clone(), a.visible, format!("HUD {} · images : ETW {etw} · GPU : {}", env!("CARGO_PKG_VERSION"), a.capteurs.source_gpu()), a.raccourci)
    }) else {
        return;
    };
    unsafe {
        let m = CreatePopupMenu();
        let add = |m: HMENU, id: usize, txt: &str, coche: bool| {
            let t = w(txt);
            AppendMenuW(m, MF_STRING | if coche { MF_CHECKED } else { 0 }, id, t.as_ptr());
        };
        let t = w(&info);
        AppendMenuW(m, MF_STRING | MF_GRAYED, 0, t.as_ptr());
        AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
        add(m, ID_BASCULER, if raccourci { "Afficher\tCtrl+Maj+H" } else { "Afficher (Ctrl+Maj+H déjà pris)" }, visible);
        let sous = |titre: &str, f: &dyn Fn(HMENU)| {
            let s = CreatePopupMenu();
            f(s);
            let t = w(titre);
            AppendMenuW(m, MF_POPUP, s as usize, t.as_ptr());
        };
        sous("Coin", &|s| COINS.iter().enumerate().for_each(|(i, (c, n))| add(s, ID_COIN + i, n, *c == r.coin)));
        sous("Taille", &|s| TAILLES.iter().enumerate().for_each(|(i, (t, n))| add(s, ID_TAILLE + i, n, *t == r.taille)));
        sous("Opacité", &|s| OPACITES.iter().enumerate().for_each(|(i, o)| add(s, ID_OPACITE + i, &format!("{:.0} %", o * 100.0), (o - r.opacite).abs() < 0.01)));
        sous("Éléments", &|s| {
            let mut e = r.elements.clone();
            ELEMS.iter().enumerate().for_each(|(i, n)| add(s, ID_ELEM + i, n, *elem(&mut e, i)));
        });
        add(m, ID_PLEIN_ECRAN, "Aussi sur tout exe en plein écran fenêtré", r.plein_ecran);
        add(m, ID_DEMARRAGE, "Démarrer avec Windows", r.demarrage_windows);
        add(m, ID_REGLAGES, "Modifier les réglages (hôte du ping, jeux, exclusions)…", false);
        AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
        add(m, ID_QUITTER, "Quitter", false);
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        // Nécessaire pour que le menu se ferme quand on clique ailleurs (clic de l'utilisateur).
        SetForegroundWindow(ctrl);
        let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, ctrl, std::ptr::null()) as usize;
        DestroyMenu(m);
        commande(id);
    }
}

fn commande(id: usize) {
    match id {
        0 => return,
        ID_BASCULER => return basculer(1),
        ID_QUITTER => return unsafe { PostQuitMessage(0) },
        ID_REGLAGES => {
            let p = socle::settings::path(APP);
            if !p.exists() {
                avec(|a| socle::settings::save(APP, &a.r));
            }
            let (op, f) = (w("open"), w(&p.to_string_lossy()));
            unsafe { ShellExecuteW(std::ptr::null_mut(), op.as_ptr(), w("notepad.exe").as_ptr(), f.as_ptr(), std::ptr::null(), SW_SHOWNORMAL) };
            return;
        }
        _ => {}
    }
    avec(|a| {
        let r = &mut a.r;
        match id {
            i if (ID_COIN..ID_COIN + 4).contains(&i) => r.coin = COINS[i - ID_COIN].0,
            i if (ID_TAILLE..ID_TAILLE + 3).contains(&i) => {
                r.taille = TAILLES[i - ID_TAILLE].0;
                a.police = remplacer_police(a.police, r.taille);
            }
            i if (ID_OPACITE..ID_OPACITE + 4).contains(&i) => r.opacite = OPACITES[i - ID_OPACITE],
            i if (ID_ELEM..ID_ELEM + 7).contains(&i) => {
                let b = elem(&mut r.elements, i - ID_ELEM);
                *b = !*b;
            }
            ID_PLEIN_ECRAN => r.plein_ecran = !r.plein_ecran,
            ID_DEMARRAGE => {
                r.demarrage_windows = !r.demarrage_windows;
                let _ = reglages::appliquer_demarrage(r.demarrage_windows);
            }
            _ => {}
        }
        let _ = socle::settings::save(APP, &a.r);
        a.r_mtime = mtime();
        a.taille = (0, 0);
    });
    tick();
}

// --- procédures de fenêtre --------------------------------------------------------------------

unsafe extern "system" fn proc_ctrl(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    static TASKBAR: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    let taskbar = *TASKBAR.get_or_init(|| unsafe { RegisterWindowMessageW(w("TaskbarCreated").as_ptr()) });
    unsafe {
        match msg {
            WM_TIMER => tick(),
            WM_HOTKEY => basculer(1),
            WM_CLI if wp == 4 => PostQuitMessage(0),
            WM_CLI => basculer(wp),
            WM_ICONE if matches!(lp as u32, WM_RBUTTONUP | WM_LBUTTONUP) => menu(h),
            // Explorateur Windows relancé : remettre l'icône.
            m if m == taskbar && taskbar != 0 => icone_notif(h, NIM_ADD),
            _ => return DefWindowProcW(h, msg, wp, lp),
        }
    }
    0
}

unsafe extern "system" fn proc_overlay(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => {
                if avec(|a| dessiner(a, h)).is_none() {
                    let mut ps: PAINTSTRUCT = std::mem::zeroed();
                    BeginPaint(h, &mut ps);
                    EndPaint(h, &ps);
                }
                0
            }
            WM_ERASEBKGND => 1,
            WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
            WM_NCHITTEST => HTTRANSPARENT as LRESULT,
            _ => DefWindowProcW(h, msg, wp, lp),
        }
    }
}

/// Mode test : capture de l'overlay invisible (PrintWindow) en BMP 32 bits.
fn capturer(h: HWND, chemin: &std::path::Path) {
    unsafe { UpdateWindow(h) };
    let Some((lw, lh, px)) = socle::testmode::capture(h as isize) else { return };
    let mut b = Vec::with_capacity(54 + px.len());
    let taille = 54 + px.len() as u32;
    b.extend_from_slice(b"BM");
    for v in [taille, 0, 54, 40] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.extend_from_slice(&(lw as i32).to_le_bytes());
    b.extend_from_slice(&(-(lh as i32)).to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&32u16.to_le_bytes());
    b.extend_from_slice(&[0u8; 24]);
    // RGBA → BGRA
    b.extend(px.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], 255]));
    let _ = std::fs::write(chemin, b);
}
