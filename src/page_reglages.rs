//! Page « Paramètres » plein fenêtre : barre latérale (sections) + cartes de réglages.
//!
//! Le même calcul de mise en page sert au dessin ET aux clics : `construire`
//! produit la liste des zones cliquables (`elements`) et des opérations de dessin (`ops`).
//! Module sans appel Windows.

use crate::apps::Categorie;
use crate::dessin::{Align, Rect4, Surface};
use crate::icones;
use crate::reglages::{
    Bascule, ACTIONS, COULEURS_ACCENT, ModeFond, Forme, Palette, Reglages, Teinte, Theme, COULEURS_FOND, ICONE_MAX, ICONE_MIN,
    NOM_MAX, NOM_MIN, OPACITE_MAX, OPACITE_MIN,
};

/// Sections de la page Paramètres (barre latérale).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Section {
    /// Thème, fond d'écran, opacité.
    Apparence,
    /// Forme et taille des icônes.
    Icones,
    /// Boutons de la barre du haut et de la fenêtre.
    Boutons,
    Categories,
    Raccourcis,
    /// Fenêtre, démarrage, ajout d'applications.
    General,
    APropos,
    /// Ajout en lot depuis le menu Démarrer (ouverte par un bouton de Général, absente du menu).
    Scan,
}

/// Valeur de `Contexte::capture` quand c'est le raccourci global qui attend une combinaison.
pub const CAPTURE_GLOBAL: usize = 99;

/// Groupes de la barre latérale : (titre du groupe, sections).
const NAVIGATION: [(&str, &[(Section, &str)]); 3] = [
    (
        "Personnaliser",
        &[(Section::Apparence, "Apparence"), (Section::Icones, "Icônes"), (Section::Boutons, "Boutons")],
    ),
    ("Organiser", &[(Section::Categories, "Catégories"), (Section::Raccourcis, "Raccourcis")]),
    ("Système", &[(Section::General, "Général"), (Section::APropos, "À propos")]),
];

