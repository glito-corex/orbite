//! Applications reliées à Orbite (Brave, un jeu, n'importe quel .exe / raccourci).
//! Module 100 % Rust (aucun appel Windows) : modèle, sauvegarde et tests.
//!
//! Format de `%APPDATA%\Orbite\apps.ini` : une application par ligne, « nom<TAB>chemin<TAB>catégorie<TAB>icône<TAB>raccourci »
//! (catégorie vide = sans catégorie). Les catégories sont dans `categories.ini` :
//! « nom<TAB>repliée<TAB>cachée » (0 / 1), dans l'ordre d'affichage.

use std::fs;
use std::io::Read;

use crate::reglages::{Raccourci, Reglages};

/// Taille maximale acceptée pour le fichier des applications.
const TAILLE_MAX_FICHIER: u64 = 256 * 1024;
/// Nombre maximal d'applications (garde-fou contre un fichier absurde).
pub const MAX_APPS: usize = 200;

/// Icône déjà décodée : pixels ARGB **prémultipliés**.
pub struct Icone {
    pub pixels: Vec<u32>,
    pub largeur: i32,
    pub hauteur: i32,
}

/// Catégorie d'applications : un bloc avec titre sur l'accueil.
#[derive(Clone, PartialEq, Debug)]
pub struct Categorie {
    pub nom: String,
    /// Repliée d'un clic sur son titre (les apps sont masquées, mais restent trouvables par la recherche).
    pub repliee: bool,
    /// Cachée dans les paramètres : titre et apps disparaissent, la recherche ne les trouve plus.
    pub cachee: bool,
}

pub const MAX_CATEGORIES: usize = 30;
/// Nombre maximal de raccourcis proposés par l'ajout en lot.
pub const MAX_SCAN: usize = 300;
pub const LONGUEUR_MAX_NOM: usize = 30;

/// Élément cliquable de l'accueil.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Cible {
    App(usize),
    /// Case « + ».
    Ajout,
    /// Titre d'une catégorie (indice dans la liste des catégories).
    Entete(usize),
}

/// Découpage de l'accueil en blocs, de haut en bas.
#[derive(Clone, PartialEq, Debug)]
pub enum Bloc {
    Entete { categorie: usize, repliee: bool, nombre: usize },
    Grille(Vec<Cible>),
}

pub struct App {
    pub nom: String,
    pub chemin: String,
    /// Nom de la catégorie ; vide = sans catégorie.
    pub categorie: String,
    /// Vraie icône du programme (None = pastille colorée avec l'initiale).
    pub icone: Option<Icone>,
    /// Image choisie par l'utilisateur à la place de l'icône Windows (copie dans le dossier
    /// d'Orbite) ; vide = icône d'origine.
    pub icone_perso: String,
    /// Raccourci clavier qui lance cette app (fenêtre active).
    pub raccourci: Raccourci,
}

impl App {
    pub fn nouvelle(chemin: &str) -> Self {
        App {
            nom: nom_depuis_chemin(chemin),
            chemin: chemin.to_string(),
            categorie: String::new(),
            icone: None,
            icone_perso: String::new(),
            raccourci: Raccourci::AUCUN,
        }
    }
}

/// « C:\Program Files\Brave\brave.exe » → « Brave ».
pub fn nom_depuis_chemin(chemin: &str) -> String {
    let fichier = chemin.rsplit(['\\', '/']).next().unwrap_or(chemin);
    let base = match fichier.rfind('.') {
        Some(i) if i > 0 => &fichier[..i],
        _ => fichier,
    };
    let mut lettres = base.trim().chars();
    match lettres.next() {
        Some(premiere) => premiere.to_uppercase().collect::<String>() + lettres.as_str(),
        None => "Application".to_string(),
    }
}

/// Initiale affichée dans la pastille quand on n'a pas la vraie icône.
pub fn initiale(nom: &str) -> String {
    nom.chars().find(|c| !c.is_whitespace()).map(|c| c.to_uppercase().collect()).unwrap_or_default()
}

