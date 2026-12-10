//! Commandes sans fenêtre (Stream Deck, Lanceur, Tâches). Marqueur `PenombreCli` dans la
//! ressource de version. Elles passent par l'instance unique : si Pénombre ne tourne pas,
//! il démarre (caché) et applique la commande.

pub const AIDE: &str = "Penombre.exe --niveau <jour|soir|nuit|grotte|suivant|+5|-5|20>  (nombre : luminosité en %, 101-200 : rétroéclairage)
Penombre.exe --urgence      (tout normal, même si Pénombre est bloqué)
Penombre.exe --pause        (couleurs normales 1 min)
Penombre.exe --report       (encore 15 min avant la bascule)
Penombre.exe --noir         (éteint l'écran)
Penombre.exe --etat --json";

#[derive(Debug, PartialEq)]
pub enum Commande {
    Niveau(String),
    Urgence,
    Pause,
    Noir,
    Report,
}

pub fn est_commande(args: &[String]) -> bool {
    matches!(args.first().map(String::as_str), Some("--niveau" | "--urgence" | "--pause" | "--noir" | "--report" | "--etat" | "--aide-cli"))
}

pub fn parse(args: &[String]) -> Result<Commande, String> {
    Ok(match args.first().map(String::as_str) {
        Some("--niveau") => {
            let q = args.get(1).map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).ok_or_else(|| format!("niveau manquant\n{AIDE}"))?;
            if q.starts_with(['+', '-']) && q.parse::<i32>().is_err() {
                return Err(format!("pas invalide : {q}"));
            }
            Commande::Niveau(q)
        }
        Some("--urgence") => Commande::Urgence,
        Some("--pause") => Commande::Pause,
        Some("--noir") => Commande::Noir,
        Some("--report") => Commande::Report,
        _ => return Err(AIDE.into()),
    })
}

/// `--etat --json` : dernier état écrit par Pénombre.
pub fn etat() -> String {
    std::fs::read_to_string(crate::ecran::model::dossier().join("etat.json")).unwrap_or_else(|_| r#"{"lance":false}"#.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }
    #[test]
    fn analyse() {
        assert_eq!(parse(&s(&["--niveau", "Nuit"])), Ok(Commande::Niveau("nuit".into())));
        assert_eq!(parse(&s(&["--niveau", "+5"])), Ok(Commande::Niveau("+5".into())));
        assert!(parse(&s(&["--niveau", "+x"])).is_err());
        assert!(parse(&s(&["--niveau"])).is_err());
        assert_eq!(parse(&s(&["--urgence"])), Ok(Commande::Urgence));
        assert!(est_commande(&s(&["--etat", "--json"])) && !est_commande(&s(&["--demarrage"])));
    }
}
