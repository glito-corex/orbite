//! Dessin logiciel très léger, 100 % Rust : formes anti-aliasées dessinées à la main
//! sur un tampon de pixels ARGB **prémultipliés** (le format attendu par
//! UpdateLayeredWindow). Le texte n'est pas dessiné ici : on empile des
//! `CommandeTexte` que `tampon.rs` rend ensuite avec GDI.

use std::f32::consts::TAU;

use crate::reglages::Forme;

pub type Rect4 = (i32, i32, i32, i32);

/// Convertit 0xRRGGBB en COLORREF GDI (0x00BBGGRR).
pub fn colorref(rgb: u32) -> u32 {
    ((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF)
}

/// Convertit un texte en UTF-16 terminé par 0 pour Windows.
pub fn texte_large(texte: &str) -> Vec<u16> {
    texte.encode_utf16().chain(std::iter::once(0)).collect()
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Align {
    Gauche,
    Centre,
    Droite,
}

/// Un texte à dessiner (rendu plus tard par GDI, avec l'alpha correct).
#[derive(Clone, Debug)]
pub struct CommandeTexte {
    pub texte: String,
    pub rect: Rect4,
    pub clip: Rect4,
    pub couleur: u32,
    pub px: i32,
    pub gras: bool,
    pub align: Align,
    /// true : retour à la ligne automatique, aligné en haut. false : une ligne, centré verticalement.
    pub multiligne: bool,
}

pub struct Surface<'a> {
    pixels: &'a mut [u32],
    largeur: i32,
    hauteur: i32,
    origine_x: i32,
    origine_y: i32,
    pub clip: Rect4,
    pub textes: Vec<CommandeTexte>,
}

const CLIP_INFINI: Rect4 = (i32::MIN / 2, i32::MIN / 2, i32::MAX / 2, i32::MAX / 2);

impl<'a> Surface<'a> {
    pub fn nouvelle(
        pixels: &'a mut [u32],
        largeur: i32,
        hauteur: i32,
        origine_x: i32,
        origine_y: i32,
    ) -> Self {
        Surface {
            pixels,
            largeur,
            hauteur,
            origine_x,
            origine_y,
            clip: CLIP_INFINI,
            textes: Vec::new(),
        }
    }

    /// Rectangle couvert par le tampon (coordonnées fenêtre), sans le clip.
    pub fn limites(&self) -> Rect4 {
        (
            self.origine_x,
            self.origine_y,
            self.origine_x + self.largeur,
            self.origine_y + self.hauteur,
        )
    }

    pub fn reinitialiser_clip(&mut self) {
        self.clip = CLIP_INFINI;
    }

    /// Zone réellement modifiable : tampon ∩ clip.
    fn region(&self) -> Rect4 {
        (
            self.origine_x.max(self.clip.0),
            self.origine_y.max(self.clip.1),
            (self.origine_x + self.largeur).min(self.clip.2),
            (self.origine_y + self.hauteur).min(self.clip.3),
        )
    }

    /// Mélange une couleur opaque 0xRRGGBB avec le pixel existant (couverture 0.0 à 1.0).
    /// Le pixel est prémultiplié : la formule s'applique aussi au canal alpha (source = 255).
    pub fn melanger(&mut self, x: i32, y: i32, couleur: u32, couverture: f32) {
        if couverture <= 0.0 {
            return;
        }
        let (g, h, d, b) = self.region();
        if x < g || y < h || x >= d || y >= b {
            return;
        }
        let indice = ((y - self.origine_y) * self.largeur + (x - self.origine_x)) as usize;
        let destination = self.pixels[indice];
        let c = couverture.min(1.0);
        let canal = |decalage: u32, source: f32| -> u32 {
            let existant = ((destination >> decalage) & 0xFF) as f32;
            ((existant + (source - existant) * c + 0.5) as u32).min(255)
        };
        let r = ((couleur >> 16) & 0xFF) as f32;
        let v = ((couleur >> 8) & 0xFF) as f32;
        let bl = (couleur & 0xFF) as f32;
        self.pixels[indice] =
            (canal(24, 255.0) << 24) | (canal(16, r) << 16) | (canal(8, v) << 8) | canal(0, bl);
    }

    /// Remplissage opaque.
    pub fn remplir(&mut self, gauche: i32, haut: i32, droite: i32, bas: i32, couleur: u32) {
        let (rg, rh, rd, rb) = self.region();
        let gauche = gauche.max(rg);
        let haut = haut.max(rh);
        let droite = droite.min(rd);
        let bas = bas.min(rb);
        if gauche >= droite || haut >= bas {
            return;
        }
        let valeur = 0xFF00_0000 | (couleur & 0xFFFFFF);
        for y in haut..bas {
            let debut = ((y - self.origine_y) * self.largeur + (gauche - self.origine_x)) as usize;
            let fin = debut + (droite - gauche) as usize;
            self.pixels[debut..fin].fill(valeur);
        }
    }

    /// Remplit avec une couleur à l'opacité donnée (« over » sur le contenu existant).
    pub fn remplir_a(&mut self, gauche: i32, haut: i32, droite: i32, bas: i32, couleur: u32, alpha: f32) {
        if alpha >= 0.999 {
            return self.remplir(gauche, haut, droite, bas, couleur);
        }
        if alpha <= 0.0 {
            return;
        }
        let (rg, rh, rd, rb) = self.region();
        let gauche = gauche.max(rg);
        let haut = haut.max(rh);
        let droite = droite.min(rd);
        let bas = bas.min(rb);
        if gauche >= droite || haut >= bas {
            return;
        }
        let a = (alpha * 256.0) as i32;
        let source = [
            255i32,
            ((couleur >> 16) & 0xFF) as i32,
            ((couleur >> 8) & 0xFF) as i32,
            (couleur & 0xFF) as i32,
        ];
        for y in haut..bas {
            let debut = ((y - self.origine_y) * self.largeur + (gauche - self.origine_x)) as usize;
            let fin = debut + (droite - gauche) as usize;
            for pixel in &mut self.pixels[debut..fin] {
                let p = *pixel;
                let mut sortie = 0u32;
                for (i, s) in source.iter().enumerate() {
                    let dec = 24 - 8 * i as u32;
                    let d = ((p >> dec) & 0xFF) as i32;
                    let v = (d + (((s - d) * a + 128) >> 8)).clamp(0, 255) as u32;
                    sortie |= v << dec;
                }
                *pixel = sortie;
            }
        }
    }

    /// Efface (pixel entièrement transparent).
    pub fn effacer(&mut self, gauche: i32, haut: i32, droite: i32, bas: i32) {
        let (rg, rh, rd, rb) = self.region();
        let gauche = gauche.max(rg);
        let haut = haut.max(rh);
        let droite = droite.min(rd);
        let bas = bas.min(rb);
        if gauche >= droite || haut >= bas {
            return;
        }
        for y in haut..bas {
            let debut = ((y - self.origine_y) * self.largeur + (gauche - self.origine_x)) as usize;
            let fin = debut + (droite - gauche) as usize;
            self.pixels[debut..fin].fill(0);
        }
    }

    /// Copie une image 0x00RRGGBB (déjà à la taille de la fenêtre, origine 0,0) avec opacité.
    pub fn dessiner_pixels(&mut self, source: &[u32], sl: i32, sh: i32, alpha: f32) {
        let (rg, rh, rd, rb) = self.region();
        let gauche = rg.max(0);
        let haut = rh.max(0);
        let droite = rd.min(sl);
        let bas = rb.min(sh);
        if gauche >= droite || haut >= bas || alpha <= 0.0 {
            return;
        }
        let a = (alpha.min(1.0) * 256.0) as i32;
        for y in haut..bas {
            let debut = ((y - self.origine_y) * self.largeur + (gauche - self.origine_x)) as usize;
            let src = (y * sl + gauche) as usize;
            let n = (droite - gauche) as usize;
            if a >= 256 {
                for i in 0..n {
                    self.pixels[debut + i] = 0xFF00_0000 | (source[src + i] & 0xFFFFFF);
                }
                continue;
            }
            for i in 0..n {
                let p = self.pixels[debut + i];
                let s = source[src + i];
                let mut sortie = 0u32;
                for dec in [24u32, 16, 8, 0] {
                    let sv = if dec == 24 { 255 } else { ((s >> dec) & 0xFF) as i32 };
                    let d = ((p >> dec) & 0xFF) as i32;
                    let v = (d + (((sv - d) * a + 128) >> 8)).clamp(0, 255) as u32;
                    sortie |= v << dec;
                }
                self.pixels[debut + i] = sortie;
            }
        }
    }

    /// Fenêtre « en couches » : un pixel totalement transparent laisse passer les clics.
    /// On garde donc un alpha minimal pour que toute la fenêtre reste cliquable.
    pub fn alpha_minimum(&mut self) {
        for pixel in self.pixels.iter_mut() {
            if *pixel >> 24 == 0 {
                *pixel = 0x0100_0000;
            }
        }
    }

    /// Coins arrondis anti-aliasés sur l'alpha (fenêtre en couches, pas de coins DWM).
    pub fn arrondir_coins(&mut self, rayon: f32) {
        let r = rayon.ceil() as i32;
        let (l, h) = (self.largeur, self.hauteur);
        if r <= 0 || l < 2 * r || h < 2 * r {
            return;
        }
        for dy in 0..r {
            for dx in 0..r {
                // Distance au centre du coin (pixel à l'intérieur de la fenêtre).
                let px = r as f32 - dx as f32 - 0.5;
                let py = r as f32 - dy as f32 - 0.5;
                let distance = (px * px + py * py).sqrt();
                let couverture = (rayon + 0.5 - distance).clamp(0.0, 1.0);
                if couverture >= 1.0 {
                    continue;
                }
                for (x, y) in [(dx, dy), (l - 1 - dx, dy), (dx, h - 1 - dy), (l - 1 - dx, h - 1 - dy)] {
                    let i = (y * l + x) as usize;
                    let p = self.pixels[i];
                    let mut s = 0u32;
                    for dec in [24u32, 16, 8, 0] {
                        s |= ((((p >> dec) & 0xFF) as f32 * couverture + 0.5) as u32) << dec;
                    }
                    self.pixels[i] = s;
                }
            }
        }
    }

    // ───────────── Formes ─────────────

    /// Boucle sur la boîte englobante, bornée à la zone modifiable.
    fn boite(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> Option<(i32, i32, i32, i32)> {
        let (rg, rh, rd, rb) = self.region();
        // `as i32` sature : on utilise des opérations saturantes pour éviter tout dépassement
        // (panique en debug) si une coordonnée est démesurée.
        let xa = (x0.floor() as i32).saturating_sub(1).max(rg);
        let xb = (x1.ceil() as i32).saturating_add(1).min(rd - 1);
        let ya = (y0.floor() as i32).saturating_sub(1).max(rh);
        let yb = (y1.ceil() as i32).saturating_add(1).min(rb - 1);
        if xa > xb || ya > yb {
            None
        } else {
            Some((xa, ya, xb, yb))
        }
    }

    pub fn cercle(&mut self, centre_x: f32, centre_y: f32, rayon: f32, couleur: u32) {
        self.cercle_a(centre_x, centre_y, rayon, couleur, 1.0);
    }

    pub fn cercle_a(&mut self, centre_x: f32, centre_y: f32, rayon: f32, couleur: u32, alpha: f32) {
        let Some((xa, ya, xb, yb)) =
            self.boite(centre_x - rayon, centre_y - rayon, centre_x + rayon, centre_y + rayon)
        else {
            return;
        };
        for y in ya..=yb {
            for x in xa..=xb {
                let dx = x as f32 + 0.5 - centre_x;
                let dy = y as f32 + 0.5 - centre_y;
                let distance = (dx * dx + dy * dy).sqrt();
                self.melanger(x, y, couleur, (rayon + 0.5 - distance).clamp(0.0, 1.0) * alpha);
            }
        }
    }

    /// Segment avec extrémités rondes.
    pub fn ligne(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, epaisseur: f32, couleur: u32) {
        self.ligne_a(x0, y0, x1, y1, epaisseur, couleur, 1.0);
    }

    pub fn ligne_a(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, epaisseur: f32, couleur: u32, alpha: f32) {
        let demi = epaisseur / 2.0;
        let Some((xa, ya, xb, yb)) =
            self.boite(x0.min(x1) - demi, y0.min(y1) - demi, x0.max(x1) + demi, y0.max(y1) + demi)
        else {
            return;
        };
        let dx = x1 - x0;
        let dy = y1 - y0;
        let longueur_carree = dx * dx + dy * dy;
        for y in ya..=yb {
            for x in xa..=xb {
                let px = x as f32 + 0.5 - x0;
                let py = y as f32 + 0.5 - y0;
                let t = if longueur_carree == 0.0 {
                    0.0
                } else {
                    ((px * dx + py * dy) / longueur_carree).clamp(0.0, 1.0)
                };
                let ex = px - t * dx;
                let ey = py - t * dy;
                let distance = (ex * ex + ey * ey).sqrt();
                self.melanger(x, y, couleur, (demi + 0.5 - distance).clamp(0.0, 1.0) * alpha);
            }
        }
    }

    pub fn triangle(&mut self, a: (f32, f32), b: (f32, f32), c: (f32, f32), couleur: u32) {
        let Some((xa, ya, xb, yb)) = self.boite(
            a.0.min(b.0).min(c.0),
            a.1.min(b.1).min(c.1),
            a.0.max(b.0).max(c.0),
            a.1.max(b.1).max(c.1),
        ) else {
            return;
        };
        for y in ya..=yb {
            for x in xa..=xb {
                let mut dedans = 0;
                for sous_y in 0..4 {
                    for sous_x in 0..4 {
                        let point = (
                            x as f32 + (sous_x as f32 + 0.5) / 4.0,
                            y as f32 + (sous_y as f32 + 0.5) / 4.0,
                        );
                        if point_dans_triangle(point, a, b, c) {
                            dedans += 1;
                        }
                    }
                }
                self.melanger(x, y, couleur, dedans as f32 / 16.0);
            }
        }
    }

    #[allow(dead_code)]
    pub fn rectangle_arrondi(
        &mut self,
        centre_x: f32,
        centre_y: f32,
        demi_largeur: f32,
        demi_hauteur: f32,
        rayon: f32,
        couleur: u32,
    ) {
        self.rectangle_arrondi_a(centre_x, centre_y, demi_largeur, demi_hauteur, rayon, couleur, 1.0);
    }

    pub fn rectangle_arrondi_a(
        &mut self,
        centre_x: f32,
        centre_y: f32,
        demi_largeur: f32,
        demi_hauteur: f32,
        rayon: f32,
        couleur: u32,
        alpha: f32,
    ) {
        if alpha <= 0.0 {
            return;
        }
        let Some((xa, ya, xb, yb)) = self.boite(
            centre_x - demi_largeur,
            centre_y - demi_hauteur,
            centre_x + demi_largeur,
            centre_y + demi_hauteur,
        ) else {
            return;
        };
        for y in ya..=yb {
            for x in xa..=xb {
                let d = distance_rect(x, y, centre_x, centre_y, demi_largeur, demi_hauteur, rayon);
                self.melanger(x, y, couleur, (0.5 - d).clamp(0.0, 1.0) * alpha);
            }
        }
    }

    /// Liseré intérieur d'un rectangle arrondi (épaisseur en pixels).
    pub fn contour_arrondi(
        &mut self,
        centre_x: f32,
        centre_y: f32,
        demi_largeur: f32,
        demi_hauteur: f32,
        rayon: f32,
        epaisseur: f32,
        couleur: u32,
        alpha: f32,
    ) {
        if alpha <= 0.0 {
            return;
        }
        let Some((xa, ya, xb, yb)) = self.boite(
            centre_x - demi_largeur,
            centre_y - demi_hauteur,
            centre_x + demi_largeur,
            centre_y + demi_hauteur,
        ) else {
            return;
        };
        for y in ya..=yb {
            for x in xa..=xb {
                let d = distance_rect(x, y, centre_x, centre_y, demi_largeur, demi_hauteur, rayon);
                let couverture = (0.5 - d).min(0.5 + d + epaisseur).clamp(0.0, 1.0);
                self.melanger(x, y, couleur, couverture * alpha);
            }
        }
    }

    /// Icône d'application : forme (rond / carré / squircle) avec dégradé vertical.
    pub fn forme_icone(
        &mut self,
        centre_x: f32,
        centre_y: f32,
        demi: f32,
        forme: Forme,
        couleur_haut: u32,
        couleur_bas: u32,
    ) {
        let Some((xa, ya, xb, yb)) =
            self.boite(centre_x - demi, centre_y - demi, centre_x + demi, centre_y + demi)
        else {
            return;
        };
        for y in ya..=yb {
            let t = ((y as f32 + 0.5 - (centre_y - demi)) / (2.0 * demi)).clamp(0.0, 1.0);
            let couleur = crate::reglages::melanger_couleurs(couleur_haut, couleur_bas, t);
            for x in xa..=xb {
                let d = distance_forme(forme, x as f32 + 0.5 - centre_x, y as f32 + 0.5 - centre_y, demi);
                self.melanger(x, y, couleur, 0.5 - d);
            }
        }
    }

    /// Dessine une vraie icône (pixels ARGB prémultipliés `source`, `sl` × `sh`) dans un carré de
    /// `taille` pixels, découpée selon `forme` (rond / carré arrondi / squircle), centré en (centre_x, centre_y). Réduction par moyenne de sous-échantillons
    /// bilinéaires, agrandissement bilinéaire : lisse dans les deux cas.
    #[allow(clippy::too_many_arguments)]
    pub fn icone_argb(
        &mut self,
        centre_x: f32,
        centre_y: f32,
        taille: f32,
        source: &[u32],
        sl: i32,
        sh: i32,
        forme: Forme,
    ) {
        if sl <= 0 || sh <= 0 || taille < 1.0 || source.len() < (sl as usize) * (sh as usize) {
            return;
        }
        let gauche = centre_x - taille / 2.0;
        let haut = centre_y - taille / 2.0;
        let Some((xa, ya, xb, yb)) = self.boite(gauche, haut, gauche + taille, haut + taille) else {
            return;
        };
        let (fx, fy) = (sl as f32 / taille, sh as f32 / taille);
        let nx = (fx.ceil() as i32).clamp(1, 4);
        let ny = (fy.ceil() as i32).clamp(1, 4);
        let total = (nx * ny) as f32;

        // Échantillon bilinéaire (canaux prémultipliés) ; None hors de l'image.
        let echantillon = |u: f32, v: f32| -> Option<[f32; 4]> {
            if u < 0.0 || v < 0.0 || u >= sl as f32 || v >= sh as f32 {
                return None;
            }
            let u = (u - 0.5).clamp(0.0, (sl - 1) as f32);
            let v = (v - 0.5).clamp(0.0, (sh - 1) as f32);
            let (x0, y0) = (u.floor() as i32, v.floor() as i32);
            let (x1, y1) = ((x0 + 1).min(sl - 1), (y0 + 1).min(sh - 1));
            let (tx, ty) = (u - x0 as f32, v - y0 as f32);
            let pixel = |x: i32, y: i32| source[(y * sl + x) as usize];
            let poids = [
                (pixel(x0, y0), (1.0 - tx) * (1.0 - ty)),
                (pixel(x1, y0), tx * (1.0 - ty)),
                (pixel(x0, y1), (1.0 - tx) * ty),
                (pixel(x1, y1), tx * ty),
            ];
            let mut sortie = [0.0f32; 4];
            for (p, w) in poids {
                sortie[0] += ((p >> 24) & 0xFF) as f32 * w;
                sortie[1] += ((p >> 16) & 0xFF) as f32 * w;
                sortie[2] += ((p >> 8) & 0xFF) as f32 * w;
                sortie[3] += (p & 0xFF) as f32 * w;
            }
            Some(sortie)
        };

        for y in ya..=yb {
            for x in xa..=xb {
                let mut somme = [0.0f32; 4];
                for j in 0..ny {
                    for i in 0..nx {
                        let px = x as f32 + (i as f32 + 0.5) / nx as f32;
                        let py = y as f32 + (j as f32 + 0.5) / ny as f32;
                        if let Some(e) = echantillon((px - gauche) * fx, (py - haut) * fy) {
                            for c in 0..4 {
                                somme[c] += e[c];
                            }
                        }
                    }
                }
                let alpha = somme[0] / total; // 0..255
                // Découpe dans la forme choisie (bords anti-aliasés) : les icônes carrées
                // deviennent rondes / arrondies, et les coins noirs ou blancs disparaissent.
                let masque = (0.5
                    - distance_forme(forme, x as f32 + 0.5 - centre_x, y as f32 + 0.5 - centre_y, taille / 2.0))
                .clamp(0.0, 1.0);
                if alpha < 0.5 || masque <= 0.0 {
                    continue;
                }
                // Retour à des canaux non prémultipliés pour `melanger`.
                let canal = |c: f32| ((c / total) / alpha * 255.0 + 0.5).clamp(0.0, 255.0) as u32;
                let couleur = (canal(somme[1]) << 16) | (canal(somme[2]) << 8) | canal(somme[3]);
                self.melanger(x, y, couleur, (alpha / 255.0).min(1.0) * masque);
            }
        }
    }

    /// Engrenage (icône « paramètres ») : 8 dents, trou central, anti-aliasing 4x4.
    pub fn engrenage(&mut self, centre_x: f32, centre_y: f32, rayon_externe: f32, couleur: u32) {
        const DENTS: f32 = 8.0;
        let rayon_corps = rayon_externe * 0.76;
        let rayon_trou = rayon_externe * 0.33;
        let Some((xa, ya, xb, yb)) = self.boite(
            centre_x - rayon_externe,
            centre_y - rayon_externe,
            centre_x + rayon_externe,
            centre_y + rayon_externe,
        ) else {
            return;
        };
        for y in ya..=yb {
            for x in xa..=xb {
                let mut dedans = 0;
                for sous_y in 0..4 {
                    for sous_x in 0..4 {
                        let dx = x as f32 + (sous_x as f32 + 0.5) / 4.0 - centre_x;
                        let dy = y as f32 + (sous_y as f32 + 0.5) / 4.0 - centre_y;
                        let rayon = (dx * dx + dy * dy).sqrt();
                        let phase = (dy.atan2(dx) / TAU * DENTS).rem_euclid(1.0);
                        let limite = if phase < 0.5 { rayon_externe } else { rayon_corps };
                        if rayon < limite && rayon > rayon_trou {
                            dedans += 1;
                        }
                    }
                }
                self.melanger(x, y, couleur, dedans as f32 / 16.0);
            }
        }
    }

    // ───────────── Texte ─────────────

    #[allow(clippy::too_many_arguments)]
    pub fn texte(
        &mut self,
        rect: Rect4,
        texte: &str,
        couleur: u32,
        px: i32,
        gras: bool,
        align: Align,
        multiligne: bool,
    ) {
        if texte.is_empty() || rect.2 <= rect.0 || rect.3 <= rect.1 {
            return;
        }
        self.textes.push(CommandeTexte {
            texte: texte.to_string(),
            rect,
            clip: self.clip,
            couleur,
            px,
            gras,
            align,
            multiligne,
        });
    }
}

/// Distance signée (négative à l'intérieur) d'un pixel à un rectangle arrondi.
fn distance_rect(x: i32, y: i32, cx: f32, cy: f32, demi_l: f32, demi_h: f32, rayon: f32) -> f32 {
    let rayon = rayon.min(demi_l).min(demi_h);
    let px = x as f32 + 0.5 - cx;
    let py = y as f32 + 0.5 - cy;
    let qx = px.abs() - (demi_l - rayon);
    let qy = py.abs() - (demi_h - rayon);
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - rayon
}

/// Distance signée approximative (en pixels) à la forme d'une icône de demi-côté `demi`.
fn distance_forme(forme: Forme, px: f32, py: f32, demi: f32) -> f32 {
    match forme {
        Forme::Rond => (px * px + py * py).sqrt() - demi,
        Forme::Carre => {
            let rayon = demi * 0.16;
            let qx = px.abs() - (demi - rayon);
            let qy = py.abs() - (demi - rayon);
            (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - rayon
        }
        Forme::Squircle => {
            // Superellipse |x|^5 + |y|^5 = demi^5 (le « squircle » façon iOS).
            const N: f32 = 5.0;
            let v = ((px.abs() / demi).powf(N) + (py.abs() / demi).powf(N)).powf(1.0 / N);
            (v - 1.0) * demi * 0.9
        }
    }
}

fn signe(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    (p.0 - b.0) * (a.1 - b.1) - (a.0 - b.0) * (p.1 - b.1)
}

fn point_dans_triangle(p: (f32, f32), a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let d1 = signe(p, a, b);
    let d2 = signe(p, b, c);
    let d3 = signe(p, c, a);
    let negatif = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let positif = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(negatif && positif)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remplissage_alpha_premultiplie() {
        let mut tampon = vec![0u32; 4 * 4];
        let mut s = Surface::nouvelle(&mut tampon, 4, 4, 0, 0);
        s.remplir_a(0, 0, 4, 4, 0xFF0000, 0.5);
        let p = s.pixels[0];
        assert_eq!(p >> 24, 128);
        assert_eq!((p >> 16) & 0xFF, 128); // rouge prémultiplié
        assert_eq!(p & 0xFF, 0);
    }

    #[test]
    fn clip_respecte() {
        let mut tampon = vec![0u32; 4 * 4];
        let mut s = Surface::nouvelle(&mut tampon, 4, 4, 0, 0);
        s.clip = (0, 2, 4, 4);
        s.remplir(0, 0, 4, 4, 0xFFFFFF);
        assert_eq!(s.pixels[0], 0);
        assert_eq!(s.pixels[2 * 4], 0xFFFFFFFF);
    }

    #[test]
    fn alpha_minimum_et_coins() {
        let mut tampon = vec![0u32; 20 * 20];
        let mut s = Surface::nouvelle(&mut tampon, 20, 20, 0, 0);
        s.remplir(0, 0, 20, 20, 0x112233);
        s.arrondir_coins(6.0);
        assert!(s.pixels[0] >> 24 < 10); // coin quasi transparent
        assert_eq!(s.pixels[10 * 20 + 10] >> 24, 255);
        s.alpha_minimum();
        assert!(s.pixels.iter().all(|p| p >> 24 >= 1));
    }
}
