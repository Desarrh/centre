//! Éclairage dynamique de Windows 11 (`Windows.Devices.Lights.LampArray`) : claviers et souris
//! compatibles qu'OpenRGB ne voit pas. Pas de modes matériels ici : couleur ou noir.
//! Windows ne donne la main qu'à l'appli au premier plan, ou à celle choisie dans
//! Paramètres > Personnalisation > Éclairage dynamique.

use super::fil::{Voulu, Vue};
use super::sdk::Demande;
use windows::Devices::Enumeration::DeviceInformation;
use windows::Devices::Lights::LampArray;

struct Lampe {
    id: windows::core::HSTRING,
    nom: String,
    /// `VID_320F&PID_5088` : pour ne pas doubler un appareil déjà piloté par OpenRGB
    vid_pid: String,
    objet: Option<LampArray>,
}

#[derive(Default)]
pub struct Lampes(Vec<Lampe>);

impl Lampes {
    pub fn ouvrir() -> Lampes {
        // le fil des LED est en MTA (WinRT)
        // SAFETY : initialisation COM du fil courant, sans paramètre de mémoire
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let r = || -> windows::core::Result<Vec<Lampe>> {
            let infos = DeviceInformation::FindAllAsyncAqsFilter(&LampArray::GetDeviceSelector()?)?.join()?;
            let mut v = vec![];
            for i in &infos {
                let id = i.Id()?;
                let Ok(l) = LampArray::FromIdAsync(&id).and_then(|a| a.join()) else { continue };
                v.push(Lampe { nom: i.Name()?.to_string(), vid_pid: format!("VID_{:04X}&PID_{:04X}", l.HardwareVendorId()?, l.HardwareProductId()?), id, objet: None });
            }
            Ok(v)
        };
        Lampes(r().unwrap_or_default())
    }

    pub fn appliquer(&mut self, v: &Voulu, couverts: &[String]) {
        for l in &mut self.0 {
            // piloté par OpenRGB (revenu entre-temps) : rendre la main
            if couverts.iter().any(|c| c.contains(&l.vid_pid)) {
                l.objet = None;
                continue;
            }
            let cle = format!("lampe|{}", l.id);
            let c = match v.appareils.iter().find(|(k, _)| *k == cle).map(|(_, d)| d).or(v.tout.as_ref()) {
                Some(Demande::Couleur(c)) => Some(*c),
                Some(Demande::Eteint) => Some([0, 0, 0]),
                // pas de modes matériels ici : la couleur
                Some(Demande::Mode(_, c)) => Some(*c),
                _ => None,
            };
            match c.map(|c| c.map(|x| (x as f32 * v.k()).round() as u8)) {
                Some([r, g, b]) => {
                    if l.objet.is_none() {
                        l.objet = LampArray::FromIdAsync(&l.id).and_then(|a| a.join()).ok();
                    }
                    if let Some(o) = &l.objet {
                        let _ = o.SetColor(windows::UI::Color { A: 255, R: r, G: g, B: b });
                    }
                }
                // rendre la main à Windows (son éclairage ambiant)
                None => l.objet = None,
            }
        }
    }

    pub fn vues(&self, couverts: &[String]) -> Vec<Vue> {
        self.0.iter().filter(|l| !couverts.iter().any(|c| c.contains(&l.vid_pid))).map(|l| Vue { cle: format!("lampe|{}", l.id), nom: format!("{} ({})", l.nom, l.vid_pid), genre: -1, zones: vec![], modes: vec![], actif: String::new() }).collect()
    }
}
