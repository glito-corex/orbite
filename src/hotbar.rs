//! Hotbar maison : boutons style macOS à gauche (fermer, réduire, agrandir),
//! bouton paramètres à droite, titre centré. Tout est dessiné à la main
//! et coloré par la palette du thème courant.

use crate::dessin::{Align, Surface};
use crate::reglages::{Palette, Reglages};

pub const HAUTEUR_HOTBAR: f32 = 38.0;
const RAYON_FEU: f32 = 6.0;
const ECART_FEUX: f32 = 20.0; // distance centre à centre
const CENTRE_PREMIER_FEU: f32 = 20.0; // depuis le bord gauche
const TAILLE_PARAMETRES: f32 = 28.0;
const MARGE_DROITE_PARAMETRES: f32 = 8.0;

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Bouton {
    Aucun,
    Fermer,
    Reduire,
    Agrandir,
    Parametres,
    /// Loupe : ouvre / ferme la barre de recherche.
    Recherche,
    /// Champ de saisie de la recherche (ne fait rien au clic, mais n'est pas la barre de titre).
    ChampRecherche,
}

/// Ordre des boutons de fenêtre ; ceux que l'utilisateur cache sont retirés (les autres se
/// recollent à gauche).
const FEUX: [Bouton; 3] = [Bouton::Fermer, Bouton::Reduire, Bouton::Agrandir];

pub struct EtatVisuel {
    pub survol: Bouton,
    pub appuye: Bouton,
    pub fenetre_active: bool,
    pub agrandie: bool,
    pub parametres_ouverts: bool,
    pub recherche_ouverte: bool,
    /// Texte tapé dans la recherche.
    pub requete: String,
}

impl EtatVisuel {
    fn enfonce(&self, bouton: Bouton) -> bool {
        self.appuye == bouton && self.survol == bouton
    }
}

pub struct Disposition {
    pub echelle: f32,
    pub largeur: i32,
    /// Boutons de fenêtre visibles, de gauche à droite.
    feux: Vec<Bouton>,
    /// Engrenage visible ?
    parametres: bool,
    /// Loupe visible ?
    recherche: bool,
    /// Champ de recherche déployé ?
    champ: bool,
}

impl Disposition {
    pub fn nouvelle(dpi: u32, largeur: i32, reglages: &Reglages) -> Self {
        // dpi == 0 donnerait une échelle nulle (divisions par zéro dans la mise en page).
        let dpi = if dpi == 0 { 96 } else { dpi };
        let feux = FEUX
            .iter()
            .copied()
            .filter(|b| match b {
                Bouton::Fermer => reglages.afficher_fermer,
                Bouton::Reduire => reglages.afficher_reduire,
                _ => reglages.afficher_agrandir,
            })
            .collect();
        Disposition {
            echelle: dpi as f32 / 96.0,
            largeur,
            feux,
            parametres: reglages.afficher_parametres,
            recherche: reglages.afficher_recherche,
            champ: false,
        }
    }

    /// Indique si le champ de recherche est déployé (il occupe alors de la place dans la barre).
    pub fn avec_champ(mut self, ouvert: bool) -> Self {
        self.champ = ouvert && self.recherche;
        self
    }

    pub fn hauteur(&self) -> i32 {
        (HAUTEUR_HOTBAR * self.echelle).round() as i32
    }

    fn centre_vertical(&self) -> f32 {
        self.hauteur() as f32 / 2.0
    }

    fn centre_feu(&self, indice: usize) -> (f32, f32) {
        (
            (CENTRE_PREMIER_FEU + ECART_FEUX * indice as f32) * self.echelle,
            self.centre_vertical(),
        )
    }

    fn centre_parametres(&self) -> (f32, f32) {
        (
            self.largeur as f32
                - (MARGE_DROITE_PARAMETRES + TAILLE_PARAMETRES / 2.0) * self.echelle,
            self.centre_vertical(),
        )
    }

    /// Centre de la loupe : juste à gauche de l'engrenage (ou à sa place s'il est caché).
    fn centre_recherche(&self) -> (f32, f32) {
        let decalage = if self.parametres { TAILLE_PARAMETRES + 4.0 } else { 0.0 };
        (
            self.largeur as f32 - (MARGE_DROITE_PARAMETRES + TAILLE_PARAMETRES / 2.0 + decalage) * self.echelle,
            self.centre_vertical(),
        )
    }

    /// Champ de recherche déployé à gauche de la loupe : (gauche, droite) en pixels, si la place suffit.
    fn champ_recherche(&self) -> Option<(f32, f32)> {
        if !self.champ {
            return None;
        }
        let e = self.echelle;
        let droite = self.centre_recherche().0 - (TAILLE_PARAMETRES / 2.0 + 6.0) * e;
        let debut_libre = (if self.feux.is_empty() {
            16.0
        } else {
            CENTRE_PREMIER_FEU + ECART_FEUX * (self.feux.len() - 1) as f32 + RAYON_FEU + 16.0
        }) * e;
        let gauche = (droite - 240.0 * e).max(debut_libre);
        if droite - gauche < 60.0 * e {
            None
        } else {
            Some((gauche, droite))
        }
    }

