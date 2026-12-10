//! Zone de notification et tout ce qui vit sur son thread : icône, menu, molette sur l'icône,
//! raccourcis globaux, app au premier plan (profils), petit toast près de l'horloge.
//! Le raccourci d'urgence remet l'écran à la normale ici même, sans attendre l'interface.
//! Jamais démarré en mode test (règle n° 0).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
use windows_sys::Win32::UI::Input::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub enum Event {
    Basculer,
    /// crans de molette sur l'icône (+ vers le haut)
    Molette(i32),
    /// raccourci global (indice dans RACCOURCIS)
    Raccourci(usize),
    RaccourciRefuse(usize),
    Menu(Cmd),
    /// fenêtre au premier plan : (exe, poignée)
    PremierPlan(String, isize),
    Quitter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    Niveau(usize),
    Report,
    Pause,
    Noir,
    Urgence,
}

/// Raccourcis globaux : (Ctrl+Alt, touche, nom). Ordre fixe, utilisé par l'app.
pub const RACCOURCIS: [(u32, &str); 4] = [(0x23, "Ctrl+Alt+Fin"), (0x26, "Ctrl+Alt+↑"), (0x28, "Ctrl+Alt+↓"), (0x13, "Ctrl+Alt+Pause")];
pub const URGENCE: usize = 3;
static NIVEAUX: Mutex<Vec<String>> = Mutex::new(Vec::new());

type Sink = Box<dyn Fn(Event) + Send>;
static SINK: Mutex<Option<Sink>> = Mutex::new(None);
static HWND_TRAY: AtomicIsize = AtomicIsize::new(0);
static HWND_TOAST: AtomicIsize = AtomicIsize::new(0);
static TIP: Mutex<String> = Mutex::new(String::new());
static TOAST: Mutex<String> = Mutex::new(String::new());
static ECOUTE_MOLETTE: AtomicBool = AtomicBool::new(false);
static DERNIER_PID: AtomicU32 = AtomicU32::new(0);

const WM_TRAY: u32 = WM_APP + 1;
const WM_SET_TIP: u32 = WM_APP + 2;
const WM_SET_HOTKEY: u32 = WM_APP + 3;
const ID_NIVEAU: usize = 100;
const WM_SHOW_TOAST: u32 = WM_APP + 4;

pub fn send(e: Event) {
    if let Ok(s) = SINK.lock() {
        if let Some(f) = s.as_ref() {
            f(e);
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn copy_into(dst: &mut [u16], s: &str) {
    let w: Vec<u16> = s.encode_utf16().take(dst.len() - 1).collect();
    dst[..w.len()].copy_from_slice(&w);
    dst[w.len()] = 0;
}

fn base(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid
}

fn tip() -> String {
    let t = TIP.lock().map(|t| t.clone()).unwrap_or_default();
    if t.is_empty() { "Pénombre".into() } else { t }
}

fn icon(hwnd: HWND, add: bool) {
    unsafe {
        let mut nid = base(hwnd);
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = LoadIconW(GetModuleHandleW(std::ptr::null()), 1 as _);
        if nid.hIcon.is_null() {
            nid.hIcon = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION);
        }
        copy_into(&mut nid.szTip, &tip());
        Shell_NotifyIconW(if add { NIM_ADD } else { NIM_DELETE }, &nid);
    }
}

fn menu(hwnd: HWND) {
    unsafe {
        let m = CreatePopupMenu();
        AppendMenuW(m, MF_STRING, 1, wide("Ouvrir Pénombre").as_ptr());
        AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
        for (i, n) in NIVEAUX.lock().map(|n| n.clone()).unwrap_or_default().iter().enumerate() {
            AppendMenuW(m, MF_STRING, ID_NIVEAU + i, wide(n).as_ptr());
        }
        AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(m, MF_STRING, 4, wide("Encore 15 min").as_ptr());
        AppendMenuW(m, MF_STRING, 5, wide("Pause 1 min").as_ptr());
        AppendMenuW(m, MF_STRING, 6, wide("Noir pur (écran éteint)").as_ptr());
        AppendMenuW(m, MF_STRING, 2, wide("Urgence : tout normal\tCtrl+Alt+Pause").as_ptr());
        AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(m, MF_STRING, 3, wide("Quitter Pénombre").as_ptr());
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd); // pour que le menu se ferme au clic à côté
        let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, std::ptr::null());
        DestroyMenu(m);
        match cmd {
            1 => send(Event::Basculer),
            2 => send(Event::Menu(Cmd::Urgence)),
            3 => send(Event::Quitter),
            4 => send(Event::Menu(Cmd::Report)),
            5 => send(Event::Menu(Cmd::Pause)),
            6 => send(Event::Menu(Cmd::Noir)),
            c if c as usize >= ID_NIVEAU => send(Event::Menu(Cmd::Niveau(c as usize - ID_NIVEAU))),
            _ => {}
        }
    }
}