/// Indice stable (selon le nom) dans une palette de `taille` couleurs.
pub fn indice_couleur(nom: &str, taille: usize) -> usize {
    let mut h: u32 = 2166136261;
    for o in nom.bytes() {
        h = (h ^ o as u32).wrapping_mul(16777619);
    }
    h as usize % taille.max(1)
}

/// Format d'une ligne : `nom \t chemin \t catégorie \t icône perso \t raccourci`
/// (les trois derniers champs sont facultatifs : anciens fichiers toujours lisibles).
pub fn analyser(texte: &str) -> Vec<App> {
    let mut liste = Vec::new();
    for ligne in texte.lines() {
        let champs: Vec<&str> = ligne.split('\t').map(str::trim).collect();
        let [nom, chemin, ..] = champs[..] else { continue };
        if chemin.is_empty() {
            continue;
        }
        let nom = if nom.is_empty() { nom_depuis_chemin(chemin) } else { nom.to_string() };
        liste.push(App {
            nom,
            chemin: chemin.to_string(),
            categorie: champs.get(2).copied().unwrap_or("").to_string(),
            icone: None,
            icone_perso: champs.get(3).copied().unwrap_or("").to_string(),
            raccourci: champs.get(4).and_then(|t| Raccourci::analyser(t)).unwrap_or(Raccourci::AUCUN),
        });
        if liste.len() >= MAX_APPS {
            break;
        }
    }
    liste
}

pub fn serialiser(apps: &[App]) -> String {
    let mut sortie = String::new();
    for a in apps {
        // Une tabulation ou un saut de ligne casserait le format : on les remplace.
        let propre = |t: &str| t.replace(['\t', '\r', '\n'], " ");
        sortie.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\n",
            propre(&a.nom),
            propre(&a.chemin),
            propre(&a.categorie),
            propre(&a.icone_perso),
            a.raccourci.serialiser()
        ));
    }
    sortie
}

/// Nom de fichier (stable) de la copie de l'icône personnalisée d'une app.
pub fn nom_fichier_icone(chemin_app: &str, extension: &str) -> String {
    let mut h: u32 = 2166136261;
    for o in chemin_app.to_lowercase().bytes() {
        h = (h ^ o as u32).wrapping_mul(16777619);
    }
    let extension: String = extension.chars().filter(|c| c.is_ascii_alphanumeric()).take(5).collect();
    format!("app_{h:08x}.{}", if extension.is_empty() { "png".to_string() } else { extension.to_lowercase() })
}

/// Dossiers du menu Démarrer (commun à tous les utilisateurs + celui de l'utilisateur).
pub fn dossiers_menu_demarrer() -> Vec<std::path::PathBuf> {
    let mut dossiers = Vec::new();
    for variable in ["PROGRAMDATA", "APPDATA"] {
        if let Some(base) = std::env::var_os(variable) {
            let mut d = std::path::PathBuf::from(base);
            d.push("Microsoft");
            d.push("Windows");
            d.push("Start Menu");
            d.push("Programs");
            dossiers.push(d);
        }
    }
    dossiers
}

/// Cherche les raccourcis (.lnk) dans ces dossiers : (nom, chemin), triés, sans doublon de nom,
/// sans désinstalleurs. N'est appelé que sur demande explicite de l'utilisateur.
pub fn scanner_dossiers(dossiers: &[std::path::PathBuf]) -> Vec<(String, String)> {
    fn parcourir(dossier: &std::path::Path, profondeur: u32, sortie: &mut Vec<(String, String)>) {
        if profondeur > 5 || sortie.len() >= 2000 {
            return;
        }
        let Ok(entrees) = fs::read_dir(dossier) else { return };
        for entree in entrees.flatten() {
            let chemin = entree.path();
            if chemin.is_dir() {
                parcourir(&chemin, profondeur + 1, sortie);
            } else if chemin.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
                let Some(nom) = chemin.file_stem().map(|n| n.to_string_lossy().into_owned()) else { continue };
                let minuscule = nom.to_lowercase();
                if ["uninstall", "désinstall", "desinstall"].iter().any(|m| minuscule.contains(m)) {
                    continue;
                }
                sortie.push((nom, chemin.to_string_lossy().into_owned()));
            }
        }
    }
    let mut trouves = Vec::new();
    for dossier in dossiers {
        parcourir(dossier, 0, &mut trouves);
    }
    trouves.sort_by_key(|(nom, _)| nom.to_lowercase());
    trouves.dedup_by(|a, b| a.0.to_lowercase() == b.0.to_lowercase());
    trouves.truncate(MAX_SCAN);
    trouves
}

