//! Fichiers du Centre : `%APPDATA%\Centre\<module>.json` (`CENTRE_DIR` pour les essais).
//! Au premier lancement, les réglages de Pénombre, Mixeur et HUD sont repris tels quels.

use serde::Serialize;
use serde::de::DeserializeOwned;
use std::path::PathBuf;

pub const APP: &str = "Centre";

pub fn dossier() -> PathBuf {
    #[cfg(test)]
    return crate::essai::dossier("");
    #[cfg(not(test))]
    match std::env::var_os("CENTRE_DIR") {
        Some(d) => PathBuf::from(d),
        // règle n° 0 : en mode test, jamais les vrais réglages (ni `centre-etat.json`)
        None if socle::testmode::enabled() => std::env::temp_dir().join("CentreTest"),
        None => socle::paths::config_dir(APP),
    }
}

pub fn chemin(module: &str) -> PathBuf {
    dossier().join(format!("{module}.json"))
}

pub fn charger<T: DeserializeOwned + Default>(module: &str) -> T {
    socle::settings::load_from(&chemin(module))
}

pub fn sauver<T: Serialize>(module: &str, r: &T) -> Result<(), String> {
    socle::settings::save_to(&chemin(module), r).map_err(|e| socle::tr!("Réglages non enregistrés : {e}", e = e))
}

/// Reprise des anciennes applis (une seule fois : seulement si le fichier du Centre manque).
/// Jamais en mode test ni avec `CENTRE_DIR`.
pub fn importer() -> Vec<&'static str> {
    if socle::testmode::enabled() || std::env::var_os("CENTRE_DIR").is_some() {
        return vec![];
    }
    let mut faits = vec![];
    // rétroéclairage d'origine noté par Pénombre pendant qu'il assombrissait : sans lui, le
    // Centre prendrait le rétroéclairage baissé pour celui de l'utilisateur
    let garde = socle::paths::config_dir("Penombre").join("garde.json");
    if garde.is_file() && !dossier().join("garde.json").exists() {
        let _ = std::fs::create_dir_all(dossier());
        let _ = std::fs::copy(&garde, dossier().join("garde.json"));
    }
    for (ancien, module) in [("Penombre", "ecran"), ("Mixeur", "son"), ("HUD", "hud")] {
        let de = socle::paths::config_dir(ancien).join("settings.json");
        let vers = chemin(module);
        if !vers.exists() && de.is_file() {
            let _ = std::fs::create_dir_all(dossier());
            if std::fs::copy(&de, &vers).is_ok() {
                faits.push(ancien);
            }
        }
    }
    faits
}
