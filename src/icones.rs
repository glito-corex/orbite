//! Grille d'icônes d'exemple : sert d'aperçu dans les paramètres et de contenu
//! de démonstration (la page Paramètres), plus l'accueil avec les applications
//! reliées. Elle applique forme, taille des icônes
//! et taille des noms choisies dans les réglages.

use crate::apps::{App, Bloc, Categorie, Cible};
use crate::dessin::{Align, Rect4, Surface};
use crate::reglages::{Palette, Reglages};

pub const NOMS: [&str; 8] = [
    "Fichiers",
    "Musique",
    "Photos",
    "Messages",
    "Agenda",
    "Navigateur",
    "Notes",
    "Réglages",
];

pub const COULEURS: [(u32, u32); 8] = [
    (0x5AB0FF, 0x2563EB),
    (0xFF7A9C, 0xE11D48),
    (0xFFC857, 0xF59E0B),
    (0x6EE7A0, 0x16A34A),
    (0xFF9B6B, 0xEA580C),
    (0x7DD3FC, 0x0284C7),
    (0xFDE68A, 0xCA8A04),
    (0xB4A7F5, 0x7C3AED),
];

fn mise_a_echelle(valeur: f32, echelle: f32) -> i32 {
    (valeur * echelle).round() as i32
}

/// Taille (largeur, hauteur) d'une cellule de la grille, en pixels écran.
pub fn cellule(r: &Reglages, echelle: f32) -> (i32, i32) {
    let icone = mise_a_echelle(r.taille_icone as f32, echelle);
    let nom = mise_a_echelle(r.taille_nom as f32, echelle);
    let largeur = icone.max((nom as f32 * 7.0) as i32) + mise_a_echelle(24.0, echelle);
    let hauteur = icone + mise_a_echelle(10.0, echelle) + (nom as f32 * 1.5) as i32
        + mise_a_echelle(24.0, echelle);
    (largeur, hauteur)
}

/// Hauteur occupée par `nombre` icônes dans une zone de cette largeur.
pub fn hauteur(r: &Reglages, echelle: f32, largeur_zone: i32, nombre: usize) -> i32 {
    let (cl, ch) = cellule(r, echelle);
    let par_ligne = ((largeur_zone / cl).max(1) as usize).min(nombre.max(1));
    let lignes = nombre.div_ceil(par_ligne) as i32;
    lignes * ch
}

/// Dessine `nombre` icônes (max 8) dans `zone`. Retourne la hauteur utilisée.
pub fn dessiner(
    surface: &mut Surface,
    zone: Rect4,
    nombre: usize,
    r: &Reglages,
    palette: &Palette,
    echelle: f32,
    centrer: bool,
) -> i32 {
    let nombre = nombre.min(NOMS.len());
    if nombre == 0 {
        return 0;
    }
    let (cl, ch) = cellule(r, echelle);
    let largeur = zone.2 - zone.0;
    let par_ligne = ((largeur / cl).max(1) as usize).min(nombre);
    let lignes = nombre.div_ceil(par_ligne);
    let icone = mise_a_echelle(r.taille_icone as f32, echelle);
    let nom_px = mise_a_echelle(r.taille_nom as f32, echelle);

    for i in 0..nombre {
        let ligne = i / par_ligne;
        let colonne = i % par_ligne;
        let dans_ligne = if ligne == lignes - 1 { nombre - ligne * par_ligne } else { par_ligne };
        let total = dans_ligne as i32 * cl;
        let x0 = if centrer { zone.0 + (largeur - total) / 2 } else { zone.0 };
        let cx = x0 + colonne as i32 * cl + cl / 2;
        let haut = zone.1 + ligne as i32 * ch;
        let cy = haut + icone / 2;
        let demi = icone as f32 / 2.0;
        let (c_haut, c_bas) = COULEURS[i];

        surface.forme_icone(cx as f32, cy as f32, demi, r.forme, c_haut, c_bas);
        surface.texte(
            (cx - icone / 2, cy - icone / 2, cx + icone / 2, cy + icone / 2),
            &NOMS[i][..NOMS[i].chars().next().map_or(0, |c| c.len_utf8())],
            0xFFFFFF,
            (icone as f32 * 0.42) as i32,
            true,
            Align::Centre,
            false,
        );
        surface.texte(
            (
                cx - cl / 2,
                haut + icone + mise_a_echelle(10.0, echelle),
                cx + cl / 2,
                haut + icone + mise_a_echelle(10.0, echelle) + (nom_px as f32 * 1.5) as i32,
            ),
            NOMS[i],
            palette.texte,
            nom_px,
            false,
            Align::Centre,
            false,
        );
    }
    lignes as i32 * ch
}

