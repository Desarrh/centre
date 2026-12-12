//! Pilote maison du watercooling GIGABYTE AORUS WATERFORCE X (1re génération, USB interne,
//! HID 1044:7A4D), qu'OpenRGB 1.1 ne gère pas. Les ventilateurs du radiateur sont branchés sur
//! la pompe et suivent sa couleur.
//! Protocole relevé le 11/12/2026 par capture USB de GIGABYTE Control Center : rapport de sortie
//! 0x99 de 256 octets ; pour changer de couleur, GCC n'envoie que `99 CD rr gg bb` (complété de
//! zéros). C'est le seul paquet que le Centre envoie : jamais l'écran LCD (`E0`, `E1`), le mode
//! (`C9`), l'enregistrement (`B6`) ni rien d'autre.

use super::fil::{Voulu, Vue};
use super::sdk::Demande;

pub const CLE: &str = "waterforce|1044:7A4D";

/// Le paquet de couleur, tel que capturé.
pub fn paquet([r, g, b]: [u8; 3]) -> [u8; 256] {
    let mut p = [0u8; 256];
    p[..5].copy_from_slice(&[0x99, 0xCD, r, g, b]);
    p
}

/// Couleur pour une demande : pas de modes matériels connus, un mode prend la couleur.
fn couleur(d: &Demande) -> [u8; 3] {
    match d {
        Demande::Eteint => [0, 0, 0],
        Demande::Couleur(c) | Demande::Mode(_, c) | Demande::Origine(c) => *c,
    }
}

/// Où écrire : la vraie pompe, ou un faux appareil pour les tests.
pub trait Sortie: Send {
    fn envoyer(&mut self, p: &[u8; 256]) -> bool;
}

pub struct Pompe {
    sortie: Box<dyn Sortie>,
    derniere: Option<[u8; 3]>,
    /// le Centre l'a changée : quand plus rien n'est voulu, la couleur de secours (rien ne se relit)
    change: bool,
}

impl Pompe {
    pub fn avec(sortie: Box<dyn Sortie>) -> Self {
        Pompe { sortie, derniere: None, change: false }
    }

    /// La vraie pompe, si elle est là.
    pub fn ouvrir() -> Option<Pompe> {
        hid::Appareil::ouvrir().map(|a| Pompe::avec(Box::new(a)))
    }

    /// Faux si la pompe a refusé (débranchée…) : on la lâche.
    pub fn appliquer(&mut self, v: &Voulu) -> bool {
        let d = match v.appareils.iter().find(|(k, _)| k == CLE).map(|(_, d)| d).or(v.tout.as_ref()) {
            Some(d) => d.clone(),
            None if self.change => Demande::Origine(v.secours),
            None => return true,
        };
        let k = if matches!(d, Demande::Origine(_)) { 1.0 } else { v.k() };
        let c = couleur(&d).map(|x| (x as f32 * k).round() as u8);
        if self.derniere == Some(c) {
            self.change = !matches!(d, Demande::Origine(_));
            return true;
        }
        if !self.sortie.envoyer(&paquet(c)) {
            return false;
        }
        self.derniere = Some(c);
        self.change = !matches!(d, Demande::Origine(_));
        true
    }

    pub fn vue() -> Vue {
        Vue { cle: CLE.into(), nom: "GIGABYTE AORUS WATERFORCE X".into(), genre: 3, zones: vec![], modes: vec![], actif: String::new() }
    }
}

// --- HID Windows -------------------------------------------------------------------------------

mod hid {
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
    use windows_sys::Win32::Devices::HumanInterfaceDevice::*;
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Storage::FileSystem::*;