/// Le curseur est-il sur l'icône ?
fn sur_icone(hwnd: HWND) -> bool {
    unsafe {
        let id = NOTIFYICONIDENTIFIER { cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32, hWnd: hwnd, uID: 1, guidItem: std::mem::zeroed() };
        let mut r: RECT = std::mem::zeroed();
        if Shell_NotifyIconGetRect(&id, &mut r) != 0 {
            return false;
        }
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom
    }
}

/// Souris brute écoutée seulement pendant le survol de l'icône (CPU nul sinon).
fn ecouter_molette(hwnd: HWND, on: bool) {
    if ECOUTE_MOLETTE.swap(on, Ordering::Relaxed) == on {
        return;
    }
    let rid = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE }, hwndTarget: if on { hwnd } else { std::ptr::null_mut() } };
    unsafe { RegisterRawInputDevices(&rid, 1, std::mem::size_of::<RAWINPUTDEVICE>() as u32) };
}

fn entree_brute(hwnd: HWND, lp: LPARAM) {
    unsafe {
        let mut ri: RAWINPUT = std::mem::zeroed();
        let mut n = std::mem::size_of::<RAWINPUT>() as u32;
        if GetRawInputData(lp as HRAWINPUT, RID_INPUT, &mut ri as *mut _ as *mut _, &mut n, std::mem::size_of::<RAWINPUTHEADER>() as u32) == u32::MAX {
            return;
        }
        if ri.header.dwType != RIM_TYPEMOUSE {
            return;
        }
        if !sur_icone(hwnd) {
            return ecouter_molette(hwnd, false);
        }
        let b = ri.data.mouse.Anonymous.Anonymous;
        if b.usButtonFlags as u32 & RI_MOUSE_WHEEL != 0 {
            let d = b.usButtonData as i16 as i32;
            let crans = if d.abs() >= 120 { d / 120 } else { d.signum() };
            send(Event::Molette(crans));
        }
    }
}

unsafe extern "system" fn premier_plan(_h: HWINEVENTHOOK, _ev: u32, hwnd: HWND, _o: i32, _c: i32, _t: u32, _ms: u32) {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == 0 {
        return;
    }
    DERNIER_PID.store(pid, Ordering::Relaxed);
    if let Some(exe) = exe_of(pid) {
        send(Event::PremierPlan(exe, hwnd as isize));
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    static TASKBAR: AtomicIsize = AtomicIsize::new(0);
    match msg {
        WM_TRAY => {
            match (lp as u32) & 0xffff {
                WM_LBUTTONUP => send(Event::Basculer),
                WM_RBUTTONUP | WM_CONTEXTMENU => menu(hwnd),
                WM_MOUSEMOVE => ecouter_molette(hwnd, true),
                _ => {}
            }
            0
        }
        WM_INPUT => {
            entree_brute(hwnd, lp);
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
        WM_HOTKEY => {
            let i = wp as usize;
            if i == URGENCE {
                crate::ecran::urgence(); // même si l'interface est bloquée
            }
            send(Event::Raccourci(i));
            0
        }
        WM_SET_HOTKEY => {
            for (i, (vk, _)) in RACCOURCIS.iter().enumerate() {
                unsafe {
                    UnregisterHotKey(hwnd, i as i32);
                    // Ctrl+Alt ; répétition permise pour ↑/↓
                    let m = 1 | 2 | if i == 1 || i == 2 { 0 } else { 0x4000 };
                    if RegisterHotKey(hwnd, i as i32, m, *vk) == 0 {
                        send(Event::RaccourciRefuse(i));
                    }
                }
            }
            0
        }
        WM_SET_TIP => {
            let mut nid = base(hwnd);
            nid.uFlags = NIF_TIP;
            copy_into(&mut nid.szTip, &tip());
            unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
            0
        }
        WM_SHOW_TOAST => {
            toast_montrer();
            0
        }
        _ => {
            // l'Explorateur a redémarré : remettre l'icône
            if msg != 0 && msg as isize == TASKBAR.load(Ordering::Relaxed) {
                icon(hwnd, true);
            }
            if msg == WM_CREATE {
                TASKBAR.store(unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) } as isize, Ordering::Relaxed);
            }
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
    }
}

// --- toast -----------------------------------------------------------------------------------

fn echelle() -> i32 {
    unsafe { GetDpiForSystem() as i32 }
}

fn police() -> HFONT {
    let nom = wide("Segoe UI");
    unsafe { CreateFontW(-(15 * echelle() / 72), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, nom.as_ptr()) }
}

/// Zone de travail du moniteur principal (sans la barre des tâches), en pixels physiques.
pub fn zone_travail() -> (i32, i32, i32, i32) {
    let mut r: RECT = unsafe { std::mem::zeroed() };
    unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut r as *mut _ as *mut _, 0) };
    (r.left, r.top, r.right, r.bottom)
}