/// Nettoie un nom de catégorie (espaces, tabulations, longueur).
pub fn nom_categorie_valide(brut: &str) -> String {
    let propre: String = brut.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    propre.trim().chars().take(LONGUEUR_MAX_NOM).collect::<String>().trim().to_string()
}

pub fn analyser_categories(texte: &str) -> Vec<Categorie> {
    let mut liste: Vec<Categorie> = Vec::new();
    for ligne in texte.lines() {
        let mut champs = ligne.split('\t');
        let nom = nom_categorie_valide(champs.next().unwrap_or(""));
        if nom.is_empty() || liste.iter().any(|c| c.nom.eq_ignore_ascii_case(&nom)) {
            continue;
        }
        let drapeau = |c: Option<&str>| c.map(|v| v.trim() == "1").unwrap_or(false);
        let repliee = drapeau(champs.next());
        let cachee = drapeau(champs.next());
        liste.push(Categorie { nom, repliee, cachee });
        if liste.len() >= MAX_CATEGORIES {
            break;
        }
    }
    liste
}

pub fn serialiser_categories(categories: &[Categorie]) -> String {
    categories
        .iter()
        .map(|c| format!("{}\t{}\t{}\n", c.nom, u8::from(c.repliee), u8::from(c.cachee)))
        .collect()
}

/// Un nom de catégorie est-il déjà pris (sans tenir compte de la casse), hors catégorie `sauf` ?
pub fn nom_pris(categories: &[Categorie], nom: &str, sauf: Option<usize>) -> bool {
    categories.iter().enumerate().any(|(i, c)| Some(i) != sauf && c.nom.eq_ignore_ascii_case(nom))
}

/// Nom par défaut d'une nouvelle catégorie : « Catégorie 1 », « Catégorie 2 »…
pub fn nom_categorie_par_defaut(categories: &[Categorie]) -> String {
    (1..)
        .map(|n| format!("Catégorie {n}"))
        .find(|nom| !nom_pris(categories, nom, None))
        .unwrap_or_default()
}

/// Applique un renommage : met à jour la catégorie et les apps qui y sont rangées.
/// Retourne false si le nom est vide ou déjà pris.
pub fn renommer_categorie(categories: &mut [Categorie], apps: &mut [App], indice: usize, brut: &str) -> bool {
    let nom = nom_categorie_valide(brut);
    if indice >= categories.len() || nom.is_empty() || nom_pris(categories, &nom, Some(indice)) {
        return false;
    }
    let ancien = std::mem::replace(&mut categories[indice].nom, nom.clone());
    for a in apps.iter_mut().filter(|a| a.categorie == ancien) {
        a.categorie = nom.clone();
    }
    true
}

/// Supprime une catégorie : ses apps redeviennent « sans catégorie ».
pub fn supprimer_categorie(categories: &mut Vec<Categorie>, apps: &mut [App], indice: usize) {
    if indice >= categories.len() {
        return;
    }
    let supprimee = categories.remove(indice);
    for a in apps.iter_mut().filter(|a| a.categorie == supprimee.nom) {
        a.categorie.clear();
    }
}

fn categorie_de<'a>(categories: &'a [Categorie], app: &App) -> Option<(usize, &'a Categorie)> {
    if app.categorie.is_empty() {
        return None;
    }
    categories.iter().enumerate().find(|(_, c)| c.nom == app.categorie)
}

/// Une app est-elle masquée parce que sa catégorie est cachée ?
fn est_cachee(categories: &[Categorie], app: &App) -> bool {
    categorie_de(categories, app).map(|(_, c)| c.cachee).unwrap_or(false)
}

