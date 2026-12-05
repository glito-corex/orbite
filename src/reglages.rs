//! Réglages de l'application : modèle, palettes de thèmes et sauvegarde sur disque.
//! Module 100 % Rust (aucun appel Windows) : facile à tester.

use std::fs;
use std::io::Read;
use std::path::PathBuf;

/// Taille maximale acceptée pour le fichier de réglages (il fait moins de 1 Ko normalement).
const TAILLE_MAX_INI: u64 = 64 * 1024;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum ModeFond {
    Couleur,
    Image,
    Transparent,
    Floute,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Theme {
    Aucun,
    Clair,
    Sombre,
    Auto,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Forme {
    Rond,
    Carre,
    Squircle,
}

/// Pastilles de couleur proposées pour le fond (la première pastille « Auto » suit le thème).
pub const COULEURS_FOND: [u32; 12] = [
    0x1E1E22, 0x0F172A, 0x1E3A5F, 0x14532D, 0x4C1D95, 0x7F1D1D, 0x78350F, 0x0F766E, 0xF3F3F6,
    0xE8DCC8, 0xBFD7EA, 0xF4C7D3,
];

/// Couleurs d'accent proposées (interrupteurs, sélections, boutons principaux).
pub const COULEURS_ACCENT: [u32; 8] =
    [0x4C8DFF, 0x8B5CF6, 0xEC4899, 0xEF4444, 0xF97316, 0xEAB308, 0x22C55E, 0x14B8A6];

/// Raccourci global par défaut : Ctrl + Alt + O.
pub const RACCOURCI_GLOBAL_DEFAUT: Raccourci = Raccourci::nouveau(true, true, false, 0x4F);

pub const OPACITE_MIN: i32 = 0;
pub const OPACITE_MAX: i32 = 100;
pub const ICONE_MIN: i32 = 32;
pub const ICONE_MAX: i32 = 96;
pub const NOM_MIN: i32 = 9;
pub const NOM_MAX: i32 = 20;

/// Actions déclenchables au clavier (dans cet ordre : indice = position dans `Reglages::raccourcis`).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Action {
    Parametres,
    AjouterApp,
    Reduire,
    Agrandir,
    Rechercher,
}

pub const ACTIONS: [Action; 5] =
    [Action::Parametres, Action::AjouterApp, Action::Reduire, Action::Agrandir, Action::Rechercher];

impl Action {
    pub fn nom(self) -> &'static str {
        match self {
            Action::Parametres => "Ouvrir / fermer les paramètres",
            Action::AjouterApp => "Ajouter une application",
            Action::Reduire => "Réduire la fenêtre",
            Action::Agrandir => "Agrandir / restaurer la fenêtre",
            Action::Rechercher => "Rechercher une application",
        }
    }
}

/// Combinaison de touches. `touche` = code de touche virtuelle Windows (0 = aucun raccourci).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Raccourci {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub touche: u32,
}

impl Raccourci {
    pub const AUCUN: Raccourci = Raccourci { ctrl: false, alt: false, shift: false, touche: 0 };

    pub const fn nouveau(ctrl: bool, alt: bool, shift: bool, touche: u32) -> Self {
        Raccourci { ctrl, alt, shift, touche }
    }

    pub fn est_vide(&self) -> bool {
        self.touche == 0
    }

    /// « Ctrl + Maj + N », « F11 », « Aucun ».
    pub fn libelle(&self) -> String {
        if self.est_vide() {
            return "Aucun".to_string();
        }
        let mut parties: Vec<String> = Vec::new();
        if self.ctrl {
            parties.push("Ctrl".into());
        }
        if self.alt {
            parties.push("Alt".into());
        }
        if self.shift {
            parties.push("Maj".into());
        }
        parties.push(nom_touche(self.touche));
        parties.join(" + ")
    }

    pub fn serialiser(&self) -> String {
        if self.est_vide() {
            return "aucun".to_string();
        }
        let mut s = String::new();
        if self.ctrl {
            s.push_str("ctrl+");
        }
        if self.alt {
            s.push_str("alt+");
        }
        if self.shift {
            s.push_str("maj+");
        }
        s.push_str(&self.touche.to_string());
        s
    }