impl Section {
    /// (fil d'Ariane, titre, sous-titre) de l'en-tête de la page.
    fn titres(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Section::Apparence => (
                "Paramètres  ›  Personnaliser",
                "Apparence",
                "Thème, fond d'écran et transparence de la fenêtre.",
            ),
            Section::Icones => (
                "Paramètres  ›  Personnaliser",
                "Icônes",
                "Forme et taille des icônes de tes applications.",
            ),
            Section::Boutons => (
                "Paramètres  ›  Personnaliser",
                "Boutons",
                "Choisis ce qui s'affiche dans la barre du haut.",
            ),
            Section::Categories => (
                "Paramètres  ›  Organiser",
                "Catégories",
                "Range tes applications en blocs avec un titre.",
            ),
            Section::Raccourcis => (
                "Paramètres  ›  Organiser",
                "Raccourcis",
                "Pilote Orbite au clavier.",
            ),
            Section::General => (
                "Paramètres  ›  Système",
                "Général",
                "Fenêtre, démarrage avec Windows et ajout d'applications.",
            ),
            Section::APropos => ("Paramètres  ›  Système", "À propos", "Informations sur Orbite."),
            Section::Scan => (
                "Paramètres  ›  Système  ›  Général",
                "Ajout en lot",
                "Choisis les applications du menu Démarrer à ajouter à Orbite.",
            ),
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Controle {
    Aucun,
    Fermer,
    Section(Section),
    /// Indice de l'action (voir `ACTIONS`) dont on veut changer le raccourci.
    Raccourci(usize),
    RaccourcisReinit,
    /// Raccourci global (afficher / cacher Orbite depuis n'importe où).
    RaccourciGlobal,
    /// Couleur d'accent : 0 = celle du thème, 1.. = COULEURS_ACCENT[i - 1].
    Accent(usize),
    ConfigExporter,
    ConfigImporter,
    /// Lance la recherche dans le menu Démarrer (action explicite de l'utilisateur).
    ScanLancer,
    ScanCoche(usize),
    /// Tout cocher (true) / tout décocher (false).
    ScanTout(bool),
    ScanAjouter,
    ScanAnnuler,
    /// Interrupteur afficher / cacher un bouton.
    Bascule(Bascule),
    /// Ouvre le sélecteur d'application (utile quand la case « + » est cachée).
    AjouterApp,
    CategorieNouvelle,
    /// Clic sur le nom : renommer.
    CategorieNom(usize),
    /// Interrupteur « cachée ».
    CategorieCachee(usize),
    CategorieHaut(usize),
    CategorieBas(usize),
    CategorieSupprimer(usize),
    Fond(ModeFond),
    /// 0 = couleur du thème, 1.. = COULEURS_FOND[i - 1]
    Pastille(usize),
    ImageChoisir,
    ImageRetirer,
    Theme(Theme),
    Opacite,
    Forme(Forme),
    TailleIcone,
    TailleNom,
}

impl Controle {
    pub fn est_curseur(self) -> bool {
        matches!(self, Controle::Opacite | Controle::TailleIcone | Controle::TailleNom)
    }
}

pub struct Element {
    pub id: Controle,
    pub rect: Rect4,
}

pub enum Op {
    Remplir(Rect4, u32, f32),
    Rect { r: Rect4, rayon: f32, rgb: u32, a: f32 },
    Contour { r: Rect4, rayon: f32, ep: f32, rgb: u32, a: f32 },
    Texte { r: Rect4, texte: String, rgb: u32, px: i32, gras: bool, align: Align, multi: bool },
    Cercle { cx: f32, cy: f32, rayon: f32, rgb: u32 },
    Ligne { x0: f32, y0: f32, x1: f32, y1: f32, ep: f32, rgb: u32 },
    Icones { zone: Rect4, nombre: usize, centrer: bool },
    Clip(Rect4),
    SansClip,
}

pub struct Page {
    pub elements: Vec<Element>,
    pub ops: Vec<Op>,
    pub defilement: i32,
    pub defilement_max: i32,
    hauteur_totale: i32,
}

impl Page {
    pub fn rect_de(&self, id: Controle) -> Option<Rect4> {
        self.elements.iter().find(|e| e.id == id).map(|e| e.rect)
    }

    pub fn controle_a(&self, x: i32, y: i32) -> Controle {
        for e in self.elements.iter().rev() {
            if x >= e.rect.0 && x < e.rect.2 && y >= e.rect.1 && y < e.rect.3 {
                return e.id;
            }
        }
        Controle::Aucun
    }
}

pub struct Contexte<'a> {
    pub reglages: &'a Reglages,
    pub palette: &'a Palette,
    pub echelle: f32,
    pub largeur: i32,
    pub hauteur: i32,
    /// Hauteur de la hotbar (la page commence juste en dessous).
    pub haut: i32,
    pub defilement: i32,
    pub survol: Controle,
    pub appuye: Controle,
    pub image_chargee: bool,
    pub nom_image: &'a str,
    pub erreur_image: bool,
    pub systeme_sombre: bool,
    pub section: Section,
    /// Raccourci en cours de saisie (attend une combinaison de touches).
    pub capture: Option<usize>,
    pub categories: &'a [Categorie],
    /// Catégorie en cours de renommage : (indice, texte tapé).
    pub edition: Option<(usize, &'a str)>,
    /// Opacité appliquée aux surfaces (barre latérale, cartes).
    pub alpha: f32,
    /// Résultat de la recherche dans le menu Démarrer : (nom, chemin, coché).
    pub scan: &'a [(String, String, bool)],
}

/// Fraction (0.0 à 1.0) correspondant à la position x sur la zone d'un curseur.
pub fn fraction_curseur(rect: Rect4, x: i32, echelle: f32) -> f32 {
    let marge = (9.0 * echelle).round();
    let largeur = (rect.2 - rect.0) as f32 - 2.0 * marge;
    if largeur <= 0.0 {
        return 0.0;
    }
    ((x as f32 - rect.0 as f32 - marge) / largeur).clamp(0.0, 1.0)
}

pub fn valeur_curseur(id: Controle, fraction: f32) -> i32 {
    let (min, max) = match id {
        Controle::Opacite => (OPACITE_MIN, OPACITE_MAX),
        Controle::TailleIcone => (ICONE_MIN, ICONE_MAX),
        _ => (NOM_MIN, NOM_MAX),
    };
    min + (fraction * (max - min) as f32).round() as i32
}

// ───────────────────────────── Construction ─────────────────────────────

struct B<'a, 'b> {
    c: &'b Contexte<'a>,
    ops: Vec<Op>,
    els: Vec<Element>,
    vue: Rect4,
}

impl B<'_, '_> {
    fn px(&self, v: f32) -> i32 {
        (v * self.c.echelle).round() as i32
    }

    fn element(&mut self, id: Controle, mut r: Rect4, defile: bool) {
        if defile {
            r.1 = r.1.max(self.vue.1);
            r.3 = r.3.min(self.vue.3);
            if r.3 <= r.1 {
                return;
            }
        }
        self.els.push(Element { id, rect: r });
    }

    fn rect(&mut self, r: Rect4, rayon: f32, t: Teinte, facteur: f32) {
        self.ops.push(Op::Rect { r, rayon: rayon * self.c.echelle, rgb: t.rgb, a: t.a * facteur });
    }

    fn contour(&mut self, r: Rect4, rayon: f32, ep: f32, t: Teinte, facteur: f32) {
        self.ops.push(Op::Contour {
            r,
            rayon: rayon * self.c.echelle,
            ep: (ep * self.c.echelle).max(1.0),
            rgb: t.rgb,
            a: t.a * facteur,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn texte(&mut self, r: Rect4, texte: &str, rgb: u32, taille: f32, gras: bool, align: Align, multi: bool) {
        let px = self.px(taille);
        self.ops.push(Op::Texte { r, texte: texte.to_string(), rgb, px, gras, align, multi });
    }

    fn survole(&self, id: Controle) -> bool {
        self.c.survol == id
    }

    fn enfonce(&self, id: Controle) -> bool {
        self.c.appuye == id && self.c.survol == id
    }

    /// Fond d'une carte (rectangle arrondi + liseré).
    fn carte(&mut self, l: i32, r: i32, y: i32, h: i32) {
        let p = self.c.palette;
        self.rect((l, y, r, y + h), 12.0, p.carte, self.c.alpha);
        self.contour((l, y, r, y + h), 12.0, 1.0, p.carte_bord, 1.0);
    }

    /// Titre d'un groupe de cartes (petit texte gras au-dessus de la carte). Retourne le y suivant.
    fn groupe(&mut self, g: &Geo, y: i32, titre: &str) -> i32 {
        let p = self.c.palette;
        let h = self.px(20.0);
        self.texte((g.col_l + self.px(4.0), y, g.col_r, y + h), titre, p.texte_discret, 12.0, true, Align::Gauche, false);
        y + h + self.px(8.0)
    }

    /// Ferme une carte commencée en `y0` (contenu arrêté à `bas`) : dessine son fond SOUS le
    /// contenu et retourne le y du groupe suivant.
    fn fin_carte(&mut self, g: &Geo, marqueur: usize, y0: i32, bas: i32) -> i32 {
        carte_dessous(self, marqueur, g.col_l, g.col_r, y0, bas - y0);
        bas + g.ecart
    }

    /// Nombre de lignes estimé d'un texte de 12 px dans `largeur` pixels.
    fn lignes_estimees(&self, texte: &str, largeur: i32) -> i32 {
        let par_ligne = ((largeur as f32) / (6.6 * self.c.echelle)).max(8.0) as usize;
        texte.chars().count().div_ceil(par_ligne).max(1) as i32
    }

    /// Hauteur d'une rangée de réglage (titre + description éventuelle) ; `reserve` = largeur
    /// prise à droite par le contrôle.
    fn hauteur_rangee(&self, g: &Geo, desc: &str, reserve: i32) -> i32 {
        if desc.is_empty() {
            return self.px(50.0);
        }
        let largeur = (g.ir - g.il) - reserve - self.px(20.0);
        self.px(44.0) + self.px(17.0) * self.lignes_estimees(desc, largeur)
    }

    /// Textes d'une rangée : titre, description et liseré de séparation en haut.
    #[allow(clippy::too_many_arguments)]
    fn rangee_texte(&mut self, g: &Geo, y: i32, h: i32, titre: &str, desc: &str, reserve: i32, trait_haut: bool) {
        let p = self.c.palette;
        if trait_haut {
            self.ops.push(Op::Remplir((g.il, y, g.ir, y + 1), p.separation.rgb, p.separation.a.max(0.25)));
        }
        let x0 = g.il + self.px(8.0);
        let x1 = g.ir - reserve - self.px(12.0);
        if desc.is_empty() {
            self.texte((x0, y, x1, y + h), titre, p.texte, 14.0, false, Align::Gauche, false);
        } else {
            self.texte((x0, y + self.px(10.0), x1, y + self.px(32.0)), titre, p.texte, 14.0, false, Align::Gauche, false);
            self.texte((x0, y + self.px(32.0), x1, y + h - self.px(4.0)), desc, p.texte_discret, 12.0, false, Align::Gauche, true);
        }
    }

    /// Rangée « titre / description ……… [interrupteur] » ; toute la rangée est cliquable.
    /// Retourne sa hauteur.
    #[allow(clippy::too_many_arguments)]
    fn rangee_interrupteur(&mut self, g: &Geo, y: i32, id: Controle, titre: &str, desc: &str, actif: bool, trait_haut: bool) -> i32 {
        let p = self.c.palette;
        let reserve = self.px(44.0 + 8.0);
        let h = self.hauteur_rangee(g, desc, reserve);
        let zone = (g.il, y + 1, g.ir, y + h);
        if self.enfonce(id) {
            self.rect(zone, 8.0, p.appuye, 1.0);
        } else if self.survole(id) {
            self.rect(zone, 8.0, p.survol, 1.0);
        }
        self.rangee_texte(g, y, h, titre, desc, reserve, trait_haut);
        self.piste_interrupteur(g.ir - self.px(8.0), y + h / 2, actif);
        self.element(id, zone, true);
        h
    }

    /// Rangée « titre / description ……… [bouton] ». Retourne sa hauteur.
    #[allow(clippy::too_many_arguments)]
    fn rangee_bouton(
        &mut self,
        g: &Geo,
        y: i32,
        id: Controle,
        titre: &str,
        desc: &str,
        libelle: &str,
        largeur_bouton: i32,
        primaire: bool,
        trait_haut: bool,
    ) -> i32 {
        let reserve = largeur_bouton + self.px(8.0);
        let h = self.hauteur_rangee(g, desc, reserve);
        self.rangee_texte(g, y, h, titre, desc, reserve, trait_haut);
        let hb = self.px(34.0);
        let x1 = g.ir - self.px(8.0);
        let haut = y + (h - hb) / 2;
        self.bouton((x1 - largeur_bouton, haut, x1, haut + hb), id, libelle, primaire);
        h
    }

    /// Contrôle segmenté. Retourne le y du bas.
    fn segments(&mut self, l: i32, r: i32, y: i32, items: &[(Controle, &str)], actif: Controle) -> i32 {
        let p = self.c.palette;
        let h = self.px(38.0);
        let inset = self.px(3.0);
        self.rect((l, y, r, y + h), 10.0, p.piste, 0.45);
        let n = items.len() as i32;
        let largeur = (r - l) / n;
        for (i, (id, nom)) in items.iter().enumerate() {
            let gauche = l + i as i32 * largeur;
            let droite = if i as i32 == n - 1 { r } else { gauche + largeur };
            let zone = (gauche, y, droite, y + h);
            let interieur = (gauche + inset, y + inset, droite - inset, y + h - inset);
            let selectionne = *id == actif;
            if selectionne {
                self.rect(interieur, 8.0, Teinte { rgb: p.accent, a: 1.0 }, 1.0);
            } else if self.enfonce(*id) {
                self.rect(interieur, 8.0, p.appuye, 1.0);
            } else if self.survole(*id) {
                self.rect(interieur, 8.0, p.survol, 1.0);
            }
            let couleur = if selectionne { p.accent_texte } else { p.texte };
            self.texte(zone, nom, couleur, 13.0, selectionne, Align::Centre, false);
            self.element(*id, zone, true);
        }
        y + h
    }

    /// Curseur avec libellé et valeur. Retourne le y du bas.
    #[allow(clippy::too_many_arguments)]
    fn curseur(&mut self, l: i32, r: i32, y: i32, id: Controle, libelle: &str, valeur: &str, fraction: f32) -> i32 {
        let p = self.c.palette;
        let ligne = self.px(20.0);
        let zone_valeur = self.px(84.0);
        self.texte((l, y, r - zone_valeur, y + ligne), libelle, p.texte, 13.0, false, Align::Gauche, false);
        self.texte((r - zone_valeur, y, r, y + ligne), valeur, p.texte_discret, 13.0, true, Align::Droite, false);

        let cy = y + ligne + self.px(16.0);
        let rayon_pouce = 9.0 * self.c.echelle;
        let piste_g = l as f32 + rayon_pouce;
        let piste_d = r as f32 - rayon_pouce;
        let epaisseur = self.px(6.0);
        let haut = cy - epaisseur / 2;
        let x_pouce = piste_g + (piste_d - piste_g) * fraction;

        self.rect((piste_g as i32, haut, piste_d as i32, haut + epaisseur), 3.0, p.piste, 1.0);
        self.rect(
            (piste_g as i32, haut, x_pouce as i32, haut + epaisseur),
            3.0,
            Teinte { rgb: p.accent, a: 1.0 },
            1.0,
        );
        let actif = self.enfonce(id) || self.c.appuye == id;
        let grossi = if actif || self.survole(id) { 1.0 } else { 0.0 } * self.c.echelle;
        self.ops.push(Op::Cercle { cx: x_pouce, cy: cy as f32, rayon: rayon_pouce + 0.5 + grossi, rgb: p.accent });
        self.ops.push(Op::Cercle { cx: x_pouce, cy: cy as f32, rayon: rayon_pouce - 2.5 + grossi, rgb: 0xFFFFFF });
        self.element(id, (l, cy - self.px(14.0), r, cy + self.px(14.0)), true);
        y + ligne + self.px(34.0)
    }

    /// Entrée de la barre latérale (la section active a une pastille d'accent).
    fn pilule(&mut self, lateral: i32, y: i32, libelle: &str, section: Section, actif: bool) {
        let id = Controle::Section(section);
        let p = self.c.palette;
        let zone = (self.px(10.0), y, lateral - self.px(12.0), y + self.px(36.0));
        if actif {
            self.rect(zone, 9.0, Teinte { rgb: p.accent, a: 0.2 }, 1.0);
            self.ops.push(Op::Rect {
                r: (zone.0 + self.px(1.0), y + self.px(9.0), zone.0 + self.px(4.0), y + self.px(27.0)),
                rayon: 1.5 * self.c.echelle,
                rgb: p.accent,
                a: 1.0,
            });
        } else if self.enfonce(id) {
            self.rect(zone, 9.0, p.appuye, 1.0);
        } else if self.survole(id) {
            self.rect(zone, 9.0, p.survol, 1.0);
        }
        let (icx, icy) = ((zone.0 + self.px(24.0)) as f32, (y + self.px(18.0)) as f32);
        pictogramme(self, section, icx, icy, if actif { p.accent } else { p.texte_discret });
        self.texte(
            (zone.0 + self.px(44.0), y, zone.2 - self.px(8.0), y + self.px(36.0)),
            libelle,
            p.texte,
            13.0,
            actif,
            Align::Gauche,
            false,
        );
        self.element(id, zone, false);
    }

    /// Dessin d'un interrupteur dont le bord droit est `x1`, centré en hauteur sur `cy`.
    fn piste_interrupteur(&mut self, x1: i32, cy: i32, actif: bool) {
        let p = self.c.palette;
        let (l, h) = (self.px(44.0), self.px(24.0));
        let (x0, y0) = (x1 - l, cy - h / 2);
        let fond = if actif { Teinte { rgb: p.accent, a: 1.0 } } else { p.piste };
        self.rect((x0, y0, x1, y0 + h), 12.0, fond, 1.0);
        let rayon = h as f32 / 2.0;
        let cx = if actif { x1 as f32 - rayon } else { x0 as f32 + rayon };
        self.ops.push(Op::Cercle { cx, cy: y0 as f32 + rayon, rayon: rayon - 3.0 * self.c.echelle, rgb: 0xFFFFFF });
    }

    /// Petit interrupteur (sans libellé) dont le bord droit est `x1`, centré en hauteur sur `cy`.
    fn petit_interrupteur(&mut self, x1: i32, cy: i32, id: Controle, actif: bool) {
        let p = self.c.palette;
        let (l, h) = (self.px(44.0), self.px(24.0));
        let (x0, y0) = (x1 - l, cy - h / 2);
        let zone = (x0 - self.px(4.0), y0 - self.px(4.0), x1 + self.px(4.0), y0 + h + self.px(4.0));
        if self.enfonce(id) {
            self.rect(zone, 8.0, p.appuye, 1.0);
        } else if self.survole(id) {
            self.rect(zone, 8.0, p.survol, 1.0);
        }
        self.piste_interrupteur(x1, cy, actif);
        self.element(id, zone, true);
    }

    /// Bouton carré avec un pictogramme dessiné à la main (`forme` : 0 = haut, 1 = bas, 2 = croix).
    /// `actif` = false : grisé et non cliquable.
    fn bouton_icone(&mut self, r: Rect4, id: Controle, forme: u8, actif: bool) {
        let p = self.c.palette;
        if actif {
            let fond = if self.enfonce(id) {
                p.appuye
            } else if self.survole(id) {
                p.survol
            } else {
                Teinte { rgb: p.texte, a: 0.04 }
            };
            self.rect(r, 8.0, fond, 1.0);
        }
        self.contour(r, 8.0, 1.0, p.carte_bord, if actif { 1.0 } else { 0.5 });
        let (cx, cy) = ((r.0 + r.2) as f32 / 2.0, (r.1 + r.3) as f32 / 2.0);
        let s = 4.0 * self.c.echelle;
        let ep = 1.6 * self.c.echelle;
        let couleur = if actif { p.texte } else { p.texte_discret };
        let mut ligne = |x0: f32, y0: f32, x1: f32, y1: f32| {
            self.ops.push(Op::Ligne { x0: cx + x0, y0: cy + y0, x1: cx + x1, y1: cy + y1, ep, rgb: couleur })
        };
        match forme {
            0 => {
                ligne(-s, s * 0.5, 0.0, -s * 0.5);
                ligne(0.0, -s * 0.5, s, s * 0.5);
            }
            1 => {
                ligne(-s, -s * 0.5, 0.0, s * 0.5);
                ligne(0.0, s * 0.5, s, -s * 0.5);
            }
            _ => {
                ligne(-s, -s, s, s);
                ligne(-s, s, s, -s);
            }
        }
        if actif {
            self.element(id, r, true);
        }
    }

    /// Texte d'aide sur plusieurs lignes sous un groupe de réglages. Retourne le y du bas.
    fn note(&mut self, l: i32, r: i32, y: i32, texte: &str, lignes: i32) -> i32 {
        let p = self.c.palette;
        let h = self.px(18.0) * lignes;
        self.texte((l + self.px(8.0), y, r - self.px(8.0), y + h), texte, p.texte_discret, 12.0, false, Align::Gauche, true);
        y + h
    }

    fn bouton(&mut self, r: Rect4, id: Controle, libelle: &str, primaire: bool) {
        let p = self.c.palette;
        if primaire {
            let fond = if self.enfonce(id) {
                crate::reglages::melanger_couleurs(p.accent, 0x000000, 0.2)
            } else if self.survole(id) {
                crate::reglages::melanger_couleurs(p.accent, 0xFFFFFF, 0.15)
            } else {
                p.accent
            };
            self.rect(r, 9.0, Teinte { rgb: fond, a: 1.0 }, 1.0);
            self.texte(r, libelle, p.accent_texte, 13.0, true, Align::Centre, false);
        } else {
            let fond = if self.enfonce(id) {
                p.appuye
            } else if self.survole(id) {
                p.survol
            } else {
                Teinte { rgb: p.texte, a: 0.04 }
            };
            self.rect(r, 9.0, fond, 1.0);
            self.contour(r, 9.0, 1.0, p.carte_bord, 1.0);
            self.texte(r, libelle, p.texte, 13.0, false, Align::Centre, false);
        }
        self.element(id, r, true);
    }
}

/// Repères de mise en page communs à toutes les sections.
#[derive(Copy, Clone)]
struct Geo {
    /// Bords de la colonne de cartes.
    col_l: i32,
    col_r: i32,
    /// Bords du contenu à l'intérieur d'une carte.
    il: i32,
    ir: i32,
    pad: i32,
    ecart: i32,
}

/// Dessine le pictogramme d'une section, centré en (cx, cy).
fn pictogramme(b: &mut B, section: Section, cx: f32, cy: f32, rgb: u32) {
    let e = b.c.echelle;
    let s = 7.0 * e;
    let ep = 1.5 * e;
    match section {
        Section::Apparence => {
            b.ops.push(Op::Contour {
                r: ((cx - s) as i32, (cy - s) as i32, (cx + s) as i32, (cy + s) as i32),
                rayon: s,
                ep,
                rgb,
                a: 1.0,
            });
            b.ops.push(Op::Cercle { cx: cx + s * 0.25, cy: cy - s * 0.25, rayon: s * 0.38, rgb });
        }
        Section::Icones => {
            let c = s * 0.1;
            for (dx, dy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let (x0, x1) = if dx < 0.0 { (cx - s, cx - c) } else { (cx + c, cx + s) };
                let (y0, y1) = if dy < 0.0 { (cy - s, cy - c) } else { (cy + c, cy + s) };
                b.ops.push(Op::Rect { r: (x0 as i32, y0 as i32, x1 as i32, y1 as i32), rayon: 2.0 * e, rgb, a: 1.0 });
            }
        }
        Section::Boutons => {
            b.ops.push(Op::Contour {
                r: ((cx - s) as i32, (cy - s * 0.55) as i32, (cx + s) as i32, (cy + s * 0.55) as i32),
                rayon: s * 0.55,
                ep,
                rgb,
                a: 1.0,
            });
            b.ops.push(Op::Cercle { cx: cx + s * 0.45, cy, rayon: s * 0.3, rgb });
        }
        Section::Categories => {
            for dy in [-0.6f32, 0.0, 0.6] {
                b.ops.push(Op::Ligne { x0: cx - s, y0: cy + s * dy, x1: cx + s, y1: cy + s * dy, ep, rgb });
            }
        }
        Section::Raccourcis => {
            b.ops.push(Op::Contour {
                r: ((cx - s) as i32, (cy - s * 0.65) as i32, (cx + s) as i32, (cy + s * 0.65) as i32),
                rayon: 2.5 * e,
                ep,
                rgb,
                a: 1.0,
            });
            b.ops.push(Op::Ligne { x0: cx - s * 0.45, y0: cy + s * 0.2, x1: cx + s * 0.45, y1: cy + s * 0.2, ep, rgb });
        }
        Section::General | Section::Scan => {
            for (dy, dx) in [(-0.45f32, -0.35f32), (0.45, 0.35)] {
                b.ops.push(Op::Ligne { x0: cx - s, y0: cy + s * dy, x1: cx + s, y1: cy + s * dy, ep, rgb });
                b.ops.push(Op::Cercle { cx: cx + s * dx, cy: cy + s * dy, rayon: s * 0.3, rgb });
            }
        }
        Section::APropos => {
            b.ops.push(Op::Contour {
                r: ((cx - s) as i32, (cy - s) as i32, (cx + s) as i32, (cy + s) as i32),
                rayon: s,
                ep,
                rgb,
                a: 1.0,
            });
            b.ops.push(Op::Ligne { x0: cx, y0: cy - s * 0.05, x1: cx, y1: cy + s * 0.5, ep, rgb });
            b.ops.push(Op::Cercle { cx, cy: cy - s * 0.42, rayon: 1.2 * e, rgb });
        }
    }
}

// ───────────────────────────── Sections ─────────────────────────────

/// Apparence : thème, fond d'écran, opacité.
fn section_apparence(b: &mut B, g: &Geo, mut y: i32) -> i32 {
    let c = b.c;
    let p = c.palette;
    let reg = c.reglages;

    // Thème
    y = b.groupe(g, y, "Thème");
    let (y0, marq) = (y, y0_marqueur(&b.ops));
    let mut cy = y0 + g.pad;
    cy = b.segments(
        g.il,
        g.ir,
        cy,
        &[
            (Controle::Theme(Theme::Aucun), "Aucun"),
            (Controle::Theme(Theme::Clair), "Clair"),
            (Controle::Theme(Theme::Sombre), "Sombre"),
            (Controle::Theme(Theme::Auto), "Auto"),
        ],
        Controle::Theme(reg.theme),
    ) + b.px(10.0);
    let indication = match reg.theme {
        Theme::Aucun => "Aucun habillage : le fond reste brut, seul le texte s'adapte.".to_string(),
        Theme::Clair => "Interface claire.".to_string(),
        Theme::Sombre => "Interface sombre.".to_string(),
        Theme::Auto => format!(
            "Suit le thème de Windows (actuellement {}).",
            if c.systeme_sombre { "sombre" } else { "clair" }
        ),
    };
    let h = b.px(20.0);
    b.texte((g.il, cy, g.ir, cy + h), &indication, p.texte_discret, 12.0, false, Align::Gauche, false);
    cy += h;
    y = b.fin_carte(g, marq, y0, cy + g.pad);

    // Couleur d'accent
    y = b.groupe(g, y, "Couleur d'accent");
    let (y0, marq) = (y, y0_marqueur(&b.ops));
    let taille = b.px(30.0);
    let gap = b.px(12.0);
    let anneau = b.px(4.0);
    let mut cy = y0 + g.pad + anneau;
    let selection = match reg.accent {
        None => 0,
        Some(couleur) => COULEURS_ACCENT.iter().position(|x| *x == couleur).map_or(usize::MAX, |i| i + 1),
    };
    for i in 0..=COULEURS_ACCENT.len() {
        let x = g.il + anneau + i as i32 * (taille + gap);
        if x + taille > g.ir {
            break; // fenêtre très étroite : les dernières pastilles sont omises
        }
        let zone = (x, cy, x + taille, cy + taille);
        let rgb = if i == 0 { p.accent } else { COULEURS_ACCENT[i - 1] };
        b.rect(zone, 15.0, Teinte { rgb, a: 1.0 }, 1.0);
        if i == 0 {
            let clair = crate::reglages::luminance(rgb) > 0.6;
            b.texte(zone, "Auto", if clair { 0x1A1A1E } else { 0xFFFFFF }, 9.0, true, Align::Centre, false);
        }
        let bague = (zone.0 - anneau, zone.1 - anneau, zone.2 + anneau, zone.3 + anneau);
        if i == selection {
            b.contour(bague, 15.0 + 4.0, 2.0, Teinte { rgb: p.texte, a: 0.9 }, 1.0);
        } else if b.survole(Controle::Accent(i)) {
            b.contour(bague, 15.0 + 4.0, 2.0, Teinte { rgb: p.texte_discret, a: 0.6 }, 1.0);
        }
        b.element(Controle::Accent(i), zone, true);
    }
    cy += taille + anneau;
    y = b.fin_carte(g, marq, y0, cy + g.pad);

    // Fond d'écran
    y = b.groupe(g, y, "Fond d'écran");
    let (y0, marq) = (y, y0_marqueur(&b.ops));
    let (il, ir) = (g.il, g.ir);
    let mut cy = y0 + g.pad;
    cy = b.segments(
        il,
        ir,
        cy,
        &[
            (Controle::Fond(ModeFond::Couleur), "Couleur"),
            (Controle::Fond(ModeFond::Image), "Image"),
            (Controle::Fond(ModeFond::Transparent), "Transparent"),
            (Controle::Fond(ModeFond::Floute), "Flouté"),
        ],
        Controle::Fond(reg.fond),
    ) + b.px(14.0);
    match reg.fond {
        ModeFond::Couleur => {
            let taille = b.px(34.0);
            let gap = b.px(12.0);
            let marge_anneau = b.px(4.0);
            let par_ligne = (((ir - il) + gap) / (taille + gap)).max(1) as usize;
            let total = 1 + COULEURS_FOND.len();
            let selection = match reg.couleur {
                None => 0,
                Some(c) => COULEURS_FOND.iter().position(|x| *x == c).map_or(usize::MAX, |i| i + 1),
            };
            cy += marge_anneau;
            for i in 0..total {
                let ligne = (i / par_ligne) as i32;
                let col = (i % par_ligne) as i32;
                let x = il + marge_anneau + col * (taille + gap);
                let yy = cy + ligne * (taille + gap);
                let zone = (x, yy, x + taille, yy + taille);
                let rgb = if i == 0 { p.base } else { COULEURS_FOND[i - 1] };
                b.rect(zone, 17.0, Teinte { rgb, a: 1.0 }, 1.0);
                b.contour(zone, 17.0, 1.0, Teinte { rgb: p.texte, a: 0.25 }, 1.0);
                if i == 0 {
                    let clair = crate::reglages::luminance(rgb) > 0.5;
                    b.texte(zone, "Auto", if clair { 0x222226 } else { 0xF2F2F5 }, 10.0, true, Align::Centre, false);
                }
                if i == selection {
                    let anneau = (zone.0 - marge_anneau, zone.1 - marge_anneau, zone.2 + marge_anneau, zone.3 + marge_anneau);
                    b.contour(anneau, 17.0 + 4.0, 2.0, Teinte { rgb: p.accent, a: 1.0 }, 1.0);
                } else if b.survole(Controle::Pastille(i)) {
                    let anneau = (zone.0 - marge_anneau, zone.1 - marge_anneau, zone.2 + marge_anneau, zone.3 + marge_anneau);
                    b.contour(anneau, 17.0 + 4.0, 2.0, Teinte { rgb: p.texte_discret, a: 0.6 }, 1.0);
                }
                b.element(Controle::Pastille(i), zone, true);
            }
            let lignes = total.div_ceil(par_ligne) as i32;
            cy += lignes * (taille + gap) - gap + marge_anneau;
        }
        ModeFond::Image => {
            let h = b.px(36.0);
            let l_btn = b.px(190.0);
            b.bouton((il, cy, il + l_btn, cy + h), Controle::ImageChoisir, "Choisir une image…", true);
            let mut fin_texte = ir;
            if c.image_chargee {
                let l_retirer = b.px(92.0);
                b.bouton((ir - l_retirer, cy, ir, cy + h), Controle::ImageRetirer, "Retirer", false);
                fin_texte = ir - l_retirer - b.px(12.0);
            }
            let (texte, couleur) = if c.erreur_image {
                ("Impossible de lire cette image.", 0xE5484D)
            } else if c.image_chargee {
                (c.nom_image, p.texte)
            } else {
                ("Aucune image sélectionnée", p.texte_discret)
            };
            b.texte((il + l_btn + b.px(14.0), cy, fin_texte, cy + h), texte, couleur, 13.0, false, Align::Gauche, false);
            cy += h;
            if c.image_chargee {
                let a = b.px(18.0);
                b.texte(
                    (il, cy + b.px(8.0), ir, cy + b.px(8.0) + a),
                    "PNG, JPG, BMP ou GIF — l'image est recadrée pour remplir la fenêtre.",
                    p.texte_discret,
                    12.0,
                    false,
                    Align::Gauche,
                    false,
                );
                cy += b.px(8.0) + a;
            }
        }
        ModeFond::Transparent | ModeFond::Floute => {
            let h = b.px(38.0);
            let texte = if reg.fond == ModeFond::Transparent {
                "La fenêtre laisse voir le bureau. Règle le niveau avec « Opacité » ci-dessous."
            } else {
                "Le bureau derrière la fenêtre est flouté (verre dépoli). Règle le voile avec « Opacité » ci-dessous."
            };
            b.texte((il, cy, ir, cy + h), texte, p.texte_discret, 12.0, false, Align::Gauche, true);
            cy += h;
        }
    }
    y = b.fin_carte(g, marq, y0, cy + g.pad);

    // Opacité
    y = b.groupe(g, y, "Opacité");
    let (y0, marq) = (y, y0_marqueur(&b.ops));
    let mut cy = y0 + g.pad;
    cy = b.curseur(
        il,
        ir,
        cy,
        Controle::Opacite,
        "Opacité du fond (sous 100 %, la fenêtre devient translucide)",
        &format!("{} %", reg.opacite),
        (reg.opacite - OPACITE_MIN) as f32 / (OPACITE_MAX - OPACITE_MIN) as f32,
    );
    b.fin_carte(g, marq, y0, cy + g.pad - b.px(6.0))
}

/// Icônes : aperçu, forme, tailles.
fn section_icones(b: &mut B, g: &Geo, mut y: i32) -> i32 {
    let c = b.c;
    let reg = c.reglages;

    y = b.groupe(g, y, "Aperçu");
    let (y0, marq) = (y, y0_marqueur(&b.ops));
    let cy = y0 + g.pad;
    let h_icones = icones::hauteur(reg, c.echelle, g.ir - g.il, 4);
    b.ops.push(Op::Icones { zone: (g.il, cy, g.ir, cy + h_icones), nombre: 4, centrer: true });
    y = b.fin_carte(g, marq, y0, cy + h_icones + g.pad);

    y = b.groupe(g, y, "Forme des icônes");
    let (y0, marq) = (y, y0_marqueur(&b.ops));
    let cy = b.segments(
        g.il,
        g.ir,
        y0 + g.pad,
        &[
            (Controle::Forme(Forme::Rond), "Rond"),
            (Controle::Forme(Forme::Carre), "Carré"),
            (Controle::Forme(Forme::Squircle), "Arrondi"),
        ],
        Controle::Forme(reg.forme),
    );
    y = b.fin_carte(g, marq, y0, cy + g.pad);

    y = b.groupe(g, y, "Tailles");
    let (y0, marq) = (y, y0_marqueur(&b.ops));
    let mut cy = y0 + g.pad;
    cy = b.curseur(
        g.il,
        g.ir,
        cy,
        Controle::TailleIcone,
        "Taille des icônes",
        &format!("{} px", reg.taille_icone),
        (reg.taille_icone - ICONE_MIN) as f32 / (ICONE_MAX - ICONE_MIN) as f32,
    );
    cy += b.px(8.0);
    cy = b.curseur(
        g.il,
        g.ir,
        cy,
        Controle::TailleNom,
        "Taille des noms",
        &format!("{} px", reg.taille_nom),
        (reg.taille_nom - NOM_MIN) as f32 / (NOM_MAX - NOM_MIN) as f32,
    );
    b.fin_carte(g, marq, y0, cy + g.pad - b.px(6.0))
}

/// Boutons de la barre du haut et de la fenêtre.
fn section_boutons(b: &mut B, g: &Geo, mut y: i32) -> i32 {
    let reg = b.c.reglages;

    y = b.groupe(g, y, "Barre du haut");
    let (y0, marq) = (y, y0_marqueur(&b.ops));
    let mut cy = y0 + b.px(6.0);
    let desc = if reg.raccourcis[0].est_vide() {
        "Assigne d'abord un raccourci « Ouvrir / fermer les paramètres » (section Raccourcis) pour pouvoir le cacher.".to_string()
    } else {
        format!("L'engrenage en haut à droite. Même caché, {} ouvre toujours les paramètres.", reg.raccourcis[0].libelle())
    };
    cy += b.rangee_interrupteur(g, cy, Controle::Bascule(Bascule::Parametres), "Bouton Paramètres", &desc, reg.afficher_parametres, false);
    let desc = if reg.raccourcis[1].est_vide() {
        "La case « + » de l'accueil. Caché, tu peux toujours ajouter une app depuis Général.".to_string()
    } else {
        format!("La case « + » de l'accueil. Caché, {} ou Général permettent encore d'ajouter une app.", reg.raccourcis[1].libelle())
    };
    cy += b.rangee_interrupteur(g, cy, Controle::Bascule(Bascule::Ajout), "Bouton Ajouter une application", &desc, reg.afficher_ajout, true);
    let desc = if reg.raccourcis[4].est_vide() {
        "La loupe à côté de l'engrenage : retrouve une app en tapant son nom.".to_string()
    } else {
        format!("La loupe à côté de l'engrenage : retrouve une app en tapant son nom ({}).", reg.raccourcis[4].libelle())
    };
    cy += b.rangee_interrupteur(g, cy, Controle::Bascule(Bascule::Recherche), "Bouton Rechercher", &desc, reg.afficher_recherche, true);
    y = b.fin_carte(g, marq, y0, cy + b.px(6.0));

    y = b.groupe(g, y, "Boutons de la fenêtre");
    let (y0, marq) = (y, y0_marqueur(&b.ops));
    let mut cy = y0 + b.px(6.0);
    cy += b.rangee_interrupteur(
        g,
        cy,
        Controle::Bascule(Bascule::Fermer),
        "Bouton Fermer",
        "Le rond rouge. Alt + F4 ferme toujours la fenêtre.",
        reg.afficher_fermer,
        false,
    );
    let desc = format!("Le rond jaune. Raccourci : {}.", reg.raccourcis[2].libelle());
    cy += b.rangee_interrupteur(g, cy, Controle::Bascule(Bascule::Reduire), "Bouton Réduire", &desc, reg.afficher_reduire, true);
    let desc = format!("Le rond vert. Raccourci : {}.", reg.raccourcis[3].libelle());
    cy += b.rangee_interrupteur(g, cy, Controle::Bascule(Bascule::Agrandir), "Bouton Agrandir", &desc, reg.afficher_agrandir, true);
    b.fin_carte(g, marq, y0, cy + b.px(6.0))
}

/// Catégories : liste éditable.
fn section_categories(b: &mut B, g: &Geo, mut y: i32) -> i32 {
    let c = b.c;
    let p = c.palette;
    let (il, ir) = (g.il, g.ir);

    y = b.groupe(g, y, "Tes catégories");
    let (y0, marq) = (y, y0_marqueur(&b.ops));
    let mut cy = y0 + b.px(8.0);
    let ligne = b.px(48.0);
    let total = c.categories.len();
    for (i, categorie) in c.categories.iter().enumerate() {
        if i > 0 {
            b.ops.push(Op::Remplir((il, cy, ir, cy + 1), p.separation.rgb, p.separation.a.max(0.25)));
        }
        let centre = cy + ligne / 2;
        let carre = b.px(32.0);
        let pas = b.px(38.0);
        let mut x = ir - b.px(8.0);
        // ✕ supprimer, ▼ descendre, ▲ monter.
        b.bouton_icone((x - carre, centre - carre / 2, x, centre + carre / 2), Controle::CategorieSupprimer(i), 2, true);
        x -= pas;
        b.bouton_icone((x - carre, centre - carre / 2, x, centre + carre / 2), Controle::CategorieBas(i), 1, i + 1 < total);
        x -= pas;
        b.bouton_icone((x - carre, centre - carre / 2, x, centre + carre / 2), Controle::CategorieHaut(i), 0, i > 0);
        x -= b.px(44.0);
        // Interrupteur « Cachée » et son libellé.
        b.petit_interrupteur(x, centre, Controle::CategorieCachee(i), categorie.cachee);
        b.texte(
            (x - b.px(44.0) - b.px(64.0), cy, x - b.px(52.0), cy + ligne),
            "Cachée",
            p.texte_discret,
            12.0,
            false,
            Align::Droite,
            false,
        );
        x -= b.px(44.0) + b.px(72.0);
        // Nom (clic = renommer).
        let zone_nom = (il + b.px(8.0), centre - b.px(17.0), x.max(il + b.px(88.0)), centre + b.px(17.0));
        let id_nom = Controle::CategorieNom(i);
        let en_edition = matches!(c.edition, Some((e, _)) if e == i);
        let fond = if b.enfonce(id_nom) {
            p.appuye
        } else if b.survole(id_nom) {
            p.survol
        } else {
            Teinte { rgb: p.texte, a: 0.04 }
        };
        b.rect(zone_nom, 9.0, fond, 1.0);
        if en_edition {
            b.contour(zone_nom, 9.0, 1.5, Teinte { rgb: p.accent, a: 1.0 }, 1.0);
        } else {
            b.contour(zone_nom, 9.0, 1.0, p.carte_bord, 1.0);
        }
        let (texte, couleur) = match c.edition {
            Some((e, saisie)) if e == i => {
                if saisie.is_empty() {
                    (format!("|  {}", categorie.nom), p.texte_discret)
                } else {
                    (format!("{saisie}|"), p.texte)
                }
            }
            _ => (categorie.nom.clone(), p.texte),
        };
        b.texte(
            (zone_nom.0 + b.px(12.0), zone_nom.1, zone_nom.2 - b.px(8.0), zone_nom.3),
            &texte,
            couleur,
            13.0,
            false,
            Align::Gauche,
            false,
        );
        b.element(id_nom, zone_nom, true);
        cy += ligne;
    }
    if total == 0 {
        cy = b.note(il, ir, cy, "Aucune catégorie pour l'instant. Crées-en une pour ranger tes applications par blocs.", 2);
    } else {
        b.ops.push(Op::Remplir((il, cy + b.px(4.0), ir, cy + b.px(4.0) + 1), p.separation.rgb, p.separation.a.max(0.25)));
        cy += b.px(4.0);
    }
    cy += b.px(8.0);
    let l_cat = b.px(220.0).min(ir - il);
    b.bouton(
        (il + b.px(8.0), cy, il + b.px(8.0) + l_cat, cy + b.px(34.0)),
        Controle::CategorieNouvelle,
        "Ajouter une catégorie",
        true,
    );
    cy += b.px(34.0) + b.px(12.0);
    y = b.fin_carte(g, marq, y0, cy);

    y = b.groupe(g, y, "Bon à savoir");
    let (y0, marq) = (y, y0_marqueur(&b.ops));
    let note = if c.edition.is_some() {
        "Tape le nouveau nom puis Entrée pour valider (Échap annule)."
    } else {
        "• Clique sur un nom pour le renommer.\n• Pour ranger une app : clic droit sur son icône, ou glisse-la sur un titre.\n• Sur l'accueil, un clic sur le titre replie la catégorie.\n• Cachée : le titre et les apps disparaissent de l'accueil et de la recherche."
    };
    let cy = b.note(il, ir, y0 + b.px(10.0), note, 5) + b.px(10.0);
    b.fin_carte(g, marq, y0, cy)
}

/// Raccourcis clavier.
fn section_raccourcis(b: &mut B, g: &Geo, mut y: i32) -> i32 {
    let c = b.c;
    let reg = c.reglages;

    y = b.groupe(g, y, "Dans la fenêtre");
    let (y0, marq) = (y, y0_marqueur(&b.ops));
    let mut cy = y0 + b.px(6.0);
    for (i, action) in ACTIONS.iter().enumerate() {
        let en_saisie = c.capture == Some(i);
        let libelle = if en_saisie { "Appuie sur une touche…".to_string() } else { reg.raccourcis[i].libelle() };
        cy += b.rangee_bouton(g, cy, Controle::Raccourci(i), action.nom(), "", &libelle, b.px(190.0), en_saisie, i > 0);
    }
    y = b.fin_carte(g, marq, y0, cy + b.px(6.0));

    y = b.groupe(g, y, "Raccourci global");
    let (y0, marq) = (y, y0_marqueur(&b.ops));
    let mut cy = y0 + b.px(6.0);
    let en_saisie = c.capture == Some(CAPTURE_GLOBAL);
    let libelle = if en_saisie { "Appuie sur une touche…".to_string() } else { reg.raccourci_global.libelle() };
    cy += b.rangee_bouton(
        g,
        cy,
        Controle::RaccourciGlobal,
        "Afficher / cacher Orbite",
        "Marche depuis n'importe quel programme, même quand Orbite est caché. Il faut Ctrl ou Alt dans la combinaison.",
        &libelle,
        b.px(190.0),
        en_saisie,
        false,
    );
    y = b.fin_carte(g, marq, y0, cy + b.px(6.0));

    y = b.groupe(g, y, "Valeurs par défaut");
    let (y0, marq) = (y, y0_marqueur(&b.ops));
    let mut cy = y0 + b.px(6.0);
    cy += b.rangee_bouton(
        g,
        cy,
        Controle::RaccourcisReinit,
        "Réinitialiser les raccourcis",
        "Remet tous les raccourcis (y compris le global) comme au premier lancement.",
        "Réinitialiser",
        b.px(150.0),
        false,
        false,
    );
    y = b.fin_carte(g, marq, y0, cy + b.px(6.0));

    let note = "Clique sur un raccourci puis appuie sur la combinaison voulue. Échap annule, Retour arrière supprime. Les raccourcis fonctionnent quand la fenêtre Orbite est active.";
    b.note(g.col_l, g.col_r, y, note, 3) + b.px(8.0)
}

/// Général : fenêtre, démarrage, ajout d'applications.
fn section_general(b: &mut B, g: &Geo, mut y: i32) -> i32 {
    let reg = b.c.reglages;

    y = b.groupe(g, y, "Fenêtre et démarrage");
    let (y0, marq) = (y, y0_marqueur(&b.ops));
    let mut cy = y0 + b.px(6.0);
    cy += b.rangee_interrupteur(
        g,
        cy,
        Controle::Bascule(Bascule::ZoneNotification),
        "Fermer vers la zone de notification",
        "Le bouton Fermer cache Orbite près de l'horloge. Un clic sur son icône le rouvre, un clic droit propose de quitter.",
        reg.fermer_vers_zone,
        false,
    );
    cy += b.rangee_interrupteur(
        g,
        cy,
        Controle::Bascule(Bascule::Demarrage),
        "Démarrer Orbite avec Windows",
        "Orbite se lance à l'ouverture de ta session et reste caché près de l'horloge.",
        reg.demarrer_avec_windows,
        true,
    );
    y = b.fin_carte(g, marq, y0, cy + b.px(6.0));

    y = b.groupe(g, y, "Applications");
    let (y0, marq) = (y, y0_marqueur(&b.ops));
    let mut cy = y0 + b.px(6.0);
    cy += b.rangee_bouton(
        g,
        cy,
        Controle::AjouterApp,
        "Ajouter une application",
        "Choisis un programme, un jeu ou un raccourci. Tu peux aussi le glisser directement sur la fenêtre.",
        "Ajouter…",
        b.px(130.0),
        true,
        false,
    );
    cy += b.rangee_bouton(
        g,
        cy,
        Controle::ScanLancer,
        "Ajouter depuis le menu Démarrer",
        "Analyse le menu Démarrer uniquement quand tu cliques ici, puis te laisse choisir. Rien n'est analysé en arrière-plan ni envoyé nulle part.",
        "Rechercher…",
        b.px(130.0),
        false,
        true,
    );
    y = b.fin_carte(g, marq, y0, cy + b.px(6.0));

    y = b.groupe(g, y, "Sauvegarde");
    let (y0, marq) = (y, y0_marqueur(&b.ops));
    let mut cy = y0 + b.px(6.0);
    cy += b.rangee_bouton(
        g,
        cy,
        Controle::ConfigExporter,
        "Exporter la configuration",
        "Enregistre réglages, catégories et applications dans un seul fichier (.orbite). Les images (fond, icônes) ne sont pas incluses.",
        "Exporter…",
        b.px(130.0),
        false,
        false,
    );
    cy += b.rangee_bouton(
        g,
        cy,
        Controle::ConfigImporter,
        "Importer une configuration",
        "Remplace la configuration actuelle par celle d'un fichier .orbite (pour changer de PC).",
        "Importer…",
        b.px(130.0),
        false,
        true,
    );
    b.fin_carte(g, marq, y0, cy + b.px(6.0))
}

/// Ajout en lot : liste cochable des raccourcis trouvés dans le menu Démarrer.
fn section_scan(b: &mut B, g: &Geo, mut y: i32) -> i32 {
    let c = b.c;
    let total = c.scan.len();
    let cochees = c.scan.iter().filter(|e| e.2).count();

    y = b.groupe(g, y, "Actions");
    let (y0, marq) = (y, y0_marqueur(&b.ops));
    let mut cy = y0 + b.px(6.0);
    cy += b.rangee_bouton(
        g,
        cy,
        Controle::ScanAjouter,
        "Ajouter la sélection",
        &format!("{cochees} application(s) sur {total} cochée(s)."),
        "Ajouter",
        b.px(130.0),
        cochees > 0,
        false,
    );
    // Rangée « Sélection » : deux boutons.
    let h = b.hauteur_rangee(g, "", b.px(280.0));
    b.rangee_texte(g, cy, h, "Sélection", "", b.px(280.0), true);
    let (hb, x1) = (b.px(34.0), g.ir - b.px(8.0));
    let haut = cy + (h - hb) / 2;
    b.bouton((x1 - b.px(130.0), haut, x1, haut + hb), Controle::ScanTout(false), "Tout décocher", false);
    b.bouton((x1 - b.px(130.0) - b.px(138.0), haut, x1 - b.px(138.0), haut + hb), Controle::ScanTout(true), "Tout cocher", false);
    cy += h;
    cy += b.rangee_bouton(g, cy, Controle::ScanAnnuler, "Retour", "Revient à Général sans rien ajouter.", "Annuler", b.px(130.0), false, true);
    y = b.fin_carte(g, marq, y0, cy + b.px(6.0));

    y = b.groupe(g, y, &format!("Applications trouvées ({total})"));
    let (y0, marq) = (y, y0_marqueur(&b.ops));
    let mut cy = y0 + b.px(6.0);
    if total == 0 {
        cy = b.note(g.il, g.ir, cy + b.px(8.0), "Aucune application trouvée dans le menu Démarrer (ou toutes sont déjà dans Orbite).", 2);
    }
    let hauteur_rangee = b.hauteur_rangee(g, "", b.px(52.0));
    for (i, (nom, _, coche)) in c.scan.iter().enumerate() {
        // Seules les rangées visibles sont construites (la liste peut être longue).
        if cy + hauteur_rangee >= b.vue.1 && cy <= b.vue.3 {
            b.rangee_interrupteur(g, cy, Controle::ScanCoche(i), nom, "", *coche, i > 0);
        }
        cy += hauteur_rangee;
    }
    b.fin_carte(g, marq, y0, cy + b.px(6.0))
}

/// À propos : version et emplacement des données.
fn section_a_propos(b: &mut B, g: &Geo, mut y: i32) -> i32 {
    let p = b.c.palette;
    let (il, ir) = (g.il, g.ir);

    y = b.groupe(g, y, "Orbite");
    let (y0, marq) = (y, y0_marqueur(&b.ops));
    let mut cy = y0 + g.pad;
    let h = b.px(30.0);
    b.texte((il, cy, ir, cy + h), "Orbite", p.texte, 22.0, true, Align::Gauche, false);
    cy += h;
    let h = b.px(22.0);
    b.texte(
        (il, cy, ir, cy + h),
        &format!("Version {}", env!("CARGO_PKG_VERSION")),
        p.texte_discret,
        13.0,
        false,
        Align::Gauche,
        false,
    );
    cy += h + b.px(8.0);
    cy = b.note(il, ir, cy, "Un lanceur d'applications léger : relie tes programmes et tes jeux, range-les par catégories et lance-les d'un clic.", 2);
    y = b.fin_carte(g, marq, y0, cy + g.pad);

    y = b.groupe(g, y, "Données");
    let (y0, marq) = (y, y0_marqueur(&b.ops));
    let mut cy = y0 + g.pad;
    let dossier = crate::reglages::Reglages::chemin().map(|d| d.display().to_string()).unwrap_or_default();
    let h = b.px(22.0);
    b.texte((il, cy, ir, cy + h), "Dossier des réglages, des applications et des catégories", p.texte, 13.0, false, Align::Gauche, false);
    cy += h;
    cy = b.note(il, ir, cy, &dossier, 2);
    b.fin_carte(g, marq, y0, cy + g.pad)
}

fn disposer(c: &Contexte, defil: i32) -> Page {
    let mut b = B { c, ops: Vec::new(), els: Vec::new(), vue: (0, 0, 0, 0) };
    let p = c.palette;

    let large = c.largeur >= b.px(640.0);
    let lateral = if large { b.px(232.0) } else { 0 };
    let marge = b.px(if large { 32.0 } else { 18.0 });
    let bord_droit = c.largeur - marge;
    // Colonne de cartes (720 px max) centrée dans l'espace à droite du volet latéral ;
    // quand la fenêtre est étroite elle occupe toute la largeur disponible.
    let zone_l = lateral + marge;
    let largeur_col = (bord_droit - zone_l).min(b.px(720.0)).max(0);
    let col_l = zone_l + (bord_droit - zone_l - largeur_col) / 2;
    let col_r = col_l + largeur_col;
    let entete = b.px(100.0);
    let haut_vue = c.haut + entete;
    b.vue = (lateral, haut_vue, c.largeur, c.hauteur);
    let pad = b.px(18.0);
    let g = Geo { col_l, col_r, il: col_l + pad, ir: col_r - pad, pad, ecart: b.px(16.0) };

    // ── Barre latérale ──
    if large {
        b.ops.push(Op::Remplir((0, c.haut, lateral, c.hauteur), p.hotbar.rgb, p.hotbar.a.max(0.0) * c.alpha));
        if p.hotbar.a == 0.0 {
            b.ops.push(Op::Remplir((0, c.haut, lateral, c.hauteur), p.carte.rgb, p.carte.a * c.alpha));
        }
        b.ops.push(Op::Remplir((lateral - 1, c.haut, lateral, c.hauteur), p.separation.rgb, p.separation.a));
        let x = b.px(22.0);
        b.texte(
            (x, c.haut + b.px(22.0), lateral - x, c.haut + b.px(50.0)),
            "Paramètres",
            p.texte,
            18.0,
            true,
            Align::Gauche,
            false,
        );
        let mut y = c.haut + b.px(70.0);
        for (titre, sections) in NAVIGATION {
            b.texte((x, y, lateral - x, y + b.px(22.0)), titre, p.texte_discret, 11.0, true, Align::Gauche, false);
            y += b.px(26.0);
            for (section, libelle) in sections {
                b.pilule(lateral, y, libelle, *section, c.section == *section);
                y += b.px(40.0);
            }
            y += b.px(12.0);
        }
        // Version en bas du volet (masquée si la fenêtre est trop basse pour la loger).
        if y + b.px(8.0) < c.hauteur - b.px(40.0) {
            b.texte(
                (x, c.hauteur - b.px(36.0), lateral - x, c.hauteur - b.px(14.0)),
                &format!("Orbite  ·  v{}", env!("CARGO_PKG_VERSION")),
                p.texte_discret,
                11.0,
                false,
                Align::Gauche,
                false,
            );
        }
    }

    // ── Contenu défilant ──
    b.ops.push(Op::Clip(b.vue));
    let mut y = haut_vue + b.px(6.0) - defil;

    // Fenêtre étroite : pas de barre latérale, on change de section avec deux contrôles segmentés.
    if !large {
        y = b.segments(
            g.il,
            g.ir,
            y,
            &[
                (Controle::Section(Section::Apparence), "Apparence"),
                (Controle::Section(Section::Icones), "Icônes"),
                (Controle::Section(Section::Boutons), "Boutons"),
                (Controle::Section(Section::Categories), "Catégories"),
            ],
            Controle::Section(c.section),
        ) + b.px(6.0);
        y = b.segments(
            g.il,
            g.ir,
            y,
            &[
                (Controle::Section(Section::Raccourcis), "Raccourcis"),
                (Controle::Section(Section::General), "Général"),
                (Controle::Section(Section::APropos), "À propos"),
            ],
            Controle::Section(c.section),
        ) + g.ecart;
    }

    y = match c.section {
        Section::Apparence => section_apparence(&mut b, &g, y),
        Section::Icones => section_icones(&mut b, &g, y),
        Section::Boutons => section_boutons(&mut b, &g, y),
        Section::Categories => section_categories(&mut b, &g, y),
        Section::Raccourcis => section_raccourcis(&mut b, &g, y),
        Section::General => section_general(&mut b, &g, y),
        Section::Scan => section_scan(&mut b, &g, y),
        Section::APropos => section_a_propos(&mut b, &g, y),
    };

    let hauteur_totale = (y + defil) - haut_vue + b.px(12.0);
    b.ops.push(Op::SansClip);

    // ── En-tête fixe ──
    let (fil, titre, sous_titre) = c.section.titres();
    let droite_titre = bord_droit - b.px(130.0);
    b.texte((col_l, c.haut + b.px(16.0), droite_titre, c.haut + b.px(36.0)), fil, p.texte_discret, 12.0, false, Align::Gauche, false);
    b.texte((col_l, c.haut + b.px(36.0), droite_titre, c.haut + b.px(70.0)), titre, p.texte, 24.0, true, Align::Gauche, false);
    b.texte((col_l, c.haut + b.px(70.0), droite_titre, c.haut + b.px(92.0)), sous_titre, p.texte_discret, 12.0, false, Align::Gauche, false);
    // Bouton Fermer.
    let bw = b.px(108.0);
    let bh = b.px(36.0);
    let bt = c.haut + b.px(26.0);
    let zone = (bord_droit - bw, bt, bord_droit, bt + bh);
    let fond = if b.enfonce(Controle::Fermer) {
        p.appuye
    } else if b.survole(Controle::Fermer) {
        p.survol
    } else {
        Teinte { rgb: p.texte, a: 0.05 }
    };
    b.rect(zone, 10.0, fond, 1.0);
    b.contour(zone, 10.0, 1.0, p.carte_bord, 1.0);
    let ix = (zone.0 + b.px(20.0)) as f32;
    let iy = ((zone.1 + zone.3) / 2) as f32;
    let s = 4.0 * c.echelle;
    b.ops.push(Op::Ligne { x0: ix - s, y0: iy - s, x1: ix + s, y1: iy + s, ep: 1.6 * c.echelle, rgb: p.texte });
    b.ops.push(Op::Ligne { x0: ix - s, y0: iy + s, x1: ix + s, y1: iy - s, ep: 1.6 * c.echelle, rgb: p.texte });
    b.texte((zone.0 + b.px(34.0), zone.1, zone.2 - b.px(8.0), zone.3), "Fermer", p.texte, 13.0, true, Align::Centre, false);
    b.element(Controle::Fermer, zone, false);

    Page { elements: b.els, ops: b.ops, defilement: defil, defilement_max: 0, hauteur_totale }
}

// Les cartes doivent être dessinées SOUS leur contenu. On repère le début du contenu
// de chaque carte avec un marqueur (l'indice dans `ops` avant d'empiler le contenu).
fn y0_marqueur(ops: &[Op]) -> usize {
    ops.len()
}

fn inserer_avant(ops: &mut Vec<Op>, nouveaux: Vec<Op>, indice: usize) {
    let indice = indice.min(ops.len());
    let queue = ops.split_off(indice);
    ops.extend(nouveaux);
    ops.extend(queue);
}

fn carte_dessous(b: &mut B, indice: usize, l: i32, r: i32, y: i32, h: i32) {
    let mut tmp = B { c: b.c, ops: Vec::new(), els: Vec::new(), vue: b.vue };
    tmp.carte(l, r, y, h);
    inserer_avant(&mut b.ops, tmp.ops, indice);
}

/// Mise en page complète (avec défilement borné).
pub fn construire(c: &Contexte) -> Page {
    let a_vide = disposer(c, 0);
    let vue_h = c.hauteur - (c.haut + (100.0 * c.echelle).round() as i32);
    let max = (a_vide.hauteur_totale - vue_h).max(0);
    let defil = c.defilement.clamp(0, max);
    let mut page = if defil == 0 { a_vide } else { disposer(c, defil) };
    page.defilement = defil;
    page.defilement_max = max;
    page
}

/// Exécute les opérations de dessin sur la surface.
pub fn dessiner(surface: &mut Surface, page: &Page, c: &Contexte) {
    let centre = |r: &Rect4| {
        (
            (r.0 + r.2) as f32 / 2.0,
            (r.1 + r.3) as f32 / 2.0,
            (r.2 - r.0) as f32 / 2.0,
            (r.3 - r.1) as f32 / 2.0,
        )
    };
    for op in &page.ops {
        match op {
            Op::Remplir(r, rgb, a) => surface.remplir_a(r.0, r.1, r.2, r.3, *rgb, *a),
            Op::Rect { r, rayon, rgb, a } => {
                let (cx, cy, dl, dh) = centre(r);
                surface.rectangle_arrondi_a(cx, cy, dl, dh, *rayon, *rgb, *a);
            }
            Op::Contour { r, rayon, ep, rgb, a } => {
                let (cx, cy, dl, dh) = centre(r);
                surface.contour_arrondi(cx, cy, dl, dh, *rayon, *ep, *rgb, *a);
            }
            Op::Texte { r, texte, rgb, px, gras, align, multi } => {
                surface.texte(*r, texte, *rgb, *px, *gras, *align, *multi)
            }
            Op::Cercle { cx, cy, rayon, rgb } => surface.cercle(*cx, *cy, *rayon, *rgb),
            Op::Ligne { x0, y0, x1, y1, ep, rgb } => surface.ligne(*x0, *y0, *x1, *y1, *ep, *rgb),
            Op::Icones { zone, nombre, centrer } => {
                icones::dessiner(surface, *zone, *nombre, c.reglages, c.palette, c.echelle, *centrer);
            }
            Op::Clip(r) => surface.clip = *r,
            Op::SansClip => surface.reinitialiser_clip(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECTIONS: [Section; 8] = [
        Section::Apparence,
        Section::Icones,
        Section::Boutons,
        Section::Categories,
        Section::Raccourcis,
        Section::General,
        Section::APropos,
        Section::Scan,
    ];

    /// Chaque section se construit sans panique, à plusieurs tailles de fenêtre et échelles,
    /// et aucun élément cliquable ne sort de la fenêtre.
    #[test]
    fn toutes_les_sections_se_construisent() {
        let reglages = Reglages::defaut();
        let palette = Palette::calculer(&reglages, true, 0.1);
        let scan: Vec<(String, String, bool)> =
            (0..120).map(|i| (format!("App {i}"), format!("C:\\{i}.lnk"), i % 2 == 0)).collect();
        let categories: Vec<Categorie> = (1..=4)
            .map(|i| Categorie { nom: format!("Catégorie {i}"), repliee: false, cachee: i == 2 })
            .collect();
        for section in SECTIONS {
            for (largeur, hauteur) in [(480, 320), (640, 480), (1100, 700), (1366, 720)] {
                for echelle in [1.0f32, 1.5, 2.0] {
                    let contexte = Contexte {
                        reglages: &reglages,
                        palette: &palette,
                        echelle,
                        largeur,
                        hauteur,
                        haut: (44.0 * echelle) as i32,
                        defilement: 0,
                        survol: Controle::Aucun,
                        appuye: Controle::Aucun,
                        image_chargee: false,
                        nom_image: "",
                        erreur_image: false,
                        systeme_sombre: true,
                        section,
                        capture: None,
                        categories: &categories,
                        edition: None,
                        alpha: 1.0,
                        scan: &scan,
                    };
                    let page = construire(&contexte);
                    assert!(!page.ops.is_empty());
                    for e in &page.elements {
                        assert!(e.rect.0 <= e.rect.2 && e.rect.1 <= e.rect.3, "{section:?} {:?}", e.id);
                        assert!(e.rect.0 >= -1 && e.rect.2 <= largeur + 1, "{section:?} {:?} sort de la fenêtre", e.id);
                    }
                    // Défilement au maximum : toujours constructible.
                    let bas = Contexte { defilement: page.defilement_max, ..contexte };
                    let _ = construire(&bas);
                }
            }
        }
    }
}