fn toast_montrer() {
    let h = HWND_TOAST.load(Ordering::Relaxed) as HWND;
    if h.is_null() {
        return;
    }
    let texte = TOAST.lock().map(|t| t.clone()).unwrap_or_default();
    unsafe {
        let dc = GetDC(h);
        let f = police();
        let old = SelectObject(dc, f as _);
        let w = wide(&texte);
        let mut sz = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(dc, w.as_ptr(), w.len() as i32 - 1, &mut sz);
        SelectObject(dc, old);
        DeleteObject(f as _);
        ReleaseDC(h, dc);
        let k = echelle();
        let (pw, ph) = (sz.cx + 36 * k / 96, sz.cy + 20 * k / 96);
        let (_, _, r, b) = zone_travail();
        let m = 12 * k / 96;
        SetWindowPos(h, HWND_TOPMOST, r - pw - m, b - ph - m, pw, ph, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        InvalidateRect(h, std::ptr::null(), 1);
        SetTimer(h, 1, 1400, None);
    }
}

unsafe extern "system" fn toast_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let dc = BeginPaint(hwnd, &mut ps);
                let mut r: RECT = std::mem::zeroed();
                GetClientRect(hwnd, &mut r);
                // bleu nuit / crème (socle::theme, palette sombre)
                let fond = CreateSolidBrush(0x003A2213);
                FillRect(dc, &r, fond);
                DeleteObject(fond as _);
                let f = police();
                let old = SelectObject(dc, f as _);
                SetBkMode(dc, TRANSPARENT as _);
                SetTextColor(dc, 0x00F4ECE7);
                let mut w = wide(&TOAST.lock().map(|t| t.clone()).unwrap_or_default());
                DrawTextW(dc, w.as_mut_ptr(), -1, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
                SelectObject(dc, old);
                DeleteObject(f as _);
                EndPaint(hwnd, &ps);
                0
            }
            WM_TIMER => {
                KillTimer(hwnd, 1);
                ShowWindow(hwnd, SW_HIDE);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

// --- démarrage -------------------------------------------------------------------------------

pub fn start(sink: Sink) {
    *SINK.lock().unwrap_or_else(|e| e.into_inner()) = Some(sink);
    std::thread::Builder::new()
        .name("zone-notif".into())
        .spawn(|| unsafe {
            let inst = GetModuleHandleW(std::ptr::null());
            let class = wide("PenombreZoneNotif");
            let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
            RegisterClassW(&wc);
            // fenêtre jamais affichée (une fenêtre « message-only » ne reçoit pas TaskbarCreated)
            let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), wide("Penombre").as_ptr(), WS_POPUP, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
            if hwnd.is_null() {
                return;
            }
            let tclass = wide("PenombreToast");
            let wc = WNDCLASSW { lpfnWndProc: Some(toast_proc), hInstance: inst, lpszClassName: tclass.as_ptr(), hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW), ..std::mem::zeroed() };
            RegisterClassW(&wc);
            let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
            let t = CreateWindowExW(ex, tclass.as_ptr(), wide("").as_ptr(), WS_POPUP, 0, 0, 10, 10, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
            if !t.is_null() {
                SetLayeredWindowAttributes(t, 0, 235, LWA_ALPHA);
                HWND_TOAST.store(t as isize, Ordering::Relaxed);
            }
            HWND_TRAY.store(hwnd as isize, Ordering::Relaxed);
            icon(hwnd, true);
            PostMessageW(hwnd, WM_SET_HOTKEY, 0, 0);
            // app au premier plan : événement système, pas de sondage
            SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, std::ptr::null_mut(), Some(premier_plan), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            icon(hwnd, false);
        })
        .ok();
}

fn post(msg: u32) {
    let h = HWND_TRAY.load(Ordering::Relaxed);
    if h != 0 {
        unsafe { PostMessageW(h as HWND, msg, 0, 0) };
    }
}

pub fn set_tip(text: &str) {
    if let Ok(mut t) = TIP.lock() {
        if *t == text {
            return;
        }
        *t = text.to_string();
    }
    post(WM_SET_TIP);
}

/// Petit toast discret près de l'horloge (sans son, sans focus).
pub fn toast(text: &str) {
    if let Ok(mut t) = TOAST.lock() {
        *t = text.to_string();
    }
    post(WM_SHOW_TOAST);
}

pub fn stop() {
    let h = HWND_TRAY.load(Ordering::Relaxed);
    if h != 0 {
        icon(h as HWND, false);
    }
}

/// Démarrage avec Windows : HKCU\…\Run, valeur « Penombre ». Écrit par l'exe lui-même
/// (lancé via explorer.exe, pour échapper à la virtualisation MSIX).
pub fn autostart(on: bool) {
    use windows_sys::Win32::System::Registry::*;
    let key = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = wide("Penombre");
    unsafe {
        let mut h = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, key.as_ptr(), 0, KEY_SET_VALUE, &mut h) != 0 {
            return;
        }
        if on {
            if let Ok(exe) = std::env::current_exe() {
                let v = wide(&format!("\"{}\" --demarrage", exe.display()));
                RegSetValueExW(h, name.as_ptr(), 0, REG_SZ, v.as_ptr() as *const u8, (v.len() * 2) as u32);
            }
        } else {
            RegDeleteValueW(h, name.as_ptr());
        }
        RegCloseKey(h);
    }
}