    /// Modificateurs au format de RegisterHotKey (MOD_ALT = 1, MOD_CONTROL = 2, MOD_SHIFT = 4)
    /// plus MOD_NOREPEAT (0x4000) : un appui long ne déclenche qu'une fois.
    pub fn modificateurs_systeme(&self) -> u32 {
        (self.alt as u32) | ((self.ctrl as u32) << 1) | ((self.shift as u32) << 2) | 0x4000
    }

    pub fn analyser(texte: &str) -> Option<Raccourci> {
        let mut r = Raccourci::AUCUN;
        for morceau in texte.split('+') {
            match morceau.trim() {
                "ctrl" => r.ctrl = true,
                "alt" => r.alt = true,
                "maj" => r.shift = true,
                "aucun" | "" => return Some(Raccourci::AUCUN),
                nombre => r.touche = nombre.parse::<u32>().ok().filter(|t| (1..=254).contains(t))?,
            }
        }
        Some(r)
    }
}

/// Nom lisible d'une touche virtuelle Windows.
pub fn nom_touche(vk: u32) -> String {
    match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(vk).map(String::from).unwrap_or_default(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0x60..=0x69 => format!("Pavé {}", vk - 0x60),
        0x08 => "Retour arrière".into(),
        0x09 => "Tab".into(),
        0x0D => "Entrée".into(),
        0x1B => "Échap".into(),
        0x20 => "Espace".into(),
        0x21 => "Page préc.".into(),
        0x22 => "Page suiv.".into(),
        0x23 => "Fin".into(),
        0x24 => "Début".into(),
        0x25 => "Gauche".into(),
        0x26 => "Haut".into(),
        0x27 => "Droite".into(),
        0x28 => "Bas".into(),
        0x2D => "Inser".into(),
        0x2E => "Suppr".into(),
        0xBB => "+".into(),
        0xBC => ",".into(),
        0xBD => "-".into(),
        0xBE => ".".into(),
        autre => format!("Touche {autre}"),
    }
}

/// Raccourcis par défaut, dans l'ordre de `ACTIONS`.
pub fn raccourcis_defaut() -> [Raccourci; 5] {
    [
        Raccourci::nouveau(true, false, false, 0xBC), // Ctrl + ,  : paramètres
        Raccourci::nouveau(true, false, false, 0x4E), // Ctrl + N  : ajouter une application
        Raccourci::nouveau(true, false, false, 0x4D), // Ctrl + M  : réduire
        Raccourci::nouveau(false, false, false, 0x7A), // F11      : agrandir / restaurer
        Raccourci::nouveau(true, false, false, 0x46), // Ctrl + F  : rechercher
    ]
}

/// Boutons de l'interface qu'on peut afficher ou cacher (Paramètres › Écran d'accueil).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Bascule {
    /// Engrenage de la barre du haut.
    Parametres,
    /// Case « + » de l'accueil.
    Ajout,
    /// Loupe de la barre du haut.
    Recherche,
    /// Boutons de fenêtre (ronds rouge / jaune / vert).
    Fermer,
    Reduire,
    Agrandir,
    /// Le bouton Fermer (et Alt + F4) cache la fenêtre dans la zone de notification au lieu de quitter.
    ZoneNotification,
    /// Orbite se lance avec la session Windows.
    Demarrage,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Reglages {
    pub afficher_parametres: bool,
    pub afficher_ajout: bool,
    pub afficher_recherche: bool,
    pub afficher_fermer: bool,
    pub afficher_reduire: bool,
    pub afficher_agrandir: bool,
    pub fermer_vers_zone: bool,
    pub demarrer_avec_windows: bool,
    /// Raccourci actif même quand Orbite n'a pas le focus : affiche / cache la fenêtre.
    pub raccourci_global: Raccourci,
    /// None = couleur d'accent du thème.
    pub accent: Option<u32>,
    pub raccourcis: [Raccourci; 5],
    pub fond: ModeFond,
    /// None = couleur du thème.
    pub couleur: Option<u32>,
    pub image: String,
    pub theme: Theme,
    pub opacite: i32,
    pub forme: Forme,
    pub taille_icone: i32,
    pub taille_nom: i32,
}

