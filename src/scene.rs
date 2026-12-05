//! Scène complète (fond, hotbar, contenu, bordure) dessinée sur une `Surface`.
//! Aucun appel Windows : la même fonction sert au rendu opaque et au rendu translucide.

use crate::apps::{self, App, Categorie, Cible};
use crate::dessin::Surface;
use crate::fond::Fond;
use crate::hotbar::{self, Disposition, EtatVisuel};
use crate::icones;
use crate::page_reglages::{self, Contexte, Controle, Section};
use crate::reglages::{ModeFond, Palette, Reglages};

pub struct ParamsScene<'a> {
    pub reglages: &'a Reglages,
    pub palette: &'a Palette,
    pub fond: &'a Fond,
    pub disposition: &'a Disposition,
    pub visuel: &'a EtatVisuel,
    pub largeur: i32,
    pub hauteur: i32,
    pub defilement: i32,
    pub survol_page: Controle,
    pub appuye_page: Controle,
    pub erreur_image: bool,
    pub systeme_sombre: bool,
    pub titre: &'a str,
    pub section: Section,
    pub capture: Option<usize>,
    // Accueil : applications reliées.
    pub apps: &'a [App],
    pub categories: &'a [Categorie],
    /// Texte de la recherche (vide = pas de recherche en cours).
    pub requete: &'a str,
    /// Catégorie en cours de renommage dans les paramètres : (indice, texte tapé).
    pub edition: Option<(usize, &'a str)>,
    pub survol_case: Option<Cible>,
    pub appuye_case: Option<Cible>,
    pub defilement_accueil: i32,
    /// Glisser-déposer d'une app : (indice, x, y de la souris).
    pub glisse: Option<(usize, i32, i32)>,
    /// App en cours de renommage sur l'accueil : (indice, texte tapé).
    pub renommage_app: Option<(usize, &'a str, bool)>,
    /// Résultat de la recherche dans le menu Démarrer : (nom, chemin, coché).
    pub scan: &'a [(String, String, bool)],
}

/// Opacité des surfaces (hotbar, cartes) : suit l'opacité du fond mais reste lisible.
pub fn alpha_surfaces(reglages: &Reglages) -> f32 {
    reglages.opacite_f().max(0.35)
}

pub fn contexte_page<'a>(p: &'a ParamsScene<'a>) -> Contexte<'a> {
    Contexte {
        reglages: p.reglages,
        palette: p.palette,
        echelle: p.disposition.echelle,
        largeur: p.largeur,
        hauteur: p.hauteur,
        haut: p.disposition.hauteur(),
        defilement: p.defilement,
        survol: p.survol_page,
        appuye: p.appuye_page,
        image_chargee: p.fond.a_image(),
        nom_image: &p.fond.nom,
        erreur_image: p.erreur_image,
        systeme_sombre: p.systeme_sombre,
        section: p.section,
        capture: p.capture,
        categories: p.categories,
        edition: p.edition,
        alpha: alpha_surfaces(p.reglages),
        scan: p.scan,
    }
}

pub fn dessiner(surface: &mut Surface, p: &ParamsScene) {
    let (w, h) = (p.largeur, p.hauteur);
    let echelle = p.disposition.echelle;
    let opacite = p.reglages.opacite_f();
    let palette = p.palette;

    // 1. Fond.
    surface.effacer(0, 0, w, h);
    match p.reglages.fond {
        ModeFond::Couleur => {
            surface.remplir_a(0, 0, w, h, p.reglages.couleur.unwrap_or(palette.base), opacite);
        }
        ModeFond::Image => match p.fond.pret() {
            Some((pixels, pl, ph)) => surface.dessiner_pixels(pixels, pl, ph, opacite),
            None => surface.remplir_a(0, 0, w, h, p.reglages.couleur.unwrap_or(palette.base), opacite),
        },
        ModeFond::Transparent | ModeFond::Floute => {
            surface.remplir_a(0, 0, w, h, palette.base, opacite);
        }
    }

    // 2. Hotbar.
    hotbar::dessiner(surface, p.disposition, p.visuel, palette, alpha_surfaces(p.reglages), p.titre);

    // 3. Contenu sous la hotbar.
    let haut = p.disposition.hauteur();
    if p.visuel.parametres_ouverts {
        let contexte = contexte_page(p);
        let page = page_reglages::construire(&contexte);
        surface.clip = (0, haut, w, h);
        page_reglages::dessiner(surface, &page, &contexte);
        surface.reinitialiser_clip();
    } else {
        // Accueil : les applications reliées (clic = lancement) + le bouton « + ».
        surface.clip = (0, haut, w, h);
        let blocs = apps::plan(p.apps, p.categories, p.requete, p.reglages.afficher_ajout);
        let accueil = icones::cases_accueil(p.reglages, echelle, w, h, haut, &blocs, p.defilement_accueil);
        icones::dessiner_accueil(
            surface,
            p.apps,
            p.categories,
            &accueil,
            p.survol_case,
            p.appuye_case,
            p.renommage_app,
            p.reglages,
            palette,
            echelle,
        );
        // Application en cours de glissement : son icône suit la souris.
        if let Some((i, x, y)) = p.glisse {
            if let Some(app) = p.apps.get(i) {
                icones::dessiner_fantome(surface, app, x, y, p.reglages, echelle);
            }
        }
        // Recherche sans résultat.
        if !p.requete.trim().is_empty() && accueil.elements.is_empty() {
            let marge = (40.0 * echelle) as i32;
            let milieu = (haut + h) / 2;
            let demi = (30.0 * echelle) as i32;
            surface.texte(
                (marge, milieu - demi, w - marge, milieu + demi),
                "Aucune application trouvée.",
                palette.texte_discret,
                (14.0 * echelle) as i32,
                false,
                crate::dessin::Align::Centre,
                false,
            );
        }
        // Aucune application et pas de case « + » : on explique comment en ajouter.
        if accueil.elements.is_empty() && p.requete.trim().is_empty() && p.apps.is_empty() && !p.reglages.afficher_ajout {
            let raccourci = p.reglages.raccourcis[1];
            let texte = if raccourci.est_vide() {
                "Aucune application. Ouvre Paramètres › Écran d'accueil pour en ajouter.".to_string()
            } else {
                format!("Aucune application. Appuie sur {} pour en ajouter une.", raccourci.libelle())
            };
            let marge = (40.0 * echelle) as i32;
            let milieu = (haut + h) / 2;
            let demi = (30.0 * echelle) as i32;
            surface.texte(
                (marge, milieu - demi, w - marge, milieu + demi),
                &texte,
                palette.texte_discret,
                (14.0 * echelle) as i32,
                false,
                crate::dessin::Align::Centre,
                true,
            );
        }
        surface.reinitialiser_clip();
    }

    // 4. Contour de 1 px (pas quand la fenêtre est agrandie).
    if !p.visuel.agrandie {
        let b = palette.bordure;
        surface.remplir_a(0, 0, w, 1, b.rgb, b.a);
        surface.remplir_a(0, h - 1, w, h, b.rgb, b.a);
        surface.remplir_a(0, 1, 1, h - 1, b.rgb, b.a);
        surface.remplir_a(w - 1, 1, w, h - 1, b.rgb, b.a);
    }
}
