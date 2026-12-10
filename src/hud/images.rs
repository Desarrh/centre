//! Calcul des images par seconde à partir des instants de présentation (QPC).

/// Résultat affiché : images par seconde lissées, temps d'image moyen, 1 % bas.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Images {
    pub fps: f32,
    pub ms: f32,
    /// Images par seconde équivalentes au 99e centile du temps d'image (« 1 % low »).
    pub bas1: f32,
}

/// `ts` : instants QPC croissants d'un processus. `fin` : instant courant (QPC).
/// Moyenne sur la dernière seconde ; 1 % bas sur les 10 dernières secondes.
/// Rien depuis 2 s → `None` (le jeu ne présente plus, ou ETW est en retard).
pub fn calcul(ts: &[i64], fin: i64, freq: i64) -> Option<Images> {
    let last = *ts.last()?;
    if freq <= 0 || fin - last > 2 * freq {
        return None;
    }
    let i1 = ts.partition_point(|&t| t < last - freq);
    let recent = &ts[i1..];
    if recent.len() < 2 {
        return None;
    }
    let duree = (last - recent[0]) as f64 / freq as f64;
    let fps = ((recent.len() - 1) as f64 / duree) as f32;
    let i10 = ts.partition_point(|&t| t < last - 10 * freq);
    let mut d: Vec<i64> = ts[i10..].windows(2).map(|w| w[1] - w[0]).collect();
    d.sort_unstable();
    let p99 = d[((d.len() as f64 * 0.99) as usize).min(d.len() - 1)];
    let bas1 = if p99 > 0 { (freq as f64 / p99 as f64) as f32 } else { fps };
    Some(Images { fps, ms: 1000.0 / fps, bas1: bas1.min(fps) })
}

#[cfg(test)]
mod tests {
    use super::*;
    const F: i64 = 10_000_000;

    #[test]
    fn cadence_reguliere() {
        let ts: Vec<i64> = (0..1440).map(|i| i * F / 144).collect();
        let r = calcul(&ts, *ts.last().unwrap(), F).unwrap();
        assert!((r.fps - 144.0).abs() < 0.5, "{r:?}");
        assert!((r.ms - 6.94).abs() < 0.05);
        assert!((r.bas1 - 144.0).abs() < 1.0);
    }

    #[test]
    fn saccades_dans_le_1_pourcent() {
        // 2 % des images durent 50 ms : le 1 % bas tombe à 20 i/s.
        let mut ts = vec![0i64];
        for i in 1..1000 {
            let d = if i % 50 == 0 { F / 20 } else { F / 100 };
            ts.push(ts[i - 1] + d);
        }
        let r = calcul(&ts, *ts.last().unwrap(), F).unwrap();
        assert!((r.bas1 - 20.0).abs() < 0.5, "{r:?}");
        assert!(r.fps > 60.0);
    }

    #[test]
    fn jeu_arrete_ou_vide() {
        assert_eq!(calcul(&[], 0, F), None);
        assert_eq!(calcul(&[0], 0, F), None);
        let ts: Vec<i64> = (0..100).map(|i| i * F / 60).collect();
        assert_eq!(calcul(&ts, ts[99] + 3 * F, F), None);
    }
}