pub fn set_niveaux(n: Vec<String>) {
    if let Ok(mut v) = NIVEAUX.lock() {
        *v = n;
    }
}

/// Chemin de l'exe d'un processus.
pub fn exe_of(pid: u32) -> Option<String> {
    use windows_sys::Win32::System::Threading::*;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, b.as_mut_ptr(), &mut n) != 0;
        CloseHandle(h);
        ok.then(|| String::from_utf16_lossy(&b[..n as usize]))
    }
}

/// La fenêtre couvre-t-elle tout son écran ?
pub fn plein_ecran(hwnd: isize) -> bool {
    unsafe {
        let h = hwnd as HWND;
        let mut r: RECT = std::mem::zeroed();
        if h.is_null() || GetWindowRect(h, &mut r) == 0 {
            return false;
        }
        let m = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(m, &mut mi) != 0 && r.left <= mi.rcMonitor.left && r.top <= mi.rcMonitor.top && r.right >= mi.rcMonitor.right && r.bottom >= mi.rcMonitor.bottom
    }
}

/// Fenêtre au premier plan maintenant : (exe, poignée).
pub fn premier_plan_actuel() -> Option<(String, isize)> {
    unsafe {
        let h = GetForegroundWindow();
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, &mut pid);
        Some((exe_of(pid)?, h as isize))
    }
}

/// Noir pur : Windows éteint l'écran, qui se rallume au moindre mouvement de souris.
pub fn eteindre_ecran() {
    let h = HWND_TRAY.load(Ordering::Relaxed);
    if h != 0 {
        unsafe { PostMessageW(h as HWND, WM_SYSCOMMAND, SC_MONITORPOWER as usize, 2) };
    }
}