    /// Bouton situé sous le point (coordonnées client).
    pub fn bouton_a(&self, x: i32, y: i32) -> Bouton {
        let px = x as f32 + 0.5;
        let py = y as f32 + 0.5;
        let portee = (RAYON_FEU + 3.0) * self.echelle;
        for (indice, bouton) in self.feux.iter().enumerate() {
            let (cx, cy) = self.centre_feu(indice);
            if (px - cx).powi(2) + (py - cy).powi(2) <= portee * portee {
                return *bouton;
            }
        }
        if self.parametres {
            let (cx, cy) = self.centre_parametres();
            let demi = TAILLE_PARAMETRES / 2.0 * self.echelle;
            if (px - cx).abs() <= demi && (py - cy).abs() <= demi {
                return Bouton::Parametres;
            }
        }
        if self.recherche {
            let (cx, cy) = self.centre_recherche();
            let demi = TAILLE_PARAMETRES / 2.0 * self.echelle;
            if (px - cx).abs() <= demi && (py - cy).abs() <= demi {
                return Bouton::Recherche;
            }
        }
        if let Some((g, d)) = self.champ_recherche() {
            let demi_h = 13.0 * self.echelle;
            if px >= g && px < d && (py - self.centre_vertical()).abs() <= demi_h {
                return Bouton::ChampRecherche;
            }
        }
        Bouton::Aucun
    }

    /// Zone du titre, symétrique pour rester centré dans la fenêtre.
    fn zone_titre(&self) -> (i32, i32) {
        let gauche = if self.feux.is_empty() {
            16.0
        } else {
            CENTRE_PREMIER_FEU + ECART_FEUX * (self.feux.len() - 1) as f32 + RAYON_FEU + 16.0
        };
        let nombre_droite = usize::from(self.parametres) + usize::from(self.recherche);
        let droite = if nombre_droite == 0 {
            16.0
        } else {
            MARGE_DROITE_PARAMETRES + (TAILLE_PARAMETRES + 4.0) * nombre_droite as f32 - 4.0 + 16.0
        };
        let marge = (gauche.max(droite) * self.echelle) as i32;
        (marge, self.largeur - marge)
    }
}

/// Couleurs (fond, bordure, symbole) d'un feu tricolore façon macOS.
fn palette_feu(palette: &Palette, bouton: Bouton, colore: bool, enfonce: bool) -> (u32, u32, u32) {
    if !colore {
        return (palette.feu_inactif, palette.feu_inactif_bord, palette.feu_inactif_symbole);
    }
    match (bouton, enfonce) {
        (Bouton::Fermer, false) => (0xFF5F57, 0xE0443E, 0x4D0000),
        (Bouton::Fermer, true) => (0xBF4943, 0xA83832, 0x4D0000),
        (Bouton::Reduire, false) => (0xFEBC2E, 0xDEA123, 0x985712),
        (Bouton::Reduire, true) => (0xBF9123, 0xA67E1C, 0x985712),
        (_, false) => (0x28C840, 0x1AAB29, 0x0A6400),
        (_, true) => (0x1E9830, 0x178522, 0x0A6400),
    }
}