/// Apps dont le nom contient `requete` (sans tenir compte de la casse), hors catégories cachées.
pub fn correspondances(apps: &[App], categories: &[Categorie], requete: &str) -> Vec<usize> {
    let requete = requete.trim().to_lowercase();
    apps.iter()
        .enumerate()
        .filter(|(_, a)| !est_cachee(categories, a) && a.nom.to_lowercase().contains(&requete))
        .map(|(i, _)| i)
        .collect()
}

/// Plan de l'accueil. Recherche en cours : une seule grille des résultats (catégories repliées
/// comprises, catégories cachées exclues). Sinon : apps sans catégorie (+ case « + »), puis un bloc
/// par catégorie visible, avec sa grille si elle n'est pas repliée.
pub fn plan(apps: &[App], categories: &[Categorie], requete: &str, ajout: bool) -> Vec<Bloc> {
    if !requete.trim().is_empty() {
        let trouvees = correspondances(apps, categories, requete);
        return if trouvees.is_empty() {
            Vec::new()
        } else {
            vec![Bloc::Grille(trouvees.into_iter().map(Cible::App).collect())]
        };
    }
    let mut blocs = Vec::new();
    let mut libres: Vec<Cible> = apps
        .iter()
        .enumerate()
        .filter(|(_, a)| categorie_de(categories, a).is_none())
        .map(|(i, _)| Cible::App(i))
        .collect();
    if ajout {
        libres.push(Cible::Ajout);
    }
    if !libres.is_empty() {
        blocs.push(Bloc::Grille(libres));
    }
    for (c, categorie) in categories.iter().enumerate() {
        if categorie.cachee {
            continue;
        }
        let siennes: Vec<Cible> = apps
            .iter()
            .enumerate()
            .filter(|(_, a)| a.categorie == categorie.nom)
            .map(|(i, _)| Cible::App(i))
            .collect();
        blocs.push(Bloc::Entete { categorie: c, repliee: categorie.repliee, nombre: siennes.len() });
        if !categorie.repliee && !siennes.is_empty() {
            blocs.push(Bloc::Grille(siennes));
        }
    }
    blocs
}

/// Voisin de l'app `indice` dans la même catégorie (pour « Déplacer à gauche / droite »).
pub fn voisin(apps: &[App], indice: usize, vers_la_droite: bool) -> Option<usize> {
    let categorie = &apps.get(indice)?.categorie;
    if vers_la_droite {
        (indice + 1..apps.len()).find(|j| &apps[*j].categorie == categorie)
    } else {
        (0..indice).rev().find(|j| &apps[*j].categorie == categorie)
    }
}

pub fn charger_categories() -> Vec<Categorie> {
    let Some(mut chemin) = Reglages::chemin() else { return Vec::new() };
    chemin.push("categories.ini");
    let Ok(fichier) = fs::File::open(chemin) else { return Vec::new() };
    let mut octets = Vec::new();
    if fichier.take(TAILLE_MAX_FICHIER).read_to_end(&mut octets).is_err() {
        return Vec::new();
    }
    analyser_categories(String::from_utf8_lossy(&octets).trim_start_matches('\u{feff}'))
}

pub fn enregistrer_categories(categories: &[Categorie]) {
    let Some(mut dossier) = Reglages::chemin() else { return };
    let _ = fs::create_dir_all(&dossier);
    let mut final_ = dossier.clone();
    final_.push("categories.ini");
    dossier.push("categories.ini.tmp");
    if fs::write(&dossier, serialiser_categories(categories)).is_ok() && fs::rename(&dossier, &final_).is_err() {
        let _ = fs::remove_file(&dossier);
    }
}

pub fn charger() -> Vec<App> {
    let Some(mut chemin) = Reglages::chemin() else { return Vec::new() };
    chemin.push("apps.ini");
    let Ok(fichier) = fs::File::open(chemin) else { return Vec::new() };
    let mut octets = Vec::new();
    if fichier.take(TAILLE_MAX_FICHIER).read_to_end(&mut octets).is_err() {
        return Vec::new();
    }
    let texte = String::from_utf8_lossy(&octets);
    analyser(texte.trim_start_matches('\u{feff}'))
}