impl Reglages {
    pub fn defaut() -> Self {
        Reglages {
            afficher_parametres: true,
            afficher_ajout: true,
            afficher_recherche: true,
            afficher_fermer: true,
            afficher_reduire: true,
            afficher_agrandir: true,
            fermer_vers_zone: true,
            demarrer_avec_windows: false,
            raccourci_global: RACCOURCI_GLOBAL_DEFAUT,
            accent: None,
            fond: ModeFond::Couleur,
            couleur: None,
            image: String::new(),
            theme: Theme::Sombre,
            opacite: 100,
            forme: Forme::Squircle,
            taille_icone: 64,
            taille_nom: 12,
            raccourcis: raccourcis_defaut(),
        }
    }

    /// Affiche ou cache un bouton. Retourne false si c'est refusé : on ne cache pas l'engrenage
    /// tant qu'aucun raccourci ne permet de rouvrir les paramètres.
    pub fn basculer(&mut self, bouton: Bascule) -> bool {
        let champ = match bouton {
            Bascule::Parametres => &mut self.afficher_parametres,
            Bascule::Ajout => &mut self.afficher_ajout,
            Bascule::Recherche => &mut self.afficher_recherche,
            Bascule::Fermer => &mut self.afficher_fermer,
            Bascule::Reduire => &mut self.afficher_reduire,
            Bascule::Agrandir => &mut self.afficher_agrandir,
            Bascule::ZoneNotification => &mut self.fermer_vers_zone,
            Bascule::Demarrage => &mut self.demarrer_avec_windows,
        };
        *champ = !*champ;
        self.garantir_acces()
    }

    /// Garde-fou : sans engrenage ET sans raccourci « paramètres », on ne pourrait plus rouvrir
    /// les paramètres. Dans ce cas l'engrenage est réaffiché. Retourne false si on a dû corriger.
    pub fn garantir_acces(&mut self) -> bool {
        if !self.afficher_parametres && self.raccourcis[0].est_vide() {
            self.afficher_parametres = true;
            return false;
        }
        true
    }

    /// La fenêtre doit-elle laisser voir le bureau (fenêtre « en couches » avec alpha par pixel) ?
    pub fn fenetre_en_couches(&self) -> bool {
        matches!(self.fond, ModeFond::Transparent | ModeFond::Floute) || self.opacite < 100
    }

    pub fn opacite_f(&self) -> f32 {
        self.opacite as f32 / 100.0
    }