/// `alpha_surface` : opacité du fond de la barre (fenêtre translucide).
pub fn dessiner(
    surface: &mut Surface,
    disposition: &Disposition,
    etat: &EtatVisuel,
    palette: &Palette,
    alpha_surface: f32,
    titre: &str,
) {
    let largeur = disposition.largeur;
    let hauteur = disposition.hauteur();
    let echelle = disposition.echelle;

    surface.remplir_a(0, 0, largeur, hauteur, palette.hotbar.rgb, palette.hotbar.a * alpha_surface);
    surface.remplir_a(
        0,
        hauteur - 1,
        largeur,
        hauteur,
        palette.separation.rgb,
        palette.separation.a,
    );

    // Boutons macOS : les symboles apparaissent quand on survole le groupe.
    let groupe_survole = disposition.feux.contains(&etat.survol);
    let colore = etat.fenetre_active || groupe_survole;
    for (indice, bouton) in disposition.feux.iter().enumerate() {
        let (cx, cy) = disposition.centre_feu(indice);
        let (fond, bordure, symbole) = palette_feu(palette, *bouton, colore, etat.enfonce(*bouton));
        surface.cercle(cx, cy, RAYON_FEU * echelle, bordure);
        surface.cercle(cx, cy, RAYON_FEU * echelle - 0.7 * echelle, fond);
        if groupe_survole {
            dessiner_symbole(surface, *bouton, cx, cy, echelle, etat.agrandie, symbole);
        }
    }

    // Bouton paramètres (engrenage) en haut à droite.
    if disposition.parametres {
    let (cx, cy) = disposition.centre_parametres();
    let demi = TAILLE_PARAMETRES / 2.0 * echelle;
    if etat.enfonce(Bouton::Parametres) {
        surface.rectangle_arrondi_a(
            cx,
            cy,
            demi,
            demi,
            6.0 * echelle,
            palette.appuye.rgb,
            palette.appuye.a,
        );
    } else if etat.survol == Bouton::Parametres {
        surface.rectangle_arrondi_a(
            cx,
            cy,
            demi,
            demi,
            6.0 * echelle,
            palette.survol.rgb,
            palette.survol.a,
        );
    }
    let couleur_icone = if etat.parametres_ouverts {
        palette.accent
    } else if etat.fenetre_active {
        palette.icone_active
    } else {
        palette.icone_inactive
    };
    surface.engrenage(cx, cy, 8.5 * echelle, couleur_icone);
    }

    // Loupe + champ de recherche.
    if disposition.recherche {
        let (cx, cy) = disposition.centre_recherche();
        let demi = TAILLE_PARAMETRES / 2.0 * echelle;
        if etat.enfonce(Bouton::Recherche) {
            surface.rectangle_arrondi_a(cx, cy, demi, demi, 6.0 * echelle, palette.appuye.rgb, palette.appuye.a);
        } else if etat.survol == Bouton::Recherche {
            surface.rectangle_arrondi_a(cx, cy, demi, demi, 6.0 * echelle, palette.survol.rgb, palette.survol.a);
        }
        let couleur = if etat.recherche_ouverte {
            palette.accent
        } else if etat.fenetre_active {
            palette.icone_active
        } else {
            palette.icone_inactive
        };
        let r = 5.2 * echelle;
        surface.contour_arrondi(cx - 1.6 * echelle, cy - 1.6 * echelle, r, r, r, 1.7 * echelle, couleur, 1.0);
        surface.ligne(cx + 2.2 * echelle, cy + 2.2 * echelle, cx + 6.6 * echelle, cy + 6.6 * echelle, 1.9 * echelle, couleur);
    }
    if let Some((g, d)) = disposition.champ_recherche() {
        let cy = disposition.centre_vertical();
        let demi_h = 13.0 * echelle;
        surface.rectangle_arrondi_a(
            (g + d) / 2.0,
            cy,
            (d - g) / 2.0,
            demi_h,
            7.0 * echelle,
            palette.survol.rgb,
            palette.survol.a.max(0.12),
        );
        surface.contour_arrondi((g + d) / 2.0, cy, (d - g) / 2.0, demi_h, 7.0 * echelle, 1.2 * echelle, palette.accent, 0.9);
        let (texte, couleur) = if etat.requete.is_empty() {
            ("Rechercher une application…".to_string(), palette.texte_discret)
        } else {
            (format!("{}|", etat.requete), palette.titre_actif)
        };
        surface.texte(
            (g as i32 + (10.0 * echelle) as i32, (cy - demi_h) as i32, d as i32 - (8.0 * echelle) as i32, (cy + demi_h) as i32),
            &texte,
            couleur,
            (12.0 * echelle).round() as i32,
            false,
            Align::Gauche,
            false,
        );
    }

    // Titre centré (masqué pendant la recherche : le champ prend sa place).
    let (gauche, droite) = disposition.zone_titre();
    if droite > gauche && !disposition.champ {
        surface.texte(
            (gauche, 0, droite, hauteur),
            titre,
            if etat.fenetre_active { palette.titre_actif } else { palette.titre_inactif },
            (13.0 * echelle).round() as i32,
            false,
            Align::Centre,
            false,
        );
    }
}

fn dessiner_symbole(
    surface: &mut Surface,
    bouton: Bouton,
    cx: f32,
    cy: f32,
    echelle: f32,
    agrandie: bool,
    couleur: u32,
) {
    let epaisseur = 1.4 * echelle;
    match bouton {
        Bouton::Fermer => {
            let s = 2.3 * echelle;
            surface.ligne(cx - s, cy - s, cx + s, cy + s, epaisseur, couleur);
            surface.ligne(cx - s, cy + s, cx + s, cy - s, epaisseur, couleur);
        }
        Bouton::Reduire => {
            let s = 2.8 * echelle;
            surface.ligne(cx - s, cy, cx + s, cy, epaisseur, couleur);
        }
        Bouton::Agrandir => {
            // Deux triangles : flèches vers l'extérieur, ou vers l'intérieur si agrandie.
            let s = 3.2 * echelle;
            let d = 0.8 * echelle;
            let p = |x: f32, y: f32| (cx + x, cy + y);
            if !agrandie {
                surface.triangle(p(s + d, -s - d), p(-s + d, -s - d), p(s + d, s - d), couleur);
                surface.triangle(p(-s - d, s + d), p(-s - d, -s + d), p(s - d, s + d), couleur);
            } else {
                surface.triangle(p(-s + d, s - d), p(-s + d, -s - d), p(s + d, s - d), couleur);
                surface.triangle(p(s - d, -s + d), p(-s - d, -s + d), p(s - d, s + d), couleur);
            }
        }
        _ => {}
    }
}