pub fn enregistrer(apps: &[App]) {
    let Some(mut dossier) = Reglages::chemin() else { return };
    let _ = fs::create_dir_all(&dossier);
    let mut final_ = dossier.clone();
    final_.push("apps.ini");
    dossier.push("apps.ini.tmp");
    // Écriture atomique : fichier temporaire puis renommage.
    if fs::write(&dossier, serialiser(apps)).is_ok() && fs::rename(&dossier, &final_).is_err() {
        let _ = fs::remove_file(&dossier);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ancien_format_et_nouveaux_champs() {
        let l = analyser("Brave\tC:\\b.exe\nJeu\tC:\\j.exe\tJeux\tC:\\i.png\tctrl+49\n");
        assert_eq!((l[0].categorie.as_str(), l[0].icone_perso.as_str()), ("", ""));
        assert!(l[0].raccourci.est_vide());
        assert_eq!((l[1].categorie.as_str(), l[1].icone_perso.as_str()), ("Jeux", "C:\\i.png"));
        assert_eq!(l[1].raccourci.libelle(), "Ctrl + 1");
    }

    #[test]
    fn scan_filtre_et_trie() {
        let base = std::env::temp_dir().join(format!("orbite_scan_{}", std::process::id()));
        let sous = base.join("Jeux");
        std::fs::create_dir_all(&sous).unwrap();
        for f in ["Zeta.lnk", "alpha.LNK", "Uninstall Zeta.lnk", "notes.txt"] {
            std::fs::write(base.join(f), "").unwrap();
        }
        std::fs::write(sous.join("Beta.lnk"), "").unwrap();
        std::fs::write(sous.join("zeta.lnk"), "").unwrap(); // doublon de nom
        let trouves = scanner_dossiers(&[base.clone()]);
        let noms: Vec<&str> = trouves.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(noms.len(), 3, "{noms:?}");
        assert_eq!(noms[0].to_lowercase(), "alpha");
        assert_eq!(noms[1], "Beta");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn nom_icone_stable() {
        assert_eq!(nom_fichier_icone("C:\\A.exe", "PNG"), nom_fichier_icone("c:\\a.exe", "png"));
        assert!(nom_fichier_icone("x", "").ends_with(".png"));
    }

    #[test]
    fn noms() {
        assert_eq!(nom_depuis_chemin("C:\\Program Files\\Brave\\brave.exe"), "Brave");
        assert_eq!(nom_depuis_chemin("D:/Jeux/gta v.lnk"), "Gta v");
        assert_eq!(nom_depuis_chemin("notepad"), "Notepad");
        assert_eq!(nom_depuis_chemin(""), "Application");
    }

    #[test]
    fn aller_retour() {
        let apps = vec![App::nouvelle("C:\\a b\\brave.exe"), App::nouvelle("D:\\Jeux\\jeu.exe")];
        let lu = analyser(&serialiser(&apps));
        assert_eq!(lu.len(), 2);
        assert_eq!((lu[0].nom.as_str(), lu[0].chemin.as_str()), ("Brave", "C:\\a b\\brave.exe"));
        assert_eq!(lu[1].chemin, "D:\\Jeux\\jeu.exe");
    }

    #[test]
    fn lignes_invalides_ignorees() {
        let lu = analyser("n'importe quoi\n\t\nA\t\n\tC:\\x.exe\n");
        assert_eq!(lu.len(), 1);
        assert_eq!(lu[0].nom, "X");
    }

    fn app(nom: &str, categorie: &str) -> App {
        let mut a = App::nouvelle(&format!("C:\\{nom}.exe"));
        a.nom = nom.into();
        a.categorie = categorie.into();
        a
    }

    fn categories() -> Vec<Categorie> {
        vec![
            Categorie { nom: "Jeux".into(), repliee: false, cachee: false },
            Categorie { nom: "Privée".into(), repliee: false, cachee: false },
        ]
    }

    #[test]
    fn categories_sauvegarde() {
        let mut c = categories();
        c[1].repliee = true;
        c[0].cachee = true;
        assert_eq!(analyser_categories(&serialiser_categories(&c)), c);
        // Doublons (casse ignorée) et noms vides ignorés.
        assert_eq!(analyser_categories("Jeux\t0\t0\njeux\t1\t1\n\t0\t0\n").len(), 1);
        let apps = vec![app("Roblox", "Jeux"), app("Chrome", "")];
        assert_eq!(analyser(&serialiser(&apps))[0].categorie, "Jeux");
        assert_eq!(analyser("A\tC:\\a.exe\n")[0].categorie, ""); // ancien format
    }

    #[test]
    fn plan_normal() {
        let apps = vec![app("Roblox", "Jeux"), app("Chrome", "Privée"), app("Brave", ""), app("Fortnite", "Jeux")];
        let p = plan(&apps, &categories(), "", true);
        assert_eq!(
            p,
            vec![
                Bloc::Grille(vec![Cible::App(2), Cible::Ajout]),
                Bloc::Entete { categorie: 0, repliee: false, nombre: 2 },
                Bloc::Grille(vec![Cible::App(0), Cible::App(3)]),
                Bloc::Entete { categorie: 1, repliee: false, nombre: 1 },
                Bloc::Grille(vec![Cible::App(1)]),
            ]
        );
    }

    #[test]
    fn plan_replie_et_cache() {
        let apps = vec![app("Roblox", "Jeux"), app("Chrome", "Privée")];
        let mut c = categories();
        c[0].repliee = true;
        c[1].cachee = true;
        // Repliée : seul le titre reste. Cachée : plus rien du tout.
        assert_eq!(plan(&apps, &c, "", false), vec![Bloc::Entete { categorie: 0, repliee: true, nombre: 1 }]);
    }

    #[test]
    fn recherche_repliee_oui_cachee_non() {
        let apps = vec![app("Roblox", "Jeux"), app("Chrome", "Privée"), app("Brave", "")];
        let mut c = categories();
        c[0].repliee = true; // repliée : trouvable
        c[1].cachee = true; // cachée : introuvable
        assert_eq!(correspondances(&apps, &c, "RO"), vec![0]);
        assert!(correspondances(&apps, &c, "chrome").is_empty());
        assert_eq!(plan(&apps, &c, " br ", true), vec![Bloc::Grille(vec![Cible::App(2)])]);
        assert!(plan(&apps, &c, "zzz", true).is_empty());
    }

    #[test]
    fn renommer_et_supprimer() {
        let mut apps = vec![app("Roblox", "Jeux"), app("Chrome", "Privée")];
        let mut c = categories();
        assert!(!renommer_categorie(&mut c, &mut apps, 0, "privée")); // déjà prise
        assert!(!renommer_categorie(&mut c, &mut apps, 0, "   "));
        assert!(renommer_categorie(&mut c, &mut apps, 0, "  Mes jeux "));
        assert_eq!(apps[0].categorie, "Mes jeux");
        supprimer_categorie(&mut c, &mut apps, 0);
        assert_eq!(apps[0].categorie, "");
        assert_eq!(c.len(), 1);
        assert_eq!(nom_categorie_par_defaut(&c), "Catégorie 1");
    }

    #[test]
    fn voisins_dans_la_meme_categorie() {
        let apps = vec![app("A", "Jeux"), app("B", ""), app("C", "Jeux"), app("D", "")];
        assert_eq!(voisin(&apps, 0, true), Some(2));
        assert_eq!(voisin(&apps, 2, false), Some(0));
        assert_eq!(voisin(&apps, 3, true), None);
    }

    #[test]
    fn couleur_stable() {
        assert_eq!(indice_couleur("Brave", 8), indice_couleur("Brave", 8));
        assert!(indice_couleur("Brave", 8) < 8);
        assert_eq!(initiale("  brave"), "B");
    }
}