    fn dossier(nom: &str) -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA").or_else(|| std::env::var_os("HOME"))?;
        let mut chemin = PathBuf::from(base);
        chemin.push(nom);
        Some(chemin)
    }

    pub fn chemin() -> Option<PathBuf> {
        Self::dossier("Orbite")
    }

    pub fn charger() -> Self {
        let mut r = Reglages::defaut();
        let Some(mut chemin) = Self::chemin() else { return r };
        chemin.push("reglages.ini");
        // Migration : avant le renommage en Orbite, les réglages étaient dans « hotbar-win32 ».
        if !chemin.exists() {
            if let Some(mut ancien) = Self::dossier("hotbar-win32") {
                ancien.push("reglages.ini");
                if ancien.exists() {
                    chemin = ancien;
                }
            }
        }
        // Lecture bornée et tolérante : un fichier énorme ou mal encodé (ou avec BOM UTF-8,
        // typique du Bloc-notes) ne doit ni saturer la mémoire ni faire perdre tous les réglages.
        if let Ok(fichier) = fs::File::open(chemin) {
            let mut octets = Vec::new();
            if fichier.take(TAILLE_MAX_INI).read_to_end(&mut octets).is_ok() {
                let texte = String::from_utf8_lossy(&octets);
                r.analyser(texte.trim_start_matches('\u{feff}'));
            }
        }
        r
    }

    pub fn analyser(&mut self, texte: &str) {
        for ligne in texte.lines() {
            let Some((cle, valeur)) = ligne.split_once('=') else { continue };
            let valeur = valeur.trim();
            match cle.trim() {
                "fond" => {
                    self.fond = match valeur {
                        "image" => ModeFond::Image,
                        "transparent" => ModeFond::Transparent,
                        "floute" => ModeFond::Floute,
                        _ => ModeFond::Couleur,
                    }
                }
                "couleur" => self.couleur = u32::from_str_radix(valeur, 16).ok().map(|c| c & 0xFFFFFF),
                "image" => self.image = valeur.to_string(),
                "theme" => {
                    self.theme = match valeur {
                        "aucun" => Theme::Aucun,
                        "clair" => Theme::Clair,
                        "auto" => Theme::Auto,
                        _ => Theme::Sombre,
                    }
                }
                "opacite" => {
                    if let Ok(v) = valeur.parse::<i32>() {
                        self.opacite = v.clamp(OPACITE_MIN, OPACITE_MAX);
                    }
                }
                "forme" => {
                    self.forme = match valeur {
                        "rond" => Forme::Rond,
                        "carre" => Forme::Carre,
                        _ => Forme::Squircle,
                    }
                }
                "taille_icone" => {
                    if let Ok(v) = valeur.parse::<i32>() {
                        self.taille_icone = v.clamp(ICONE_MIN, ICONE_MAX);
                    }
                }
                "taille_nom" => {
                    if let Ok(v) = valeur.parse::<i32>() {
                        self.taille_nom = v.clamp(NOM_MIN, NOM_MAX);
                    }
                }
                "bouton_parametres" => self.afficher_parametres = valeur != "0",
                "bouton_ajout" => self.afficher_ajout = valeur != "0",
                "bouton_recherche" => self.afficher_recherche = valeur != "0",
                "bouton_fermer" => self.afficher_fermer = valeur != "0",
                "bouton_reduire" => self.afficher_reduire = valeur != "0",
                "bouton_agrandir" => self.afficher_agrandir = valeur != "0",
                "fermer_vers_zone" => self.fermer_vers_zone = valeur != "0",
                "demarrage_windows" => self.demarrer_avec_windows = valeur != "0",
                "raccourci_global" => {
                    if let Some(r) = Raccourci::analyser(valeur) {
                        self.raccourci_global = r;
                    }
                }
                "accent" => self.accent = u32::from_str_radix(valeur, 16).ok().map(|c| c & 0xFFFFFF),
                cle if cle.starts_with("raccourci_") => {
                    let indice = cle["raccourci_".len()..].parse::<usize>().ok();
                    if let (Some(i), Some(r)) = (indice.filter(|i| *i < ACTIONS.len()), Raccourci::analyser(valeur)) {
                        self.raccourcis[i] = r;
                    }
                }
                _ => {}
            }
        }
        self.garantir_acces();
    }

    pub fn serialiser(&self) -> String {
        let fond = match self.fond {
            ModeFond::Couleur => "couleur",
            ModeFond::Image => "image",
            ModeFond::Transparent => "transparent",
            ModeFond::Floute => "floute",
        };
        let theme = match self.theme {
            Theme::Aucun => "aucun",
            Theme::Clair => "clair",
            Theme::Sombre => "sombre",
            Theme::Auto => "auto",
        };
        let forme = match self.forme {
            Forme::Rond => "rond",
            Forme::Carre => "carre",
            Forme::Squircle => "squircle",
        };
        let couleur = match self.couleur {
            Some(c) => format!("{:06X}", c),
            None => "auto".to_string(),
        };
        let mut sortie = format!(
            "fond={}\ncouleur={}\nimage={}\ntheme={}\nopacite={}\nforme={}\ntaille_icone={}\ntaille_nom={}\n",
            fond, couleur, self.image, theme, self.opacite, forme, self.taille_icone, self.taille_nom
        );
        sortie.push_str(&format!("raccourci_global={}\n", self.raccourci_global.serialiser()));
        if let Some(a) = self.accent {
            sortie.push_str(&format!("accent={:06X}\n", a));
        }
        for (i, r) in self.raccourcis.iter().enumerate() {
            sortie.push_str(&format!("raccourci_{}={}\n", i, r.serialiser()));
        }
        for (cle, visible) in [
            ("bouton_parametres", self.afficher_parametres),
            ("bouton_ajout", self.afficher_ajout),
            ("bouton_recherche", self.afficher_recherche),
            ("bouton_fermer", self.afficher_fermer),
            ("bouton_reduire", self.afficher_reduire),
            ("bouton_agrandir", self.afficher_agrandir),
            ("fermer_vers_zone", self.fermer_vers_zone),
            ("demarrage_windows", self.demarrer_avec_windows),
        ] {
            sortie.push_str(&format!("{}={}\n", cle, if visible { 1 } else { 0 }));
        }
        sortie
    }

    pub fn enregistrer(&self) {
        let Some(mut chemin) = Self::chemin() else { return };
        let _ = fs::create_dir_all(&chemin);
        let mut final_ = chemin.clone();
        final_.push("reglages.ini");
        chemin.push("reglages.ini.tmp");
        // Écriture atomique : fichier temporaire puis renommage. Un arrêt en plein milieu de
        // l'écriture ne laisse plus un reglages.ini tronqué.
        if fs::write(&chemin, self.serialiser()).is_ok() {
            if fs::rename(&chemin, &final_).is_err() {
                let _ = fs::remove_file(&chemin);
            }
        }
    }
}