// ───────────────────────────── Accueil : applications reliées ─────────────────────────────

/// Éléments de l'accueil avec leur zone : cases d'applications, case « + », titres de catégories.
pub struct Accueil {
    pub elements: Vec<(Cible, Rect4)>,
    /// Plus grand défilement possible (0 si tout tient dans la fenêtre).
    pub defilement_max: i32,
}

impl Accueil {
    /// Élément sous le point (coordonnées client).
    pub fn cible_a(&self, x: i32, y: i32) -> Option<Cible> {
        self.elements
            .iter()
            .find(|(_, c)| x >= c.0 && x < c.2 && y >= c.1 && y < c.3)
            .map(|(cible, _)| *cible)
    }
}

/// Hauteur d'un titre de catégorie.
fn hauteur_entete(echelle: f32) -> i32 {
    mise_a_echelle(40.0, echelle)
}

/// Disposition de l'accueil. Sert au dessin ET aux clics (même calcul).
/// `haut` = hauteur de la hotbar ; `blocs` vient de `apps::plan`.
pub fn cases_accueil(
    r: &Reglages,
    echelle: f32,
    largeur: i32,
    hauteur: i32,
    haut: i32,
    blocs: &[Bloc],
    defilement: i32,
) -> Accueil {
    let (cl, ch) = cellule(r, echelle);
    let marge = mise_a_echelle(40.0, echelle);
    let zone = (marge, haut + marge, largeur - marge, hauteur - marge);
    let largeur_zone = zone.2 - zone.0;
    let hauteur_zone = zone.3 - zone.1;
    let ecart_bloc = mise_a_echelle(6.0, echelle);
    let par_ligne_max = (largeur_zone / cl).max(1) as usize;

    // Hauteur totale (pour centrer verticalement quand il n'y a que des icônes, et pour défiler).
    let hauteur_bloc = |bloc: &Bloc| -> i32 {
        match bloc {
            Bloc::Entete { .. } => hauteur_entete(echelle),
            Bloc::Grille(cibles) => cibles.len().div_ceil(par_ligne_max.min(cibles.len()).max(1)) as i32 * ch + ecart_bloc,
        }
    };
    let total: i32 = blocs.iter().map(hauteur_bloc).sum();
    let a_des_titres = blocs.iter().any(|b| matches!(b, Bloc::Entete { .. }));

    let (decalage, defilement_max) = if total <= hauteur_zone {
        // Tout tient : sans titres, on garde le placement « haut de fenêtre » (au plus une cellule de marge).
        (if a_des_titres { 0 } else { ((hauteur_zone - total) / 2).max(0).min(ch) }, 0)
    } else {
        (0, total - hauteur_zone)
    };
    let defilement = defilement.clamp(0, defilement_max);

    let mut elements = Vec::new();
    let mut y = zone.1 + decalage - defilement;
    for (indice, bloc) in blocs.iter().enumerate() {
        match bloc {
            Bloc::Entete { categorie, .. } => {
                // Le titre s'adapte à ses apps : un peu plus large que leur première ligne,
                // jamais plus étroit qu'un minimum lisible, jamais plus large que la zone.
                let largeur_apps = match blocs.get(indice + 1) {
                    Some(Bloc::Grille(cibles)) => par_ligne_max.min(cibles.len()).max(1) as i32 * cl,
                    _ => 0,
                };
                let l = (largeur_apps + mise_a_echelle(48.0, echelle))
                    .max(mise_a_echelle(260.0, echelle))
                    .min(largeur_zone);
                let x0 = zone.0 + (largeur_zone - l) / 2;
                elements.push((Cible::Entete(*categorie), (x0, y, x0 + l, y + hauteur_entete(echelle))));
            }
            Bloc::Grille(cibles) => {
                let par_ligne = par_ligne_max.min(cibles.len()).max(1);
                let lignes = cibles.len().div_ceil(par_ligne);
                for (i, cible) in cibles.iter().enumerate() {
                    let ligne = i / par_ligne;
                    let colonne = i % par_ligne;
                    let dans_ligne = if ligne == lignes - 1 { cibles.len() - ligne * par_ligne } else { par_ligne };
                    let x0 = zone.0 + (largeur_zone - dans_ligne as i32 * cl) / 2;
                    let g = x0 + colonne as i32 * cl;
                    let h = y + ligne as i32 * ch;
                    elements.push((*cible, (g, h, g + cl, h + ch)));
                }
            }
        }
        y += hauteur_bloc(bloc);
    }
    Accueil { elements, defilement_max }
}

