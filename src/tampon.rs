//! Tampon mémoire 32 bits (DIB) + rendu du texte GDI avec un alpha correct.
//!
//! GDI ne sait pas écrire de l'alpha. Pour chaque texte on le dessine donc en blanc
//! sur noir dans un petit DIB temporaire : la luminosité obtenue est la « couverture »
//! du texte, qu'on mélange ensuite dans le tampon principal avec la bonne couleur.

use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;
use std::slice;

use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW,
    SelectObject, SetBkMode, SetTextColor, SetViewportOrgEx, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};

use crate::dessin::{colorref, texte_large, Align, CommandeTexte, Surface};

/// Tampon mémoire couvrant uniquement la zone à repeindre (pas toute la fenêtre).
/// Les coordonnées de dessin restent celles de la fenêtre (origine décalée).
pub struct Tampon {
    pub contexte: HDC,
    bitmap: HBITMAP,
    ancien_objet: HGDIOBJ,
    pixels: *mut u32,
    pub zone: RECT,
}

impl Tampon {
    pub fn nouveau(reference: HDC, zone: RECT) -> Option<Tampon> {
        let largeur = zone.right - zone.left;
        let hauteur = zone.bottom - zone.top;
        if largeur <= 0 || hauteur <= 0 {
            return None;
        }
        // Garde-fou : `largeur * hauteur` doit tenir dans un i32 (sinon dépassement, puis
        // tranche mémoire de mauvaise taille dans `surface()`). Plafond : 256 Mpx.
        if (largeur as i64) * (hauteur as i64) > 256 * 1024 * 1024 {
            return None;
        }
        unsafe {
            let contexte = CreateCompatibleDC(reference);
            if contexte.is_null() {
                return None;
            }
            let mut informations: BITMAPINFO = zeroed();
            informations.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            informations.bmiHeader.biWidth = largeur;
            informations.bmiHeader.biHeight = -hauteur; // de haut en bas
            informations.bmiHeader.biPlanes = 1;
            informations.bmiHeader.biBitCount = 32;
            informations.bmiHeader.biCompression = BI_RGB as u32;

            let mut bits: *mut c_void = null_mut();
            let bitmap = CreateDIBSection(
                contexte,
                &informations,
                DIB_RGB_COLORS as u32,
                &mut bits,
                null_mut(),
                0,
            );
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(contexte);
                return None;
            }
            let ancien_objet = SelectObject(contexte, bitmap as HGDIOBJ);
            SetViewportOrgEx(contexte, -zone.left, -zone.top, null_mut());
            Some(Tampon { contexte, bitmap, ancien_objet, pixels: bits as *mut u32, zone })
        }
    }

    fn dimensions(&self) -> (i32, i32) {
        (self.zone.right - self.zone.left, self.zone.bottom - self.zone.top)
    }

    pub fn surface(&mut self) -> Surface<'_> {
        let (largeur, hauteur) = self.dimensions();
        let pixels = unsafe { slice::from_raw_parts_mut(self.pixels, (largeur * hauteur) as usize) };
        Surface::nouvelle(pixels, largeur, hauteur, self.zone.left, self.zone.top)
    }

    fn lire(&self) -> &[u32] {
        let (largeur, hauteur) = self.dimensions();
        unsafe { slice::from_raw_parts(self.pixels, (largeur * hauteur) as usize) }
    }
}

impl Drop for Tampon {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.contexte, self.ancien_objet);
            DeleteObject(self.bitmap as HGDIOBJ);
            DeleteDC(self.contexte);
        }
    }
}

unsafe fn creer_police(px: i32, gras: bool) -> *mut c_void {
    let nom = texte_large("Segoe UI");
    CreateFontW(
        -px.max(1),
        0,
        0,
        0,
        if gras { 600 } else { 400 }, // FW_SEMIBOLD / FW_NORMAL
        0,
        0,
        0,
        1, // DEFAULT_CHARSET
        0, // OUT_DEFAULT_PRECIS
        0, // CLIP_DEFAULT_PRECIS
        4, // ANTIALIASED_QUALITY (niveaux de gris : pas de ClearType, qui n'a pas d'alpha)
        0, // DEFAULT_PITCH | FF_DONTCARE
        nom.as_ptr(),
    )
}

/// Rend les textes empilés par la scène dans la surface.
/// `reference` : n'importe quel DC (celui de la fenêtre ou de l'écran).
pub unsafe fn rendre_textes(surface: &mut Surface, reference: HDC, textes: &[CommandeTexte]) {
    let limites = surface.limites();
    for commande in textes {
        let (gauche, haut, droite, bas) = commande.rect;
        let (largeur, hauteur) = (droite - gauche, bas - haut);
        // Limite de taille d'un texte. Elle était de 4096 px en largeur : sur un écran très
        // large (5K, 8K, plusieurs moniteurs) le titre de la hotbar, qui occupe toute la
        // largeur, disparaissait. On borne maintenant la surface totale du tampon temporaire.
        if largeur <= 0
            || hauteur <= 0
            || largeur > 16384
            || hauteur > 4096
            || (largeur as i64) * (hauteur as i64) > 8_000_000
        {
            continue;
        }
        // Partie visible (tampon ∩ clip du texte) : on saute les textes hors zone.
        let visible = (
            gauche.max(limites.0).max(commande.clip.0),
            haut.max(limites.1).max(commande.clip.1),
            droite.min(limites.2).min(commande.clip.2),
            bas.min(limites.3).min(commande.clip.3),
        );
        if visible.0 >= visible.2 || visible.1 >= visible.3 {
            continue;
        }

        let zone = RECT { left: gauche, top: haut, right: droite, bottom: bas };
        let Some(temporaire) = Tampon::nouveau(reference, zone) else { continue };
        let police = creer_police(commande.px, commande.gras);
        let ancienne = SelectObject(temporaire.contexte, police as HGDIOBJ);
        SetBkMode(temporaire.contexte, 1); // TRANSPARENT
        SetTextColor(temporaire.contexte, colorref(0xFFFFFF));

        let texte = texte_large(&commande.texte);
        let mut rect = zone;
        let alignement = match commande.align {
            Align::Gauche => 0x0,
            Align::Centre => 0x1,
            Align::Droite => 0x2,
        };
        // NOPREFIX | END_ELLIPSIS (une ligne) ou WORDBREAK (plusieurs lignes)
        let drapeaux = if commande.multiligne {
            alignement | 0x800 | 0x10
        } else {
            alignement | 0x4 | 0x20 | 0x800 | 0x8000 // VCENTER | SINGLELINE
        };
        DrawTextW(temporaire.contexte, texte.as_ptr(), -1, &mut rect, drapeaux);
        SelectObject(temporaire.contexte, ancienne);
        DeleteObject(police as HGDIOBJ);

        let masque = temporaire.lire();
        let saut = largeur as usize;
        surface.clip = commande.clip;
        for y in visible.1..visible.3 {
            let ligne = (y - haut) as usize * saut;
            for x in visible.0..visible.2 {
                let couverture = (masque[ligne + (x - gauche) as usize] & 0xFF) as f32 / 255.0;
                if couverture > 0.0 {
                    surface.melanger(x, y, commande.couleur, couverture);
                }
            }
        }
        surface.reinitialiser_clip();
    }
}