// ───────────────────────────── Palettes ─────────────────────────────

/// Couleur 0xRRGGBB + opacité (0.0 à 1.0).
#[derive(Copy, Clone)]
pub struct Teinte {
    pub rgb: u32,
    pub a: f32,
}

const fn t(rgb: u32) -> Teinte {
    Teinte { rgb, a: 1.0 }
}

fn ta(rgb: u32, a: f32) -> Teinte {
    Teinte { rgb, a }
}

pub struct Palette {
    #[allow(dead_code)]
    pub sombre: bool,
    /// Couleur de base de l'interface (utilisée pour Transparent / Flouté / couleur « Auto »).
    pub base: u32,
    pub hotbar: Teinte,
    pub separation: Teinte,
    pub bordure: Teinte,
    pub carte: Teinte,
    pub carte_bord: Teinte,
    pub survol: Teinte,
    pub appuye: Teinte,
    pub piste: Teinte,
    pub texte: u32,
    pub texte_discret: u32,
    pub titre_actif: u32,
    pub titre_inactif: u32,
    pub icone_active: u32,
    pub icone_inactive: u32,
    pub accent: u32,
    pub accent_texte: u32,
    pub feu_inactif: u32,
    pub feu_inactif_bord: u32,
    pub feu_inactif_symbole: u32,
}

