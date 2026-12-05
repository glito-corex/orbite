//! Export / import de toute la configuration d'Orbite dans un seul fichier texte
//! (réglages, catégories, applications). Module sans appel Windows.
//!
//! Les images (fond d'écran, icônes personnalisées) ne sont pas incluses : seuls leurs
//! chemins le sont. Sur un autre PC, une image introuvable est simplement ignorée.

use crate::apps::{self, App, Categorie};
use crate::reglages::Reglages;

const ENTETE: &str = "ORBITE-SAUVEGARDE 1";
const REGLAGES: &str = "[reglages]";
const CATEGORIES: &str = "[categories]";
const APPS: &str = "[apps]";

pub fn exporter(reglages: &Reglages, categories: &[Categorie], liste: &[App]) -> String {
    format!(
        "{ENTETE}\n{REGLAGES}\n{}{CATEGORIES}\n{}{APPS}\n{}",
        reglages.serialiser(),
        apps::serialiser_categories(categories),
        apps::serialiser(liste)
    )
}

/// Lit un fichier exporté. None si ce n'est pas une sauvegarde Orbite.
pub fn importer(texte: &str) -> Option<(Reglages, Vec<Categorie>, Vec<App>)> {
    let texte = texte.trim_start_matches('\u{feff}');
    let mut lignes = texte.lines();
    if lignes.next()?.trim() != ENTETE {
        return None;
    }
    let (mut r, mut c, mut a) = (String::new(), String::new(), String::new());
    let mut courant: Option<&mut String> = None;
    for ligne in lignes {
        match ligne.trim_end() {
            REGLAGES => courant = Some(&mut r),
            CATEGORIES => courant = Some(&mut c),
            APPS => courant = Some(&mut a),
            autre => {
                if let Some(section) = courant.as_deref_mut() {
                    section.push_str(autre);
                    section.push('\n');
                }
            }
        }
    }
    let mut reglages = Reglages::defaut();
    reglages.analyser(&r);
    Some((reglages, apps::analyser_categories(&c), apps::analyser(&a)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reglages::Raccourci;

    #[test]
    fn aller_retour_complet() {
        let mut reglages = Reglages::defaut();
        reglages.opacite = 70;
        reglages.accent = Some(0xEC4899);
        let categories = vec![
            Categorie { nom: "Jeux".into(), repliee: true, cachee: false },
            Categorie { nom: "Privée".into(), repliee: false, cachee: true },
        ];
        let mut a = App::nouvelle("C:\\a\\brave.exe");
        a.categorie = "Jeux".into();
        a.icone_perso = "C:\\x\\app_1.png".into();
        a.raccourci = Raccourci::nouveau(true, false, false, 0x31);
        let texte = exporter(&reglages, &categories, &[a, App::nouvelle("D:\\b\\jeu.exe")]);
        let (r, c, l) = importer(&texte).unwrap();
        assert_eq!(r.opacite, 70);
        assert_eq!(r.accent, Some(0xEC4899));
        assert_eq!(c, categories);
        assert_eq!(l.len(), 2);
        assert_eq!((l[0].categorie.as_str(), l[0].icone_perso.as_str()), ("Jeux", "C:\\x\\app_1.png"));
        assert_eq!(l[0].raccourci.libelle(), "Ctrl + 1");
        assert_eq!(l[1].chemin, "D:\\b\\jeu.exe");
    }

    #[test]
    fn fichier_invalide_refuse() {
        assert!(importer("n'importe quoi").is_none());
        assert!(importer("").is_none());
    }
}
