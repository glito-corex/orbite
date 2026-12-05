//! Image de fond : image source (réduite à 1920 px max au chargement) et copie
//! « cover » à la taille de la fenêtre, recalculée seulement quand la taille change.

#[derive(Default)]
pub struct Fond {
    source: Vec<u32>,
    sl: i32,
    sh: i32,
    cache: Vec<u32>,
    cl: i32,
    ch: i32,
    pub luminance: f32,
    pub nom: String,
}

impl Fond {
    pub fn vide() -> Self {
        Fond::default()
    }

    pub fn a_image(&self) -> bool {
        self.sl > 0 && self.sh > 0 && self.source.len() == (self.sl * self.sh) as usize
    }

    pub fn definir(&mut self, pixels: Vec<u32>, largeur: i32, hauteur: i32, luminance: f32, nom: String) {
        self.source = pixels;
        self.sl = largeur;
        self.sh = hauteur;
        self.luminance = luminance;
        self.nom = nom;
        self.cache = Vec::new();
        self.cl = 0;
        self.ch = 0;
    }

    /// Libère la copie à la taille de la fenêtre (elle sera recalculée par `preparer`
    /// si on repasse en mode Image). L'image source est conservée.
    pub fn liberer_cache(&mut self) {
        self.cache = Vec::new();
        self.cl = 0;
        self.ch = 0;
    }

    pub fn vider(&mut self) {
        *self = Fond::default();
    }

    /// Prépare la copie à la taille de la fenêtre (recadrage « cover », interpolation bilinéaire).
    pub fn preparer(&mut self, largeur: i32, hauteur: i32) {
        if !self.a_image() || largeur <= 0 || hauteur <= 0 {
            return;
        }
        if self.cl == largeur && self.ch == hauteur && !self.cache.is_empty() {
            return;
        }
        let (sl, sh) = (self.sl, self.sh);
        let echelle = (largeur as f32 / sl as f32).max(hauteur as f32 / sh as f32);
        let decalage_x = (sl as f32 * echelle - largeur as f32) / 2.0;
        let decalage_y = (sh as f32 * echelle - hauteur as f32) / 2.0;

        // Colonnes précalculées : (indice gauche, indice droit, poids droit sur 256).
        let colonnes: Vec<(usize, usize, i32)> = (0..largeur)
            .map(|x| {
                let sx = ((x as f32 + 0.5 + decalage_x) / echelle - 0.5).clamp(0.0, (sl - 1) as f32);
                let x0 = sx.floor() as usize;
                let x1 = (x0 + 1).min(sl as usize - 1);
                (x0, x1, ((sx - x0 as f32) * 256.0) as i32)
            })
            .collect();

        let mut cache = vec![0u32; (largeur * hauteur) as usize];
        for y in 0..hauteur {
            let sy = ((y as f32 + 0.5 + decalage_y) / echelle - 0.5).clamp(0.0, (sh - 1) as f32);
            let y0 = sy.floor() as usize;
            let y1 = (y0 + 1).min(sh as usize - 1);
            let wy = ((sy - y0 as f32) * 256.0) as i32;
            let ligne0 = &self.source[y0 * sl as usize..(y0 + 1) * sl as usize];
            let ligne1 = &self.source[y1 * sl as usize..(y1 + 1) * sl as usize];
            let sortie = &mut cache[(y * largeur) as usize..((y + 1) * largeur) as usize];
            for (x, (x0, x1, wx)) in colonnes.iter().enumerate() {
                let (p00, p01, p10, p11) = (ligne0[*x0], ligne0[*x1], ligne1[*x0], ligne1[*x1]);
                let mut pixel = 0u32;
                for dec in [16u32, 8, 0] {
                    let c = |p: u32| ((p >> dec) & 0xFF) as i32;
                    let haut = c(p00) * (256 - wx) + c(p01) * wx;
                    let bas = c(p10) * (256 - wx) + c(p11) * wx;
                    let v = ((haut * (256 - wy) + bas * wy) >> 16).clamp(0, 255) as u32;
                    pixel |= v << dec;
                }
                sortie[x] = pixel;
            }
        }
        self.cache = cache;
        self.cl = largeur;
        self.ch = hauteur;
    }

    /// Copie prête à dessiner (pixels, largeur, hauteur).
    pub fn pret(&self) -> Option<(&[u32], i32, i32)> {
        if self.cache.is_empty() {
            None
        } else {
            Some((&self.cache, self.cl, self.ch))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_remplit_toute_la_fenetre() {
        let mut f = Fond::vide();
        f.definir(vec![0x112233; 40 * 20], 40, 20, 0.1, "x".into());
        f.preparer(30, 30);
        let (p, l, h) = f.pret().unwrap();
        assert_eq!((l, h), (30, 30));
        assert!(p.iter().all(|c| *c == 0x112233));
    }
}