    /// Chemin de l'interface HID de la pompe (rapport de sortie de 256 octets).
    fn chemin() -> Option<Vec<u16>> {
        // SAFETY : API SetupAPI/HID avec tampons locaux de tailles indiquées ; poignées fermées
        unsafe {
            let mut guid = std::mem::zeroed();
            HidD_GetHidGuid(&mut guid);
            let set = SetupDiGetClassDevsW(&guid, std::ptr::null(), std::ptr::null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
            if set as isize == -1 {
                return None;
            }
            let mut trouve = None;
            let mut i = 0;
            while trouve.is_none() {
                let mut d: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
                d.cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
                if SetupDiEnumDeviceInterfaces(set, std::ptr::null(), &guid, i, &mut d) == 0 {
                    break;
                }
                i += 1;
                let mut n = 0u32;
                SetupDiGetDeviceInterfaceDetailW(set, &d, std::ptr::null_mut(), 0, &mut n, std::ptr::null_mut());
                let mut buf = vec![0u64; (n as usize).div_ceil(8) + 1];
                let det = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
                (*det).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
                if SetupDiGetDeviceInterfaceDetailW(set, &d, det, n, std::ptr::null_mut(), std::ptr::null_mut()) == 0 {
                    continue;
                }
                let p = std::ptr::addr_of!((*det).DevicePath) as *const u16;
                let len = (0..).take_while(|&k| *p.add(k) != 0).count();
                let c = std::slice::from_raw_parts(p, len + 1).to_vec();
                if String::from_utf16_lossy(&c).to_lowercase().contains("vid_1044&pid_7a4d") {
                    trouve = Some(c);
                }
            }
            SetupDiDestroyDeviceInfoList(set);
            trouve
        }
    }

    pub struct Appareil(HANDLE);
    // SAFETY : la poignée n'est utilisée que par le fil des LED
    unsafe impl Send for Appareil {}

    impl Appareil {
        pub fn ouvrir() -> Option<Appareil> {
            let c = chemin()?;
            // SAFETY : chemin terminé par 0
            let h = unsafe { CreateFileW(c.as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut()) };
            if h == INVALID_HANDLE_VALUE {
                return None;
            }
            // seulement si l'interface a bien des rapports de sortie de 256 octets
            let mut pre = 0isize;
            // SAFETY : poignée ouverte, structure de sortie locale
            let ok = unsafe {
                let mut caps: HIDP_CAPS = std::mem::zeroed();
                let ok = HidD_GetPreparsedData(h, &mut pre) && HidP_GetCaps(pre, &mut caps) == HIDP_STATUS_SUCCESS && caps.OutputReportByteLength == 256;
                if pre != 0 {
                    HidD_FreePreparsedData(pre);
                }
                ok
            };
            let a = Appareil(h);
            ok.then_some(a)
        }
    }

    impl Drop for Appareil {
        fn drop(&mut self) {
            // SAFETY : poignée ouverte par `ouvrir`
            unsafe { CloseHandle(self.0) };
        }
    }

    impl super::Sortie for Appareil {
        fn envoyer(&mut self, p: &[u8; 256]) -> bool {
            let mut n = 0u32;
            // SAFETY : tampon de 256 octets, écriture synchrone
            unsafe { WriteFile(self.0, p.as_ptr(), 256, &mut n, std::ptr::null_mut()) != 0 && n == 256 }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    struct Faux(Arc<Mutex<Vec<[u8; 256]>>>, bool);
    impl Sortie for Faux {
        fn envoyer(&mut self, p: &[u8; 256]) -> bool {
            self.0.lock().unwrap().push(*p);
            self.1
        }
    }

    fn v(d: Option<Demande>) -> Voulu {
        Voulu { tout: d, secours: [9, 8, 7], ..Default::default() }
    }

    #[test]
    fn seulement_le_paquet_de_couleur() {
        let p = paquet([0xFF, 0x10, 0x01]);
        assert_eq!(p[..5], [0x99, 0xCD, 0xFF, 0x10, 0x01]);
        assert!(p[5..].iter().all(|&b| b == 0));
        let r = Arc::new(Mutex::new(vec![]));
        let mut w = Pompe::avec(Box::new(Faux(r.clone(), true)));
        assert!(w.appliquer(&v(None)));
        assert!(r.lock().unwrap().is_empty(), "jamais touchée, rien de voulu : rien");
        w.appliquer(&v(Some(Demande::Mode("Rainbow".into(), [1, 2, 3]))));
        w.appliquer(&v(Some(Demande::Couleur([1, 2, 3]))));
        assert_eq!(r.lock().unwrap().len(), 1, "même couleur : rien de plus");
        w.appliquer(&v(Some(Demande::Eteint)));
        w.appliquer(&v(None));
        let r = r.lock().unwrap();
        assert_eq!(r.iter().map(|p| [p[2], p[3], p[4]]).collect::<Vec<_>>(), [[1, 2, 3], [0, 0, 0], [9, 8, 7]]);
        assert!(r.iter().all(|p| p[..2] == [0x99, 0xCD]));
    }

    #[test]
    fn refus_signale() {
        let mut w = Pompe::avec(Box::new(Faux(Default::default(), false)));
        assert!(!w.appliquer(&v(Some(Demande::Couleur([1, 1, 1])))));
    }

    /// Essai réel unique (11/12/2026) : orange doux 15 s, puis le Centre relancé remet son état.
    /// `cargo test essai_pompe -- --ignored --nocapture`
    #[test]
    #[ignore = "écrit sur la vraie pompe (paquet de couleur seulement)"]
    fn essai_pompe() {
        let mut a = hid::Appareil::ouvrir().expect("pompe 1044:7A4D (rapports de 256 octets)");
        assert!(a.envoyer(&paquet([90, 45, 0])), "la pompe a refusé le paquet");
        println!("orange doux envoyé");
        std::thread::sleep(std::time::Duration::from_secs(15));
    }
}