fn rayon_forme(forme: crate::reglages::Forme, demi: f32) -> f32 {
    match forme {
        crate::reglages::Forme::Rond => demi,
        crate::reglages::Forme::Carre => demi * 0.16,
        crate::reglages::Forme::Squircle => demi * 0.42,
    }
}

/// Icône d'une application qu'on est en train de glisser, centrée sur (x, y).
pub fn dessiner_fantome(surface: &mut Surface, app: &App, x: i32, y: i32, r: &Reglages, echelle: f32) {
    let icone = mise_a_echelle(r.taille_icone as f32, echelle);
    let (cx, cy) = (x as f32, y as f32);
    if let Some(ic) = app.icone.as_ref() {
        surface.icone_argb(cx, cy, icone as f32 * 1.1, &ic.pixels, ic.largeur, ic.hauteur, r.forme);
    } else {
        let (c_haut, c_bas) = COULEURS[crate::apps::indice_couleur(&app.nom, COULEURS.len())];
        surface.forme_icone(cx, cy, icone as f32 * 0.55, r.forme, c_haut, c_bas);
    }
}

/// Dessine les titres de catégories, les applications et le bouton « + ».
#[allow(clippy::too_many_arguments)]
pub fn dessiner_accueil(
    surface: &mut Surface,
    apps: &[App],
    categories: &[Categorie],
    accueil: &Accueil,
    survol: Option<Cible>,
    appuye: Option<Cible>,
    renommage: Option<(usize, &str, bool)>,
    r: &Reglages,
    palette: &Palette,
    echelle: f32,
) {
    let icone = mise_a_echelle(r.taille_icone as f32, echelle);
    let nom_px = mise_a_echelle(r.taille_nom as f32, echelle);
    let demi = icone as f32 / 2.0;

    for (cible, case) in accueil.elements.iter() {
        let case = *case;
        // Titre de catégorie : chevron, nom, nombre d'apps, trait de séparation.
        if let Cible::Entete(c) = cible {
            let Some(categorie) = categories.get(*c) else { continue };
            let nombre = apps.iter().filter(|a| a.categorie == categorie.nom).count();
            let hauteur = case.3 - case.1;
            let cy = case.1 as f32 + hauteur as f32 * 0.45;
            if survol == Some(*cible) {
                let teinte = if appuye == Some(*cible) { palette.appuye } else { palette.survol };
                surface.rectangle_arrondi_a(
                    (case.0 + case.2) as f32 / 2.0,
                    cy,
                    (case.2 - case.0) as f32 / 2.0,
                    hauteur as f32 * 0.4,
                    8.0 * echelle,
                    teinte.rgb,
                    teinte.a,
                );
            }
            let cx = case.0 as f32 + 16.0 * echelle;
            let s = 4.5 * echelle;
            if categorie.repliee {
                surface.triangle((cx - s * 0.6, cy - s), (cx - s * 0.6, cy + s), (cx + s, cy), palette.texte_discret);
            } else {
                surface.triangle((cx - s, cy - s * 0.6), (cx + s, cy - s * 0.6), (cx, cy + s), palette.texte_discret);
            }
            let texte = if categorie.repliee { format!("{}  ({})", categorie.nom, nombre) } else { categorie.nom.clone() };
            surface.texte(
                (case.0 + mise_a_echelle(32.0, echelle), cy as i32 - hauteur / 3, case.2, cy as i32 + hauteur / 3),
                &texte,
                palette.texte,
                (nom_px as f32 * 1.2) as i32,
                true,
                Align::Gauche,
                false,
            );
            let y_trait = case.3 - mise_a_echelle(4.0, echelle);
            surface.remplir_a(case.0, y_trait, case.2, y_trait + 1.max(echelle as i32), palette.separation.rgb, palette.separation.a.max(0.25));
            continue;
        }

        let cx = (case.0 + case.2) / 2;
        let haut = case.1;
        let cy = haut + icone / 2;
        let bas_texte = haut + icone + mise_a_echelle(10.0, echelle) + (nom_px as f32 * 1.5) as i32;

        // Fond de survol / d'appui.
        if survol == Some(*cible) {
            let teinte = if appuye == Some(*cible) { palette.appuye } else { palette.survol };
            let pad = 8.0 * echelle;
            let l = (case.2 - case.0) as f32 / 2.0 - 2.0 * echelle;
            let h_demi = (bas_texte - haut) as f32 / 2.0 + pad;
            surface.rectangle_arrondi_a(
                cx as f32,
                (haut + bas_texte) as f32 / 2.0,
                l,
                h_demi,
                12.0 * echelle,
                teinte.rgb,
                teinte.a,
            );
        }

        let (nom, ajout) = match cible {
            Cible::App(i) => match apps.get(*i) {
                Some(app) => (app.nom.as_str(), false),
                None => continue,
            },
            _ => ("Ajouter", true),
        };

        if ajout {
            // Bouton « + » : contour de la forme choisie et croix au centre.
            let trait_ = 2.0 * echelle;
            surface.contour_arrondi(
                cx as f32,
                cy as f32,
                demi,
                demi,
                rayon_forme(r.forme, demi),
                trait_,
                palette.texte_discret,
                0.9,
            );
            let s = demi * 0.34;
            surface.ligne(cx as f32 - s, cy as f32, cx as f32 + s, cy as f32, trait_ * 1.2, palette.texte_discret);
            surface.ligne(cx as f32, cy as f32 - s, cx as f32, cy as f32 + s, trait_ * 1.2, palette.texte_discret);
        } else if let Some(ic) = apps.get(match cible { Cible::App(i) => *i, _ => 0 }).and_then(|a| a.icone.as_ref()) {
            surface.icone_argb(cx as f32, cy as f32, icone as f32, &ic.pixels, ic.largeur, ic.hauteur, r.forme);
        } else {
            // Pas d'icône récupérable : pastille colorée avec l'initiale.
            let (c_haut, c_bas) = COULEURS[crate::apps::indice_couleur(nom, COULEURS.len())];
            surface.forme_icone(cx as f32, cy as f32, demi, r.forme, c_haut, c_bas);
            surface.texte(
                (cx - icone / 2, cy - icone / 2, cx + icone / 2, cy + icone / 2),
                &crate::apps::initiale(nom),
                0xFFFFFF,
                (icone as f32 * 0.42) as i32,
                true,
                Align::Centre,
                false,
            );
        }

        // Renommage en cours : le nom devient un champ de saisie (curseur à la fin, fin du texte visible).
        let saisie = match (cible, renommage) {
            (Cible::App(i), Some((j, texte, curseur))) if *i == j => {
                let n = texte.chars().count();
                let visible: String = if n > 16 { texte.chars().skip(n - 15).collect() } else { texte.to_string() };
                Some(format!("{}{}{}", if n > 16 { "…" } else { "" }, visible, if curseur { "|" } else { "" }))
            }
            _ => None,
        };
        if saisie.is_some() {
            let centre_y = (haut + icone + mise_a_echelle(10.0, echelle) + bas_texte) as f32 / 2.0;
            let demi_l = (case.2 - case.0) as f32 / 2.0 - 2.0 * echelle;
            let demi_h = (bas_texte - haut - icone - mise_a_echelle(10.0, echelle)) as f32 / 2.0 + 3.0 * echelle;
            surface.contour_arrondi(cx as f32, centre_y, demi_l, demi_h, 6.0 * echelle, 1.5 * echelle, palette.texte_discret, 0.9);
        }
        surface.texte(
            (
                case.0 + mise_a_echelle(4.0, echelle),
                haut + icone + mise_a_echelle(10.0, echelle),
                case.2 - mise_a_echelle(4.0, echelle),
                bas_texte,
            ),
            saisie.as_deref().unwrap_or(nom),
            if ajout { palette.texte_discret } else { palette.texte },
            nom_px,
            false,
            Align::Centre,
            false,
        );
    }
}