pub fn luminance(rgb: u32) -> f32 {
    let r = ((rgb >> 16) & 0xFF) as f32;
    let g = ((rgb >> 8) & 0xFF) as f32;
    let b = (rgb & 0xFF) as f32;
    (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0
}

pub fn melanger_couleurs(a: u32, b: u32, p: f32) -> u32 {
    // `p` borné : hors de [0, 1] un canal dépasserait 255 et déborderait sur le canal voisin.
    let p = if p.is_nan() { 0.0 } else { p.clamp(0.0, 1.0) };
    let canal = |dec: u32| -> u32 {
        let x = ((a >> dec) & 0xFF) as f32;
        let y = ((b >> dec) & 0xFF) as f32;
        ((x + (y - x) * p + 0.5) as u32).min(255)
    };
    (canal(16) << 16) | (canal(8) << 8) | canal(0)
}

impl Palette {
    pub fn sombre_fixe() -> Self {
        Palette {
            sombre: true,
            base: 0x1E1E22,
            hotbar: t(0x2A2A2F),
            separation: t(0x3A3A40),
            bordure: t(0x55555B),
            carte: t(0x2A2A30),
            carte_bord: t(0x3A3A42),
            survol: t(0x3A3A42),
            appuye: t(0x4A4A52),
            piste: t(0x45454D),
            texte: 0xE6E6EA,
            texte_discret: 0x9A9AA2,
            titre_actif: 0xD0D0D6,
            titre_inactif: 0x77777D,
            icone_active: 0xC9C9CF,
            icone_inactive: 0x8A8A90,
            accent: 0x4C8DFF,
            accent_texte: 0xFFFFFF,
            feu_inactif: 0x4B4B50,
            feu_inactif_bord: 0x5C5C62,
            feu_inactif_symbole: 0x2A2A2F,
        }
    }

    pub fn clair_fixe() -> Self {
        Palette {
            sombre: false,
            base: 0xF3F3F6,
            hotbar: t(0xE6E6EB),
            separation: t(0xD2D2D8),
            bordure: t(0xB9B9C0),
            carte: t(0xFFFFFF),
            carte_bord: t(0xDCDCE2),
            survol: t(0xEBEBF0),
            appuye: t(0xDEDEE5),
            piste: t(0xCFCFD8),
            texte: 0x1E1E24,
            texte_discret: 0x6C6C75,
            titre_actif: 0x3A3A42,
            titre_inactif: 0x9A9AA2,
            icone_active: 0x55555D,
            icone_inactive: 0x9A9AA2,
            accent: 0x2F6FEB,
            accent_texte: 0xFFFFFF,
            feu_inactif: 0xCFCFD5,
            feu_inactif_bord: 0xBBBBC2,
            feu_inactif_symbole: 0x6A6A70,
        }
    }

    /// Thème « Aucun » : aucun habillage. Les surfaces sont de simples voiles
    /// transparents, le fond reste brut et seul le texte s'adapte à sa luminosité.
    pub fn aucun(fond_sombre: bool) -> Self {
        let texte = if fond_sombre { 0xF2F2F5 } else { 0x16161A };
        Palette {
            sombre: fond_sombre,
            base: if fond_sombre { 0x141416 } else { 0xF0F0F2 },
            hotbar: ta(texte, 0.0),
            separation: ta(texte, 0.12),
            bordure: ta(texte, 0.22),
            carte: ta(texte, 0.06),
            carte_bord: ta(texte, 0.12),
            survol: ta(texte, 0.10),
            appuye: ta(texte, 0.16),
            piste: ta(texte, 0.22),
            texte,
            texte_discret: if fond_sombre { 0xD2D2DA } else { 0x34343A },
            titre_actif: texte,
            titre_inactif: if fond_sombre { 0xD2D2DA } else { 0x34343A },
            icone_active: texte,
            icone_inactive: if fond_sombre { 0xD2D2DA } else { 0x34343A },
            accent: 0x4C8DFF,
            accent_texte: 0xFFFFFF,
            feu_inactif: if fond_sombre { 0x4B4B50 } else { 0xCFCFD5 },
            feu_inactif_bord: if fond_sombre { 0x5C5C62 } else { 0xBBBBC2 },
            feu_inactif_symbole: if fond_sombre { 0x2A2A2F } else { 0x6A6A70 },
        }
    }

    /// Thème réellement appliqué (résout « Auto » avec le thème de Windows).
    pub fn theme_effectif(theme: Theme, systeme_sombre: bool) -> Theme {
        match theme {
            Theme::Auto => {
                if systeme_sombre {
                    Theme::Sombre
                } else {
                    Theme::Clair
                }
            }
            autre => autre,
        }
    }

    pub fn calculer(reglages: &Reglages, systeme_sombre: bool, luminance_fond: f32) -> Self {
        let mut palette = match Self::theme_effectif(reglages.theme, systeme_sombre) {
            Theme::Clair => Self::clair_fixe(),
            Theme::Aucun => Self::aucun(luminance_fond < 0.5),
            _ => Self::sombre_fixe(),
        };
        // Couleur d'accent choisie : le texte posé dessus reste lisible (clair ou foncé).
        if let Some(accent) = reglages.accent {
            palette.accent = accent;
            palette.accent_texte = if luminance(accent) > 0.6 { 0x1A1A1E } else { 0xFFFFFF };
        }
        palette
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aller_retour_sauvegarde() {
        let mut r = Reglages::defaut();
        r.fond = ModeFond::Floute;
        r.couleur = Some(0x123456);
        r.image = "C:\\x y\\a=b.png".into();
        r.theme = Theme::Aucun;
        r.opacite = 42;
        r.forme = Forme::Rond;
        r.taille_icone = 80;
        r.taille_nom = 15;
        r.raccourcis[1] = Raccourci::nouveau(true, true, true, 0x70);
        r.raccourcis[2] = Raccourci::AUCUN;
        r.afficher_ajout = false;
        r.afficher_recherche = false;
        r.afficher_reduire = false;
        r.afficher_parametres = false; // raccourci « paramètres » présent : autorisé
        let mut lu = Reglages::defaut();
        lu.analyser(&r.serialiser());
        assert_eq!(r, lu);
    }

    #[test]
    fn accent_et_raccourci_global_persistent() {
        let mut r = Reglages::defaut();
        assert_eq!(r.raccourci_global.libelle(), "Ctrl + Alt + O");
        r.accent = Some(COULEURS_ACCENT[2]);
        r.raccourci_global = Raccourci::nouveau(true, false, true, 0x4B);
        let mut lu = Reglages::defaut();
        lu.analyser(&r.serialiser());
        assert_eq!(lu.accent, Some(COULEURS_ACCENT[2]));
        assert_eq!(lu.raccourci_global, r.raccourci_global);
        assert_eq!(Palette::calculer(&lu, true, 0.1).accent, COULEURS_ACCENT[2]);
        assert_eq!(Raccourci::nouveau(true, true, false, 0x4F).modificateurs_systeme(), 0x4003);
    }

    #[test]
    fn engrenage_jamais_inaccessible() {
        let mut r = Reglages::defaut();
        assert!(r.basculer(Bascule::Parametres)); // caché, mais Ctrl+, reste disponible
        assert!(!r.afficher_parametres);
        r.raccourcis[0] = Raccourci::AUCUN;
        assert!(!r.garantir_acces()); // plus aucun accès : l'engrenage revient
        assert!(r.afficher_parametres);
        // Fichier édité à la main : même garde-fou.
        let mut lu = Reglages::defaut();
        lu.analyser("bouton_parametres=0\nraccourci_0=aucun\n");
        assert!(lu.afficher_parametres);
        // Les autres boutons se cachent sans condition.
        assert!(lu.basculer(Bascule::Fermer) && !lu.afficher_fermer);
    }

    #[test]
    fn raccourcis_libelles() {
        assert_eq!(Raccourci::nouveau(true, false, true, 0x4E).libelle(), "Ctrl + Maj + N");
        assert_eq!(Raccourci::nouveau(false, false, false, 0x7A).libelle(), "F11");
        assert_eq!(Raccourci::AUCUN.libelle(), "Aucun");
        let mut r = Reglages::defaut();
        r.analyser("raccourci_0=ctrl+9999\nraccourci_9=ctrl+65\nraccourci_1=abc\n");
        assert_eq!(r.raccourcis, raccourcis_defaut());
    }

    #[test]
    fn valeurs_bornees() {
        let mut r = Reglages::defaut();
        r.analyser("opacite=500\ntaille_icone=1\ntaille_nom=99\nn'importe quoi\n");
        assert_eq!((r.opacite, r.taille_icone, r.taille_nom), (100, ICONE_MIN, NOM_MAX));
    }

    #[test]
    fn melange_borne() {
        // Hors de [0, 1], aucun canal ne doit déborder sur le voisin.
        assert_eq!(melanger_couleurs(0x102030, 0xF0E0D0, 5.0), 0xF0E0D0);
        assert_eq!(melanger_couleurs(0x102030, 0xF0E0D0, -3.0), 0x102030);
        assert_eq!(melanger_couleurs(0x102030, 0xF0E0D0, f32::NAN), 0x102030);
    }

    #[test]
    fn couches() {
        let mut r = Reglages::defaut();
        assert!(!r.fenetre_en_couches());
        r.opacite = 99;
        assert!(r.fenetre_en_couches());
        r.opacite = 100;
        r.fond = ModeFond::Transparent;
        assert!(r.fenetre_en_couches());
    }
}
