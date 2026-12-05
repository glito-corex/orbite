//! Fenêtre Win32 sans barre de titre Windows : on retire la zone non-cliente
//! (WM_NCCALCSIZE) et on dit à Windows quelles zones sont « barre de titre »
//! (WM_NCHITTEST), ce qui garde le déplacement, le redimensionnement,
//! le snap Windows et le double-clic pour agrandir.
//!
//! Deux modes de rendu :
//! - opaque (par défaut) : peinture GDI double-tamponnée dans WM_PAINT ;
//! - « en couches » (fond Transparent / Flouté, ou opacité < 100 %) : on dessine tout
//!   dans un tampon ARGB et on l'affiche avec UpdateLayeredWindow.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmExtendFrameIntoClientArea, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromWindow, SetViewportOrgEx,
    ClientToScreen, ScreenToClient, UpdateWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT, SRCCOPY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::MARGINS;
use windows_sys::Win32::UI::HiDpi::{
    GetAwarenessFromDpiAwarenessContext, GetDpiForSystem, GetDpiForWindow, GetWindowDpiAwarenessContext,
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetMessageW, GetWindowRect,
    GetForegroundWindow, GetWindowLongPtrW, IsIconic, IsWindowVisible, IsZoomed, SetForegroundWindow, LoadCursorW, LoadIconW, PostMessageW, PostQuitMessage, RegisterClassExW,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, CREATESTRUCTW, CS_HREDRAW,
    CS_VREDRAW, CW_USEDEFAULT, GWLP_USERDATA, GWL_EXSTYLE, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT,
    HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, IDC_ARROW, MINMAXINFO,
    MSG, NCCALCSIZE_PARAMS, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SW_HIDE, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, WM_CLOSE, WM_DESTROY,
    WM_ERASEBKGND, WM_GETMINMAXINFO, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCACTIVATE,
    WM_NCCALCSIZE, WM_NCCREATE, WM_NCDESTROY, WM_NCHITTEST, WM_NCMOUSEMOVE, WM_PAINT, WM_SIZE,
    WNDCLASSEXW, WS_EX_LAYERED, WS_OVERLAPPEDWINDOW,
};

use crate::apps::{self, App, Categorie, Cible};
use crate::dessin::texte_large;
use crate::fond::Fond;
use crate::hotbar::{Bouton, Disposition, EtatVisuel};
use crate::icones;
use crate::natif;
use crate::page_reglages::{self, Controle, Page, Section, CAPTURE_GLOBAL};
use crate::reglages::{
    luminance, raccourcis_defaut, Action, Bascule, ModeFond, Palette, Raccourci, Reglages, Theme, ACTIONS, COULEURS_ACCENT,
    COULEURS_FOND, RACCOURCI_GLOBAL_DEFAUT,
};
use crate::sauvegarde;
use crate::scene::{self, ParamsScene};
use crate::tampon::{rendre_textes, Tampon};

const TITRE: &str = "Orbite";
const LARGEUR_INITIALE: i32 = 1100;
const HAUTEUR_INITIALE: i32 = 700;
const LARGEUR_MINIMALE: i32 = 480;
const HAUTEUR_MINIMALE: i32 = 320;
const EPAISSEUR_REDIMENSIONNEMENT: i32 = 6;
const RAYON_COINS: f32 = 8.0; // coins arrondis maison (fenêtre en couches)

// Messages dont on déclare soi-même la valeur (stables depuis Windows 95 / 10).
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_CAPTURECHANGED: u32 = 0x0215;
const WM_DPICHANGED: u32 = 0x02E0;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_KEYDOWN: u32 = 0x0100;
const WM_CHAR: u32 = 0x0102;
const WM_DROPFILES: u32 = 0x0233;
const WM_HOTKEY: u32 = 0x0312;
/// Identifiant du raccourci global (afficher / cacher Orbite).
const ID_RACCOURCI_GLOBAL: i32 = 1;
const WM_ICONE: u32 = 0x8002; // WM_APP + 2 : événements de l'icône de la zone de notification
const WM_SETCURSOR: u32 = 0x0020;
const WM_SETTINGCHANGE: u32 = 0x001A;
const WM_RENDU: u32 = 0x8001; // WM_APP + 1 : demande de rendu (fenêtre en couches)
const WM_RBUTTONUP: u32 = 0x0205;
const WM_SYSKEYDOWN: u32 = 0x0104;
const VK_ECHAP: u32 = 0x1B;
const LONGUEUR_MAX_NOM_APP: usize = 40;

struct Etat {
    survol: Cell<Bouton>,
    appuye: Cell<Bouton>,
    suivi_souris: Cell<bool>,
    active: Cell<bool>,
    parametres_ouverts: Cell<bool>,
    dpi: Cell<u32>,
    // Page de paramètres.
    survol_page: Cell<Controle>,
    appuye_page: Cell<Controle>,
    defilement: Cell<i32>,
    erreur_image: Cell<bool>,
    // Réglages et rendu.
    reglages: RefCell<Reglages>,
    fond: RefCell<Fond>,
    systeme_sombre: Cell<bool>,
    en_couches: Cell<bool>,
    flou: Cell<bool>,
    rendu_en_attente: Cell<bool>,
    // Accueil : applications reliées.
    apps: RefCell<Vec<App>>,
    categories: RefCell<Vec<Categorie>>,
    survol_case: Cell<Option<Cible>>,
    appuye_case: Cell<Option<Cible>>,
    defilement_accueil: Cell<i32>,
    // Recherche (loupe de la hotbar) et renommage d'une catégorie (paramètres).
    recherche_ouverte: Cell<bool>,
    requete: RefCell<String>,
    /// Glisser-déposer d'une app sur l'accueil : (indice, x, y) et point de départ du clic.
    /// Renommage d'une app sur l'accueil : (indice, texte tapé).
    renommage: RefCell<Option<(usize, String)>>,
    /// Vrai quand on quitte pour de bon (sinon « Fermer » peut juste cacher la fenêtre).
    quitter: Cell<bool>,
    /// App dont on est en train de choisir le raccourci clavier (clic droit › Raccourci clavier).
    capture_app: Cell<Option<usize>>,
    /// Résultat de la recherche dans le menu Démarrer : (nom, chemin, coché).
    scan: RefCell<Vec<(String, String, bool)>>,
    /// Vrai quand la sélection sur l'accueil vient du clavier (flèches) et non de la souris.
    clavier_actif: Cell<bool>,
    derniere_souris: Cell<(i32, i32)>,
    msg_barre: Cell<u32>,
    glisse: Cell<Option<(usize, i32, i32)>>,
    depart_glisse: Cell<(i32, i32)>,
    edition: RefCell<Option<(usize, String)>>,
    // Raccourcis clavier.
    section: Cell<Section>,
    capture: Cell<Option<usize>>,
    /// Nombre de rendus translucides à consigner dans diagnostic.txt après un changement de mode.
    diagnostic_restant: Cell<u8>,
}

/// Windows peut renvoyer 0 en cas d'échec : on retombe alors sur 96 DPI (100 %), sinon
/// l'échelle vaudrait 0 et plusieurs divisions entières de la mise en page paniqueraient.
fn dpi_valide(dpi: u32) -> u32 {
    if dpi == 0 {
        96
    } else {
        dpi
    }
}

fn mise_a_echelle(valeur: i32, dpi: u32) -> i32 {
    (valeur as i64 * dpi as i64 / 96) as i32
}

fn coordonnees(lparam: LPARAM) -> (i32, i32) {
    (
        (lparam & 0xFFFF) as u16 as i16 as i32,
        ((lparam >> 16) & 0xFFFF) as u16 as i16 as i32,
    )
}

/// Zone de dessin = zone « client » de Windows (origine 0, 0), en mode opaque comme en mode
/// translucide : mise en page, souris et dessin partagent ainsi le même repère.
unsafe fn rectangle_client(hwnd: HWND) -> RECT {
    let mut rectangle: RECT = zeroed();
    GetClientRect(hwnd, &mut rectangle);
    rectangle
}

/// Coordonnées d'un message souris (déjà relatives à la zone client).
unsafe fn coordonnees_souris(_hwnd: HWND, lparam: LPARAM) -> (i32, i32) {
    coordonnees(lparam)
}

unsafe fn disposition(hwnd: HWND, etat: &Etat) -> Disposition {
    Disposition::nouvelle(etat.dpi.get(), rectangle_client(hwnd).right, &etat.reglages.borrow())
        .avec_champ(etat.recherche_ouverte.get())
}

// ───────────────────────────── Rafraîchissement ─────────────────────────────

/// Demande un rendu : WM_PAINT (mode opaque) ou message groupé (mode en couches,
/// qui ne reçoit pas de WM_PAINT).
unsafe fn rafraichir(hwnd: HWND, etat: &Etat, zone: Option<&RECT>) {
    if etat.en_couches.get() {
        if !etat.rendu_en_attente.get() {
            etat.rendu_en_attente.set(true);
            // Si l'envoi échoue (file de messages pleine), on ne laisse pas le drapeau
            // coincé à « en attente » : ce serait un gel définitif de l'affichage.
            if PostMessageW(hwnd, WM_RENDU, 0, 0) == 0 {
                etat.rendu_en_attente.set(false);
            }
        }
    } else {
        InvalidateRect(hwnd, zone.map_or(null(), |z| z as *const RECT), 0);
    }
}

unsafe fn invalider_hotbar(hwnd: HWND, etat: &Etat) {
    let disposition = disposition(hwnd, etat);
    let zone = RECT { left: 0, top: 0, right: disposition.largeur, bottom: disposition.hauteur() };
    rafraichir(hwnd, etat, Some(&zone));
}

unsafe fn invalider_tout(hwnd: HWND, etat: &Etat) {
    rafraichir(hwnd, etat, None);
}

unsafe fn etat_visuel(hwnd: HWND, etat: &Etat) -> EtatVisuel {
    EtatVisuel {
        survol: etat.survol.get(),
        appuye: etat.appuye.get(),
        fenetre_active: etat.active.get(),
        agrandie: IsZoomed(hwnd) != 0,
        parametres_ouverts: etat.parametres_ouverts.get(),
        recherche_ouverte: etat.recherche_ouverte.get(),
        requete: etat.requete.borrow().clone(),
    }
}

/// Construit les paramètres de la scène (palette, disposition…) et appelle `f`.
unsafe fn avec_scene<R>(hwnd: HWND, etat: &Etat, f: impl FnOnce(&ParamsScene<'_>) -> R) -> R {
    let client = rectangle_client(hwnd);
    let reglages = etat.reglages.borrow();
    let fond = etat.fond.borrow();
    let luminance_fond = match reglages.fond {
        ModeFond::Image if fond.a_image() => fond.luminance,
        ModeFond::Couleur | ModeFond::Image => luminance(reglages.couleur.unwrap_or(0x1E1E22)),
        _ => 0.1,
    };
    let palette = Palette::calculer(&reglages, etat.systeme_sombre.get(), luminance_fond);
    let disposition = Disposition::nouvelle(etat.dpi.get(), client.right, &reglages)
        .avec_champ(etat.recherche_ouverte.get());
    let visuel = etat_visuel(hwnd, etat);
    let apps = etat.apps.borrow();
    let categories = etat.categories.borrow();
    let requete = requete_effective(etat);
    let renommage_courant = etat.renommage.borrow();
    let scan = etat.scan.borrow();
    let edition_courante = etat.edition.borrow();
    let edition = edition_courante.as_ref().map(|(i, texte)| (*i, texte.as_str()));
    let params = ParamsScene {
        reglages: &reglages,
        palette: &palette,
        fond: &fond,
        disposition: &disposition,
        visuel: &visuel,
        largeur: client.right,
        hauteur: client.bottom,
        defilement: etat.defilement.get(),
        survol_page: etat.survol_page.get(),
        appuye_page: etat.appuye_page.get(),
        erreur_image: etat.erreur_image.get(),
        systeme_sombre: etat.systeme_sombre.get(),
        titre: TITRE,
        section: etat.section.get(),
        capture: etat.capture.get(),
        apps: &apps,
        categories: &categories,
        requete: &requete,
        edition,
        survol_case: etat.survol_case.get(),
        appuye_case: etat.appuye_case.get(),
        defilement_accueil: etat.defilement_accueil.get(),
        glisse: etat.glisse.get(),
        renommage_app: match etat.capture_app.get() {
            Some(i) => Some((i, "Appuie sur une touche…", false)),
            None => renommage_courant.as_ref().map(|(i, texte)| (*i, texte.as_str(), true)),
        },
        scan: &scan,
    };
    f(&params)
}

/// Mise en page actuelle de la page de paramètres (None si fermée).
unsafe fn page_actuelle(hwnd: HWND, etat: &Etat) -> Option<Page> {
    if !etat.parametres_ouverts.get() {
        return None;
    }
    Some(avec_scene(hwnd, etat, |p| page_reglages::construire(&scene::contexte_page(p))))
}

unsafe fn controle_page(hwnd: HWND, etat: &Etat, x: i32, y: i32) -> Controle {
    match page_actuelle(hwnd, etat) {
        Some(page) => page.controle_a(x, y),
        None => Controle::Aucun,
    }
}

// ───────────────────────────── Accueil (applications) ─────────────────────────────

/// Texte de recherche appliqué à l'accueil (vide si la barre de recherche est fermée).
fn requete_effective(etat: &Etat) -> String {
    if etat.recherche_ouverte.get() {
        etat.requete.borrow().clone()
    } else {
        String::new()
    }
}

/// Disposition actuelle de l'accueil (mêmes calculs que le dessin).
unsafe fn accueil_actuel(hwnd: HWND, etat: &Etat) -> icones::Accueil {
    let client = rectangle_client(hwnd);
    let reglages = etat.reglages.borrow();
    let disposition = Disposition::nouvelle(etat.dpi.get(), client.right, &reglages)
        .avec_champ(etat.recherche_ouverte.get());
    let requete = requete_effective(etat);
    let blocs = apps::plan(&etat.apps.borrow(), &etat.categories.borrow(), &requete, reglages.afficher_ajout);
    icones::cases_accueil(
        &reglages,
        disposition.echelle,
        client.right,
        client.bottom,
        disposition.hauteur(),
        &blocs,
        etat.defilement_accueil.get(),
    )
}

/// Élément de l'accueil sous le point (None si Paramètres ouverts ou hors des éléments).
unsafe fn case_a(hwnd: HWND, etat: &Etat, x: i32, y: i32) -> Option<Cible> {
    if etat.parametres_ouverts.get() || y < disposition(hwnd, etat).hauteur() {
        return None;
    }
    accueil_actuel(hwnd, etat).cible_a(x, y)
}

unsafe fn lancer_app(hwnd: HWND, etat: &Etat, indice: usize) {
    let cible = etat.apps.borrow().get(indice).map(|a| (a.nom.clone(), a.chemin.clone()));
    if let Some((nom, chemin)) = cible {
        if !natif::lancer(hwnd, &chemin) {
            natif::avertir(hwnd, &format!("Impossible de lancer « {nom} ».\n\n{chemin}"));
        }
    }
}

/// Ajoute un programme à la liste (refusé s'il y est déjà ou si la liste est pleine).
fn ajouter_chemin(etat: &Etat, chemin: &str, categorie: &str) -> bool {
    let deja = etat.apps.borrow().iter().any(|a| a.chemin.eq_ignore_ascii_case(chemin));
    if deja || etat.apps.borrow().len() >= apps::MAX_APPS {
        return false;
    }
    let mut app = App::nouvelle(chemin);
    app.categorie = categorie.to_string();
    app.icone = natif::icone_fichier(chemin);
    let mut liste = etat.apps.borrow_mut();
    liste.push(app);
    apps::enregistrer(&liste);
    true
}

/// Bouton « + » : choisit un programme / jeu / raccourci et l'ajoute à l'accueil.
unsafe fn ajouter_app(hwnd: HWND, etat: &Etat) {
    // La boîte de dialogue est modale : aucune référence à l'état ne doit rester ouverte.
    let Some(chemin) = natif::choisir_application(hwnd) else { return };
    ajouter_chemin(etat, &chemin, "");
    invalider_tout(hwnd, etat);
}

/// Catégorie sous laquelle tombe un point de l'accueil : le dernier titre au-dessus du point
/// (aucun titre au-dessus = sans catégorie).
unsafe fn categorie_au_point(hwnd: HWND, etat: &Etat, y: i32) -> String {
    if etat.parametres_ouverts.get() {
        return String::new();
    }
    let accueil = accueil_actuel(hwnd, etat);
    let categories = etat.categories.borrow();
    accueil
        .elements
        .iter()
        .filter_map(|(cible, zone)| match cible {
            Cible::Entete(c) if zone.1 <= y => Some((zone.1, *c)),
            _ => None,
        })
        .max_by_key(|(haut, _)| *haut)
        .and_then(|(_, c)| categories.get(c).map(|cat| cat.nom.clone()))
        .unwrap_or_default()
}

/// Fin d'un glisser-déposer d'icône : sur une autre app, on prend sa place et sa catégorie ;
/// sur un titre, l'app passe dans cette catégorie ; ailleurs, rien ne change.
fn deposer(etat: &Etat, indice: usize, cible: Option<Cible>) {
    let categories = etat.categories.borrow();
    let mut liste = etat.apps.borrow_mut();
    if indice >= liste.len() {
        return;
    }
    match cible {
        Some(Cible::App(j)) if j != indice && j < liste.len() => {
            let categorie = liste[j].categorie.clone();
            let mut app = liste.remove(indice);
            app.categorie = categorie;
            let position = j.min(liste.len());
            liste.insert(position, app);
        }
        Some(Cible::Entete(c)) => {
            let Some(categorie) = categories.get(c) else { return };
            let mut app = liste.remove(indice);
            app.categorie = categorie.nom.clone();
            liste.push(app);
        }
        _ => return,
    }
    apps::enregistrer(&liste);
}

/// Menu clic droit sur une application : lancer, déplacer (dans sa catégorie), changer de
/// catégorie, retirer.
unsafe fn menu_app(hwnd: HWND, etat: &Etat, indice: usize, x: i32, y: i32) {
    const SANS_CATEGORIE: u32 = 100;
    const PREMIERE_CATEGORIE: u32 = 101;
    // Les emprunts sont relâchés avant d'ouvrir le menu (boucle de messages modale).
    let (gauche, droite, entrees) = {
        let liste = etat.apps.borrow();
        let categories = etat.categories.borrow();
        let Some(app) = liste.get(indice) else { return };
        let mut entrees: Vec<(u32, String)> = vec![
            (1, "Lancer".to_string()),
            (5, "Lancer en administrateur".to_string()),
            (6, "Ouvrir l'emplacement du fichier".to_string()),
            (7, "Renommer l'app…".to_string()),
            (8, "Changer l'icône…".to_string()),
        ];
        if !app.icone_perso.is_empty() {
            entrees.push((9, "Rétablir l'icône d'origine".to_string()));
        }
        entrees.push((10, format!("Raccourci clavier : {}…", app.raccourci.libelle())));
        if !app.raccourci.est_vide() {
            entrees.push((11, "Supprimer le raccourci clavier".to_string()));
        }
        let gauche = apps::voisin(&liste, indice, false);
        let droite = apps::voisin(&liste, indice, true);
        if gauche.is_some() {
            entrees.push((2, "Déplacer à gauche".to_string()));
        }
        if droite.is_some() {
            entrees.push((3, "Déplacer à droite".to_string()));
        }
        let coche = |actuelle: bool| if actuelle { "✓ " } else { "     " };
        entrees.push((SANS_CATEGORIE, format!("{}Sans catégorie", coche(app.categorie.is_empty()))));
        for (i, c) in categories.iter().enumerate() {
            entrees.push((
                PREMIERE_CATEGORIE + i as u32,
                format!("{}Catégorie : {}", coche(app.categorie == c.nom), c.nom),
            ));
        }
        entrees.push((4, "Retirer d'Orbite".to_string()));
        (gauche, droite, entrees)
    };
    let refs: Vec<(u32, &str)> = entrees.iter().map(|(id, t)| (*id, t.as_str())).collect();
    let choix = natif::menu_contextuel(hwnd, x, y, &refs);
    match choix {
        0 => {}
        1 => lancer_app(hwnd, etat, indice),
        5..=11 => {
            let cible = etat.apps.borrow().get(indice).map(|a| (a.nom.clone(), a.chemin.clone()));
            let Some((nom, chemin)) = cible else { return };
            match choix {
                5 => {
                    // 5 = refusé : c'est ce que renvoie Windows quand on annule la fenêtre UAC.
                    let code = natif::lancer_verbe(hwnd, "runas", &chemin);
                    if code <= 32 && code != 5 {
                        natif::avertir(hwnd, &format!("Impossible de lancer « {nom} » en administrateur.\n\n{chemin}"));
                    }
                }
                6 => {
                    if !natif::ouvrir_emplacement(hwnd, &chemin) {
                        natif::avertir(hwnd, &format!("Impossible d'ouvrir l'emplacement de « {nom} ».\n\n{chemin}"));
                    }
                }
                7 => {
                    valider_edition(etat);
                    *etat.renommage.borrow_mut() = Some((indice, nom));
                    invalider_tout(hwnd, etat);
                }
                8 => {
                    let Some(source) = natif::choisir_image(hwnd) else { return };
                    let extension = Path::new(&source).extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
                    let Some(dossier) = Reglages::chemin().map(|d| d.join("icones")) else { return };
                    let destination = dossier.join(apps::nom_fichier_icone(&chemin, &extension));
                    let copie = std::fs::create_dir_all(&dossier).and_then(|_| std::fs::copy(&source, &destination));
                    let icone = if copie.is_ok() { natif::charger_icone_image(&destination.to_string_lossy(), 256) } else { None };
                    match icone {
                        Some(icone) => {
                            let mut liste = etat.apps.borrow_mut();
                            if let Some(app) = liste.get_mut(indice) {
                                app.icone = Some(icone);
                                app.icone_perso = destination.to_string_lossy().into_owned();
                            }
                            apps::enregistrer(&liste);
                        }
                        None => natif::avertir(hwnd, "Impossible d'utiliser cette image comme icône."),
                    }
                    invalider_tout(hwnd, etat);
                }
                9 => {
                    {
                        let mut liste = etat.apps.borrow_mut();
                        if let Some(app) = liste.get_mut(indice) {
                            let _ = std::fs::remove_file(&app.icone_perso);
                            app.icone_perso.clear();
                            app.icone = natif::icone_fichier(&app.chemin);
                        }
                        apps::enregistrer(&liste);
                    }
                    invalider_tout(hwnd, etat);
                }
                10 => {
                    etat.renommage.replace(None);
                    etat.capture_app.set(Some(indice));
                    invalider_tout(hwnd, etat);
                }
                _ => {
                    {
                        let mut liste = etat.apps.borrow_mut();
                        if let Some(app) = liste.get_mut(indice) {
                            app.raccourci = Raccourci::AUCUN;
                        }
                        apps::enregistrer(&liste);
                    }
                    invalider_tout(hwnd, etat);
                }
            }
        }
        _ => {
            {
                let mut liste = etat.apps.borrow_mut();
                let categories = etat.categories.borrow();
                // L'état a pu changer pendant le menu : on revérifie l'indice.
                if indice < liste.len() {
                    match choix {
                        2 => {
                            if let Some(j) = gauche.filter(|j| *j < liste.len()) {
                                liste.swap(indice, j);
                            }
                        }
                        3 => {
                            if let Some(j) = droite.filter(|j| *j < liste.len()) {
                                liste.swap(indice, j);
                            }
                        }
                        4 => {
                            liste.remove(indice);
                        }
                        SANS_CATEGORIE => liste[indice].categorie.clear(),
                        c if c >= PREMIERE_CATEGORIE => {
                            if let Some(cat) = categories.get((c - PREMIERE_CATEGORIE) as usize) {
                                liste[indice].categorie = cat.nom.clone();
                            }
                        }
                        _ => {}
                    }
                    apps::enregistrer(&liste);
                }
            }
            etat.survol_case.set(None);
            invalider_tout(hwnd, etat);
        }
    }
}

// ───────────────────────────── Raccourcis clavier ─────────────────────────────

unsafe fn touche_enfoncee(vk: i32) -> bool {
    GetKeyState(vk) < 0
}

/// Touches qui ne comptent jamais seules (Maj, Ctrl, Alt, Windows).
fn est_modificateur(vk: u32) -> bool {
    matches!(vk, 0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0..=0xA5)
}

unsafe fn executer_action(hwnd: HWND, etat: &Etat, action: Action) {
    match action {
        Action::Parametres => executer(hwnd, etat, Bouton::Parametres),
        Action::AjouterApp => {
            if etat.parametres_ouverts.get() {
                fermer_parametres(hwnd, etat);
            }
            ajouter_app(hwnd, etat);
            etat.survol_case.set(None);
        }
        Action::Rechercher => {
            if etat.reglages.borrow().afficher_recherche {
                basculer_recherche(hwnd, etat);
            }
        }
        Action::Reduire => executer(hwnd, etat, Bouton::Reduire),
        Action::Agrandir => executer(hwnd, etat, Bouton::Agrandir),
    }
}

/// Vrai quand le clavier sert à écrire : renommage d'une catégorie, ou recherche sur l'accueil.
fn saisie_texte_active(etat: &Etat) -> bool {
    etat.edition.borrow().is_some()
        || etat.renommage.borrow().is_some()
        || (etat.recherche_ouverte.get() && !etat.parametres_ouverts.get())
}

/// Touches qui produisent du texte (lettres, chiffres, espace, ponctuation, retour arrière, entrée).
fn touche_de_texte(vk: u32) -> bool {
    matches!(vk, 0x08 | 0x0D | 0x20 | 0x30..=0x5A | 0x60..=0x6F | 0xBA..=0xE2)
}

/// Ouvre ou ferme la barre de recherche (la fermer efface le texte).
unsafe fn basculer_recherche(hwnd: HWND, etat: &Etat) {
    if etat.recherche_ouverte.get() {
        fermer_recherche_etat(etat);
    } else {
        if etat.parametres_ouverts.get() {
            fermer_parametres(hwnd, etat);
        }
        etat.recherche_ouverte.set(true);
        etat.defilement_accueil.set(0);
    }
    etat.survol.set(Bouton::Aucun);
    etat.survol_case.set(None);
    invalider_tout(hwnd, etat);
}

fn fermer_recherche_etat(etat: &Etat) {
    etat.recherche_ouverte.set(false);
    etat.requete.borrow_mut().clear();
    etat.defilement_accueil.set(0);
}

/// Valide le renommage en cours (nom vide ou déjà pris : l'ancien nom est conservé).
fn valider_edition(etat: &Etat) {
    let Some((indice, texte)) = etat.edition.replace(None) else { return };
    let changee = {
        let mut categories = etat.categories.borrow_mut();
        let mut liste = etat.apps.borrow_mut();
        let ok = apps::renommer_categorie(&mut categories, &mut liste, indice, &texte);
        if ok {
            apps::enregistrer(&liste);
        }
        ok
    };
    if changee {
        apps::enregistrer_categories(&etat.categories.borrow());
    }
}

/// Supprime le dernier mot du texte (espaces de fin compris).
fn retirer_dernier_mot(texte: &mut String) {
    while texte.ends_with(char::is_whitespace) {
        texte.pop();
    }
    while !texte.is_empty() && !texte.ends_with(char::is_whitespace) {
        texte.pop();
    }
}

/// Tampon de texte en cours d'édition (nom d'app sur l'accueil, ou nom de catégorie), s'il y en a un.
fn tampon_saisie(etat: &Etat) -> Option<&RefCell<Option<(usize, String)>>> {
    if etat.renommage.borrow().is_some() {
        Some(&etat.renommage)
    } else if etat.edition.borrow().is_some() {
        Some(&etat.edition)
    } else {
        None
    }
}

/// Valide le renommage d'une app (texte vide : retour au nom tiré du fichier).
fn valider_renommage(etat: &Etat) {
    let Some((indice, texte)) = etat.renommage.replace(None) else { return };
    let mut liste = etat.apps.borrow_mut();
    let Some(app) = liste.get_mut(indice) else { return };
    let propre: String = texte.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let propre: String = propre.trim().chars().take(LONGUEUR_MAX_NOM_APP).collect();
    app.nom = if propre.trim().is_empty() { apps::nom_depuis_chemin(&app.chemin) } else { propre.trim().to_string() };
    apps::enregistrer(&liste);
}

/// Ctrl + Retour arrière / Ctrl + Suppr : efface un mot entier de la recherche ou du nom en cours.
unsafe fn supprimer_mot(hwnd: HWND, etat: &Etat) {
    if let Some(tampon) = tampon_saisie(etat) {
        if let Some((_, texte)) = tampon.borrow_mut().as_mut() {
            retirer_dernier_mot(texte);
        }
    } else if etat.recherche_ouverte.get() && !etat.parametres_ouverts.get() {
        retirer_dernier_mot(&mut etat.requete.borrow_mut());
        etat.defilement_accueil.set(0);
    } else {
        return;
    }
    invalider_tout(hwnd, etat);
}

/// Caractère tapé (WM_CHAR) : alimente la recherche, le renommage d'une app ou d'une catégorie.
unsafe fn recevoir_caractere(hwnd: HWND, etat: &Etat, code: u32) {
    if etat.capture.get().is_some() {
        return;
    }
    let tampon = tampon_saisie(etat);
    if tampon.is_none() && !saisie_texte_active(etat) {
        return;
    }
    if code != 0x0D {
        // Le texte change : la sélection clavier précédente n'a plus de sens.
        etat.clavier_actif.set(false);
        etat.survol_case.set(None);
    }
    let pour_app = tampon.is_some_and(|t| std::ptr::eq(t, &etat.renommage));
    let limite = if pour_app { LONGUEUR_MAX_NOM_APP } else { apps::LONGUEUR_MAX_NOM };
    match code {
        0x0D => {
            if tampon.is_none() && etat.clavier_actif.get() && etat.survol_case.get().is_some() {
                // Une sélection au clavier (flèches) passe avant « premier résultat ».
                if let Some(cible) = etat.survol_case.get() {
                    activer_cible(hwnd, etat, cible);
                }
            } else if tampon.is_some() {
                if pour_app {
                    valider_renommage(etat);
                } else {
                    valider_edition(etat);
                }
                invalider_tout(hwnd, etat);
            } else {
                // Entrée dans la recherche : lance la première application trouvée.
                let premiere = {
                    let requete = etat.requete.borrow();
                    apps::correspondances(&etat.apps.borrow(), &etat.categories.borrow(), &requete)
                        .first()
                        .copied()
                };
                if let Some(i) = premiere {
                    lancer_app(hwnd, etat, i);
                }
            }
        }
        0x08 => {
            if let Some(tampon) = tampon {
                if let Some((_, texte)) = tampon.borrow_mut().as_mut() {
                    texte.pop();
                }
            } else {
                etat.requete.borrow_mut().pop();
                etat.defilement_accueil.set(0);
            }
            invalider_tout(hwnd, etat);
        }
        // Ctrl + Retour arrière arrive comme DEL (0x7F).
        0x7F => supprimer_mot(hwnd, etat),
        c if c < 0x20 => {}
        c => {
            let Some(caractere) = char::from_u32(c) else { return };
            if let Some(tampon) = tampon {
                if let Some((_, texte)) = tampon.borrow_mut().as_mut() {
                    if texte.chars().count() < limite {
                        texte.push(caractere);
                    }
                }
            } else {
                let mut requete = etat.requete.borrow_mut();
                if requete.chars().count() < 60 {
                    requete.push(caractere);
                }
                etat.defilement_accueil.set(0);
            }
            invalider_tout(hwnd, etat);
        }
    }
}

/// Touche enfoncée. Retourne true si elle a été utilisée (saisie d'un raccourci ou action).
unsafe fn touche_pressee(hwnd: HWND, etat: &Etat, vk: u32, repetition: bool) -> bool {
    let ctrl = touche_enfoncee(0x11);
    let alt = touche_enfoncee(0x12);
    let maj = touche_enfoncee(0x10);

    // Choix du raccourci clavier d'une app (clic droit › Raccourci clavier).
    if let Some(i) = etat.capture_app.get() {
        if est_modificateur(vk) {
            return true;
        }
        if vk != VK_ECHAP {
            let nouveau = if vk == 0x08 && !ctrl && !alt && !maj {
                Raccourci::AUCUN
            } else if alt && vk == 0x73 {
                return true; // Alt + F4 reste réservé à Windows
            } else {
                Raccourci::nouveau(ctrl, alt, maj, vk)
            };
            // Une combinaison déjà prise par une action d'Orbite n'est pas utilisable.
            if !nouveau.est_vide() && etat.reglages.borrow().raccourcis.contains(&nouveau) {
                return true;
            }
            let mut liste = etat.apps.borrow_mut();
            if !nouveau.est_vide() {
                for app in liste.iter_mut() {
                    if app.raccourci == nouveau {
                        app.raccourci = Raccourci::AUCUN; // un raccourci = une seule app
                    }
                }
            }
            if let Some(app) = liste.get_mut(i) {
                app.raccourci = nouveau;
            }
            apps::enregistrer(&liste);
        }
        etat.capture_app.set(None);
        invalider_tout(hwnd, etat);
        return true;
    }

    // Saisie d'un nouveau raccourci dans les paramètres.
    if let Some(i) = etat.capture.get() {
        if est_modificateur(vk) {
            return true; // on attend la vraie touche
        }
        if i == CAPTURE_GLOBAL {
            if vk != VK_ECHAP {
                let nouveau = if vk == 0x08 && !ctrl && !alt && !maj {
                    Raccourci::AUCUN
                } else if (ctrl || alt) && !(alt && vk == 0x73) {
                    Raccourci::nouveau(ctrl, alt, maj, vk)
                } else {
                    return true; // un raccourci global sans Ctrl ni Alt gênerait la frappe partout
                };
                changer_raccourci_global(hwnd, etat, nouveau);
            }
            etat.capture.set(None);
            etat.reglages.borrow().enregistrer();
            invalider_tout(hwnd, etat);
            return true;
        }
        if vk == VK_ECHAP {
            // annulation
        } else if vk == 0x08 && !ctrl && !alt && !maj {
            etat.reglages.borrow_mut().raccourcis[i] = Raccourci::AUCUN; // Retour arrière : supprime
        } else if !(alt && vk == 0x73) {
            // (Alt+F4 reste réservé à Windows)
            let nouveau = Raccourci::nouveau(ctrl, alt, maj, vk);
            let mut r = etat.reglages.borrow_mut();
            // Un même raccourci ne peut servir qu'à une seule action.
            for (j, existant) in r.raccourcis.iter_mut().enumerate() {
                if j != i && *existant == nouveau {
                    *existant = Raccourci::AUCUN;
                }
            }
            r.raccourcis[i] = nouveau;
        } else {
            return true;
        }
        etat.capture.set(None);
        // Sans engrenage visible, le raccourci « paramètres » ne doit pas pouvoir être effacé.
        etat.reglages.borrow_mut().garantir_acces();
        etat.reglages.borrow().enregistrer();
        invalider_tout(hwnd, etat);
        return true;
    }

    if vk == VK_ECHAP {
        // Échap annule d'abord un renommage, puis ferme les paramètres, puis la recherche.
        let annule_app = etat.renommage.replace(None).is_some();
        if etat.edition.replace(None).is_some() || annule_app {
            invalider_tout(hwnd, etat);
            return true;
        }
        if etat.parametres_ouverts.get() {
            executer_page(hwnd, etat, Controle::Fermer);
            return true;
        }
        if etat.recherche_ouverte.get() {
            basculer_recherche(hwnd, etat);
            return true;
        }
    }
    if est_modificateur(vk) {
        return false;
    }
    // Ctrl + Suppr : efface un mot (Ctrl + Retour arrière passe par WM_CHAR).
    if ctrl && !alt && vk == 0x2E && saisie_texte_active(etat) {
        supprimer_mot(hwnd, etat);
        return true;
    }
    // Pendant une saisie de texte, les touches qui écrivent ne déclenchent pas de raccourci.
    if !ctrl && !alt && saisie_texte_active(etat) && touche_de_texte(vk) {
        return false;
    }
    // Navigation au clavier sur l'accueil.
    if !ctrl && !alt && !maj && !etat.parametres_ouverts.get() && tampon_saisie(etat).is_none() {
        match vk {
            0x25..=0x28 => {
                naviguer(hwnd, etat, vk);
                return true;
            }
            0x0D if etat.clavier_actif.get() && !saisie_texte_active(etat) => {
                if let Some(cible) = etat.survol_case.get() {
                    activer_cible(hwnd, etat, cible);
                }
                return true;
            }
            _ => {}
        }
    }
    let combinaison = Raccourci::nouveau(ctrl, alt, maj, vk);
    let action = {
        let r = etat.reglages.borrow();
        r.raccourcis.iter().position(|x| *x == combinaison).map(|i| ACTIONS[i])
    };
    match action {
        Some(action) => {
            if !repetition {
                executer_action(hwnd, etat, action);
            }
            true
        }
        None => {
            // Raccourci propre à une app.
            let cible = if combinaison.est_vide() {
                None
            } else {
                etat.apps.borrow().iter().position(|a| a.raccourci == combinaison)
            };
            match cible {
                Some(i) => {
                    if !repetition {
                        lancer_app(hwnd, etat, i);
                    }
                    true
                }
                None => false,
            }
        }
    }
}

// ───────────────────────────── Actions ─────────────────────────────

unsafe fn executer(hwnd: HWND, etat: &Etat, bouton: Bouton) {
    etat.survol.set(Bouton::Aucun);
    valider_renommage(etat);
    etat.capture_app.set(None);
    match bouton {
        Bouton::Fermer => {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        Bouton::Reduire => {
            ShowWindow(hwnd, SW_MINIMIZE);
        }
        Bouton::Agrandir => {
            ShowWindow(hwnd, if IsZoomed(hwnd) != 0 { SW_RESTORE } else { SW_MAXIMIZE });
        }
        Bouton::Parametres => {
            if etat.parametres_ouverts.get() {
                fermer_parametres(hwnd, etat);
            } else {
                etat.parametres_ouverts.set(true);
                etat.survol_case.set(None);
                etat.survol_page.set(Controle::Aucun);
                invalider_tout(hwnd, etat);
            }
        }
        Bouton::Recherche => basculer_recherche(hwnd, etat),
        Bouton::ChampRecherche | Bouton::Aucun => {}
    }
}

/// Icône d'une app : l'image choisie par l'utilisateur si elle existe, sinon celle du programme.
fn charger_icone_app(app: &App) -> Option<apps::Icone> {
    if !app.icone_perso.is_empty() {
        if let Some(icone) = natif::charger_icone_image(&app.icone_perso, 256) {
            return Some(icone);
        }
    }
    natif::icone_fichier(&app.chemin)
}

/// (Re)enregistre le raccourci global selon les réglages. Retourne false si Windows refuse.
fn appliquer_raccourci_global(hwnd: HWND, etat: &Etat) -> bool {
    let r = etat.reglages.borrow().raccourci_global;
    natif::raccourci_global(hwnd, ID_RACCOURCI_GLOBAL, r.modificateurs_systeme(), r.touche, !r.est_vide())
}

/// Change le raccourci global ; si Windows refuse (déjà pris), l'ancien est conservé.
unsafe fn changer_raccourci_global(hwnd: HWND, etat: &Etat, nouveau: Raccourci) {
    let ancien = etat.reglages.borrow().raccourci_global;
    etat.reglages.borrow_mut().raccourci_global = nouveau;
    if !appliquer_raccourci_global(hwnd, etat) {
        etat.reglages.borrow_mut().raccourci_global = ancien;
        appliquer_raccourci_global(hwnd, etat);
        natif::avertir(hwnd, &format!("« {} » est déjà utilisé par un autre programme.\nChoisis une autre combinaison.", nouveau.libelle()));
    }
}

/// Active l'élément de l'accueil visé (clic, ou Entrée au clavier).
unsafe fn activer_cible(hwnd: HWND, etat: &Etat, cible: Cible) {
    match cible {
        Cible::App(i) => lancer_app(hwnd, etat, i),
        Cible::Ajout => {
            ajouter_app(hwnd, etat);
            etat.survol_case.set(None);
        }
        Cible::Entete(c) => {
            {
                let mut categories = etat.categories.borrow_mut();
                if let Some(cat) = categories.get_mut(c) {
                    cat.repliee = !cat.repliee;
                }
                apps::enregistrer_categories(&categories);
            }
            etat.survol_case.set(None);
            invalider_tout(hwnd, etat);
        }
    }
}

/// Flèches : déplace la sélection sur l'accueil (gauche / droite = élément précédent / suivant,
/// haut / bas = ligne au-dessus / en dessous, colonne la plus proche).
unsafe fn naviguer(hwnd: HWND, etat: &Etat, vk: u32) {
    let accueil = accueil_actuel(hwnd, etat);
    let liste = &accueil.elements;
    if liste.is_empty() {
        return;
    }
    let centre = |r: (i32, i32, i32, i32)| ((r.0 + r.2) / 2, (r.1 + r.3) / 2);
    let courant = if etat.clavier_actif.get() { etat.survol_case.get() } else { None };
    let position = courant.and_then(|c| liste.iter().position(|(x, _)| *x == c));
    let nouveau = match position {
        None => 0,
        Some(i) => match vk {
            0x25 => i.saturating_sub(1),
            0x27 => (i + 1).min(liste.len() - 1),
            _ => {
                let (cx, cy) = centre(liste[i].1);
                let demi = (liste[i].1 .3 - liste[i].1 .1) / 2;
                let vers_haut = vk == 0x26;
                let mut meilleur: Option<(i32, i32, usize)> = None;
                for (j, (_, r)) in liste.iter().enumerate() {
                    let (x, y) = centre(*r);
                    let dy = if vers_haut { cy - y } else { y - cy };
                    if dy <= demi {
                        continue; // même ligne, ou mauvais sens
                    }
                    let cle = (dy, (x - cx).abs(), j);
                    if meilleur.map_or(true, |m| (cle.0, cle.1) < (m.0, m.1)) {
                        meilleur = Some(cle);
                    }
                }
                meilleur.map_or(i, |m| m.2)
            }
        },
    };
    etat.clavier_actif.set(true);
    etat.survol_case.set(Some(liste[nouveau].0));
    // Fait défiler pour garder l'élément sélectionné visible.
    let r = liste[nouveau].1;
    let haut_zone = disposition(hwnd, etat).hauteur() + mise_a_echelle(12, etat.dpi.get());
    let bas_zone = rectangle_client(hwnd).bottom - mise_a_echelle(12, etat.dpi.get());
    let mut defil = etat.defilement_accueil.get();
    if r.1 < haut_zone {
        defil -= haut_zone - r.1;
    } else if r.3 > bas_zone {
        defil += r.3 - bas_zone;
    }
    etat.defilement_accueil.set(defil.clamp(0, accueil.defilement_max.max(0)));
    invalider_tout(hwnd, etat);
}

/// Écrit toute la configuration dans un fichier choisi par l'utilisateur.
unsafe fn exporter_config(hwnd: HWND, etat: &Etat) {
    let Some(chemin) = natif::enregistrer_sauvegarde(hwnd) else { return };
    let texte = sauvegarde::exporter(&etat.reglages.borrow(), &etat.categories.borrow(), &etat.apps.borrow());
    if std::fs::write(&chemin, texte).is_err() {
        natif::avertir(hwnd, &format!("Impossible d'écrire le fichier :\n{chemin}"));
    }
}

/// Remplace la configuration actuelle par celle d'un fichier exporté.
unsafe fn importer_config(hwnd: HWND, etat: &Etat) {
    let Some(chemin) = natif::choisir_sauvegarde(hwnd) else { return };
    let trop_gros = std::fs::metadata(&chemin).map_or(true, |m| m.len() > 2 * 1024 * 1024);
    let lu = if trop_gros { None } else { std::fs::read_to_string(&chemin).ok().and_then(|t| sauvegarde::importer(&t)) };
    let Some((reglages, categories, mut liste)) = lu else {
        natif::avertir(hwnd, "Ce fichier n'est pas une sauvegarde Orbite valide.");
        return;
    };
    if !natif::confirmer(
        hwnd,
        &format!(
            "Remplacer toute la configuration actuelle par celle de ce fichier ?\n\n{} application(s), {} catégorie(s).",
            liste.len(),
            categories.len()
        ),
    ) {
        return;
    }
    for app in liste.iter_mut() {
        // Une icône personnalisée d'un autre PC n'existe pas ici : on revient à l'icône du programme.
        if !app.icone_perso.is_empty() && !Path::new(&app.icone_perso).exists() {
            app.icone_perso.clear();
        }
        app.icone = charger_icone_app(app);
    }
    let image = reglages.image.clone();
    let demarrage = reglages.demarrer_avec_windows;
    *etat.reglages.borrow_mut() = reglages;
    *etat.categories.borrow_mut() = categories;
    apps::enregistrer_categories(&etat.categories.borrow());
    *etat.apps.borrow_mut() = liste;
    apps::enregistrer(&etat.apps.borrow());
    if image.is_empty() || !charger_fond(etat, &image) {
        etat.fond.borrow_mut().vider();
    }
    natif::definir_demarrage(demarrage);
    appliquer_raccourci_global(hwnd, etat);
    etat.survol_case.set(None);
    etat.defilement_accueil.set(0);
}

/// Icône du programme (la même que celle de la fenêtre), ressource n° 1.
unsafe fn icone_programme() -> *mut c_void {
    LoadIconW(GetModuleHandleW(null()), 1 as *const u16)
}

/// Remet la fenêtre au premier plan (depuis la zone de notification) : réaffichée si elle était
/// cachée, restaurée si elle était réduite.
unsafe fn afficher_fenetre(hwnd: HWND, etat: &Etat) {
    if IsIconic(hwnd) != 0 {
        ShowWindow(hwnd, SW_RESTORE);
    } else {
        ShowWindow(hwnd, SW_SHOW);
    }
    SetForegroundWindow(hwnd);
    invalider_tout(hwnd, etat);
}

/// Ferme la page Paramètres et libère tout ce qui lui appartenait : la page elle-même
/// (mise en page, opérations de dessin) n'est jamais stockée, elle est reconstruite à
/// chaque rendu et détruite aussitôt ; on remet donc à zéro l'état qui lui survivait
/// (défilement, survol, clic en cours, message d'erreur) et on libère la copie du fond
/// d'image si le mode Image n'est pas actif.
unsafe fn fermer_parametres(hwnd: HWND, etat: &Etat) {
    etat.parametres_ouverts.set(false);
    etat.edition.replace(None);
    etat.renommage.replace(None);
    etat.scan.borrow_mut().clear();
    if etat.section.get() == Section::Scan {
        etat.section.set(Section::General);
    }
    etat.capture.set(None);
    etat.survol_page.set(Controle::Aucun);
    if etat.appuye_page.replace(Controle::Aucun) != Controle::Aucun {
        ReleaseCapture();
    }
    etat.defilement.set(0);
    etat.erreur_image.set(false);
    if etat.reglages.borrow().fond != ModeFond::Image {
        etat.fond.borrow_mut().liberer_cache();
    }
    invalider_tout(hwnd, etat);
}

/// Décode l'image et la range dans le cache de fond.
fn charger_fond(etat: &Etat, chemin: &str) -> bool {
    match natif::charger_image(chemin, 1920) {
        Some(image) => {
            let nom = Path::new(chemin)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            etat.fond.borrow_mut().definir(image.pixels, image.largeur, image.hauteur, image.luminance, nom);
            true
        }
        None => false,
    }
}

/// Aligne le style de la fenêtre (en couches ou non) et le flou sur les réglages.
unsafe fn synchroniser_fenetre(hwnd: HWND, etat: &Etat) {
    let (voulu, flou) = {
        let r = etat.reglages.borrow();
        (r.fenetre_en_couches(), r.fond == ModeFond::Floute)
    };
    if voulu != etat.en_couches.get() {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let nouveau = if voulu {
            style | WS_EX_LAYERED as isize
        } else {
            style & !(WS_EX_LAYERED as isize)
        };
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, nouveau);
        etat.en_couches.set(voulu);
        etat.diagnostic_restant.set(if voulu { 3 } else { 0 });
        // Ombre DWM seulement en mode opaque.
        let marges = MARGINS {
            cxLeftWidth: 0,
            cxRightWidth: 0,
            cyTopHeight: if voulu { 0 } else { 1 },
            cyBottomHeight: 0,
        };
        DwmExtendFrameIntoClientArea(hwnd, &marges);
        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    let flou_voulu = voulu && flou;
    if flou_voulu != etat.flou.get() {
        natif::appliquer_flou(hwnd, flou_voulu);
        etat.flou.set(flou_voulu);
    }
}

unsafe fn appliquer_changement(hwnd: HWND, etat: &Etat) {
    synchroniser_fenetre(hwnd, etat);
    invalider_tout(hwnd, etat);
}

/// Clic sur un contrôle de la page de paramètres.
unsafe fn executer_page(hwnd: HWND, etat: &Etat, controle: Controle) {
    // Un clic ailleurs que sur le nom en cours d'édition valide le renommage.
    if !matches!(controle, Controle::CategorieNom(_)) {
        valider_edition(etat);
    }
    match controle {
        Controle::Fermer => fermer_parametres(hwnd, etat),
        Controle::Section(section) => {
            etat.section.set(section);
            etat.capture.set(None);
            etat.defilement.set(0);
        }
        Controle::Raccourci(i) => {
            // Re-clic sur le raccourci en cours de saisie : on annule.
            let nouveau = if etat.capture.get() == Some(i) { None } else { Some(i) };
            etat.capture.set(nouveau);
        }
        Controle::Bascule(bouton) => {
            // Cacher l'engrenage est refusé (il revient) tant qu'aucun raccourci n'ouvre les paramètres.
            etat.reglages.borrow_mut().basculer(bouton);
            if bouton == Bascule::Demarrage {
                let voulu = etat.reglages.borrow().demarrer_avec_windows;
                if !natif::definir_demarrage(voulu) {
                    etat.reglages.borrow_mut().demarrer_avec_windows = !voulu;
                    natif::avertir(hwnd, "Impossible de modifier le démarrage avec Windows (registre refusé).");
                }
            }
            // Un bouton qui disparaît ne doit pas rester « survolé » ou « appuyé ».
            etat.survol.set(Bouton::Aucun);
            etat.appuye.set(Bouton::Aucun);
            etat.survol_case.set(None);
            if !etat.reglages.borrow().afficher_recherche && etat.recherche_ouverte.get() {
                fermer_recherche_etat(etat);
            }
        }
        Controle::CategorieNouvelle => {
            let mut categories = etat.categories.borrow_mut();
            if categories.len() < apps::MAX_CATEGORIES {
                let nom = apps::nom_categorie_par_defaut(&categories);
                categories.push(Categorie { nom, repliee: false, cachee: false });
                // Texte vide : si l'utilisateur ne tape rien, le nom par défaut reste.
                *etat.edition.borrow_mut() = Some((categories.len() - 1, String::new()));
                apps::enregistrer_categories(&categories);
            }
        }
        Controle::CategorieNom(i) => {
            let deja = etat.edition.borrow().as_ref().map(|(j, _)| *j) == Some(i);
            if !deja {
                valider_edition(etat);
                let nom = etat.categories.borrow().get(i).map(|c| c.nom.clone());
                if let Some(nom) = nom {
                    *etat.edition.borrow_mut() = Some((i, nom));
                }
            }
        }
        Controle::CategorieCachee(i) => {
            let mut categories = etat.categories.borrow_mut();
            if let Some(c) = categories.get_mut(i) {
                c.cachee = !c.cachee;
            }
            apps::enregistrer_categories(&categories);
            etat.survol_case.set(None);
        }
        Controle::CategorieHaut(i) => {
            let mut categories = etat.categories.borrow_mut();
            if i > 0 && i < categories.len() {
                categories.swap(i, i - 1);
                apps::enregistrer_categories(&categories);
            }
        }
        Controle::CategorieBas(i) => {
            let mut categories = etat.categories.borrow_mut();
            if i + 1 < categories.len() {
                categories.swap(i, i + 1);
                apps::enregistrer_categories(&categories);
            }
        }
        Controle::CategorieSupprimer(i) => {
            {
                let mut categories = etat.categories.borrow_mut();
                let mut liste = etat.apps.borrow_mut();
                apps::supprimer_categorie(&mut categories, &mut liste, i);
                apps::enregistrer(&liste);
                apps::enregistrer_categories(&categories);
            }
            etat.survol_case.set(None);
        }
        Controle::AjouterApp => {
            // La boîte de dialogue est modale ; `ajouter_app` ne garde aucune référence à l'état.
            ajouter_app(hwnd, etat);
        }
        Controle::RaccourcisReinit => {
            {
                let mut r = etat.reglages.borrow_mut();
                r.raccourcis = raccourcis_defaut();
                r.raccourci_global = RACCOURCI_GLOBAL_DEFAUT;
            }
            appliquer_raccourci_global(hwnd, etat);
            etat.capture.set(None);
        }
        Controle::RaccourciGlobal => {
            let nouveau = if etat.capture.get() == Some(CAPTURE_GLOBAL) { None } else { Some(CAPTURE_GLOBAL) };
            etat.capture.set(nouveau);
        }
        Controle::Accent(i) => {
            etat.reglages.borrow_mut().accent = if i == 0 { None } else { COULEURS_ACCENT.get(i - 1).copied() };
        }
        Controle::ConfigExporter => exporter_config(hwnd, etat),
        Controle::ConfigImporter => importer_config(hwnd, etat),
        Controle::ScanLancer => {
            // Lancé uniquement par un clic de l'utilisateur : jamais d'analyse automatique.
            let existants: Vec<(String, String)> =
                etat.apps.borrow().iter().map(|a| (a.chemin.to_lowercase(), a.nom.to_lowercase())).collect();
            let liste: Vec<(String, String, bool)> = apps::scanner_dossiers(&apps::dossiers_menu_demarrer())
                .into_iter()
                .filter(|(nom, chemin)| {
                    !existants.iter().any(|(c, n)| *c == chemin.to_lowercase() || *n == nom.to_lowercase())
                })
                .map(|(nom, chemin)| (nom, chemin, false))
                .collect();
            *etat.scan.borrow_mut() = liste;
            etat.section.set(Section::Scan);
            etat.defilement.set(0);
        }
        Controle::ScanCoche(i) => {
            if let Some(entree) = etat.scan.borrow_mut().get_mut(i) {
                entree.2 = !entree.2;
            }
        }
        Controle::ScanTout(valeur) => {
            for entree in etat.scan.borrow_mut().iter_mut() {
                entree.2 = valeur;
            }
        }
        Controle::ScanAjouter => {
            let choisies: Vec<(String, String)> =
                etat.scan.borrow().iter().filter(|e| e.2).map(|e| (e.0.clone(), e.1.clone())).collect();
            for (nom, chemin) in choisies {
                if ajouter_chemin(etat, &chemin, "") {
                    if let Some(app) = etat.apps.borrow_mut().last_mut() {
                        app.nom = nom;
                    }
                }
            }
            apps::enregistrer(&etat.apps.borrow());
            etat.scan.borrow_mut().clear();
            etat.section.set(Section::General);
            etat.defilement.set(0);
        }
        Controle::ScanAnnuler => {
            etat.scan.borrow_mut().clear();
            etat.section.set(Section::General);
            etat.defilement.set(0);
        }
        Controle::Fond(mode) => {
            let mut r = etat.reglages.borrow_mut();
            let etait_translucide = matches!(r.fond, ModeFond::Transparent | ModeFond::Floute);
            r.fond = mode;
            if matches!(mode, ModeFond::Transparent | ModeFond::Floute) {
                // Sinon, à 100 % on ne verrait aucune différence.
                if r.opacite >= 95 {
                    r.opacite = 55;
                }
            } else if etait_translucide {
                // Couleur / Image : on quitte la transparence, le fond redevient opaque.
                r.opacite = 100;
            }
        }
        Controle::Pastille(i) => {
            etat.reglages.borrow_mut().couleur = if i == 0 { None } else { COULEURS_FOND.get(i - 1).copied() };
        }
        Controle::ImageChoisir => {
            etat.erreur_image.set(false);
            if let Some(chemin) = natif::choisir_image(hwnd) {
                if charger_fond(etat, &chemin) {
                    let mut r = etat.reglages.borrow_mut();
                    r.image = chemin;
                    if matches!(r.fond, ModeFond::Transparent | ModeFond::Floute) {
                        r.opacite = 100;
                    }
                    r.fond = ModeFond::Image;
                } else {
                    etat.erreur_image.set(true);
                }
            }
            etat.survol_page.set(Controle::Aucun);
        }
        Controle::ImageRetirer => {
            etat.fond.borrow_mut().vider();
            etat.erreur_image.set(false);
            let mut r = etat.reglages.borrow_mut();
            r.image.clear();
            if r.fond == ModeFond::Image {
                r.fond = ModeFond::Couleur;
            }
        }
        Controle::Theme(theme) => etat.reglages.borrow_mut().theme = theme,
        Controle::Forme(forme) => etat.reglages.borrow_mut().forme = forme,
        _ => {}
    }
    etat.reglages.borrow().enregistrer();
    appliquer_changement(hwnd, etat);
}

/// Déplace un curseur (opacité, tailles) selon la position x de la souris.
unsafe fn regler_curseur(hwnd: HWND, etat: &Etat, controle: Controle, x: i32) {
    let Some(page) = page_actuelle(hwnd, etat) else { return };
    let Some(rect) = page.rect_de(controle) else { return };
    let valeur = page_reglages::valeur_curseur(
        controle,
        page_reglages::fraction_curseur(rect, x, etat.dpi.get() as f32 / 96.0),
    );
    let change = {
        let mut r = etat.reglages.borrow_mut();
        let champ = match controle {
            Controle::Opacite => &mut r.opacite,
            Controle::TailleIcone => &mut r.taille_icone,
            _ => &mut r.taille_nom,
        };
        let change = *champ != valeur;
        *champ = valeur;
        change
    };
    if change {
        appliquer_changement(hwnd, etat);
    }
}

// ───────────────────────────── Procédure de fenêtre ─────────────────────────────

unsafe extern "system" fn procedure_fenetre(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCCREATE {
        let creation = lparam as *const CREATESTRUCTW;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*creation).lpCreateParams as isize);
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }
    let pointeur = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Etat;
    if pointeur.is_null() {
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }
    let etat = &*pointeur;

    // L'Explorateur a redémarré : l'icône de la zone de notification a disparu, on la remet.
    if message != 0 && message == etat.msg_barre.get() {
        natif::zone_notification(hwnd, 0, icone_programme(), WM_ICONE, TITRE);
        return 0;
    }

    match message {
        // Plus aucune zone non-cliente : toute la fenêtre est à nous.
        WM_NCCALCSIZE => {
            if wparam != 0 && IsZoomed(hwnd) != 0 {
                // Agrandie, Windows déborde de l'écran : on se cale sur la zone de travail.
                let parametres = &mut *(lparam as *mut NCCALCSIZE_PARAMS);
                let moniteur = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                let mut informations: MONITORINFO = zeroed();
                informations.cbSize = size_of::<MONITORINFO>() as u32;
                if GetMonitorInfoW(moniteur, &mut informations) != 0 {
                    parametres.rgrc[0] = informations.rcWork;
                }
            }
            0
        }
        WM_NCHITTEST => {
            let (x, y) = coordonnees(lparam);
            let mut point = POINT { x, y };
            ScreenToClient(hwnd, &mut point);
            let client = rectangle_client(hwnd);

            if IsZoomed(hwnd) == 0 {
                let marge = mise_a_echelle(EPAISSEUR_REDIMENSIONNEMENT, etat.dpi.get());
                let gauche = point.x < marge;
                let droite = point.x >= client.right - marge;
                let haut = point.y < marge;
                let bas = point.y >= client.bottom - marge;
                let zone = match (gauche, droite, haut, bas) {
                    (true, _, true, _) => HTTOPLEFT,
                    (_, true, true, _) => HTTOPRIGHT,
                    (true, _, _, true) => HTBOTTOMLEFT,
                    (_, true, _, true) => HTBOTTOMRIGHT,
                    (true, _, _, _) => HTLEFT,
                    (_, true, _, _) => HTRIGHT,
                    (_, _, true, _) => HTTOP,
                    (_, _, _, true) => HTBOTTOM,
                    _ => 0,
                };
                if zone != 0 {
                    return zone as LRESULT;
                }
            }

            let disposition = Disposition::nouvelle(etat.dpi.get(), client.right, &etat.reglages.borrow())
                .avec_champ(etat.recherche_ouverte.get());
            if point.y >= 0 && point.y < disposition.hauteur() {
                // Sur un bouton : on gère nous-mêmes. Ailleurs dans la hotbar : barre de titre.
                if disposition.bouton_a(point.x, point.y) != Bouton::Aucun {
                    return HTCLIENT as LRESULT;
                }
                return HTCAPTION as LRESULT;
            }
            HTCLIENT as LRESULT
        }
        WM_GETMINMAXINFO => {
            let informations = lparam as *mut MINMAXINFO;
            (*informations).ptMinTrackSize.x = mise_a_echelle(LARGEUR_MINIMALE, etat.dpi.get());
            (*informations).ptMinTrackSize.y = mise_a_echelle(HAUTEUR_MINIMALE, etat.dpi.get());
            // Agrandie, la fenêtre fait exactement la zone de travail du moniteur. Sans cela
            // Windows la fait déborder de 8 px, et UpdateLayeredWindow (qui redimensionne la
            // fenêtre à la taille du tampon) la décalerait en mode translucide.
            let moniteur = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi: MONITORINFO = zeroed();
            mi.cbSize = size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(moniteur, &mut mi) != 0 {
                (*informations).ptMaxPosition.x = mi.rcWork.left - mi.rcMonitor.left;
                (*informations).ptMaxPosition.y = mi.rcWork.top - mi.rcMonitor.top;
                (*informations).ptMaxSize.x = mi.rcWork.right - mi.rcWork.left;
                (*informations).ptMaxSize.y = mi.rcWork.bottom - mi.rcWork.top;
            }
            0
        }
        WM_ERASEBKGND => 1, // on peint tout nous-mêmes : zéro clignotement
        WM_PAINT => {
            if etat.en_couches.get() {
                // Fenêtre en couches : on valide la zone puis on affiche le tampon.
                let mut peinture: PAINTSTRUCT = zeroed();
                BeginPaint(hwnd, &mut peinture);
                EndPaint(hwnd, &peinture);
                rendre_couches(hwnd, etat);
            } else {
                peindre(hwnd, etat);
            }
            0
        }
        WM_RENDU => {
            etat.rendu_en_attente.set(false);
            if etat.en_couches.get() {
                rendre_couches(hwnd, etat);
            }
            0
        }
        WM_SIZE => {
            etat.survol.set(Bouton::Aucun);
            invalider_tout(hwnd, etat);
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_NCACTIVATE => {
            etat.active.set(wparam != 0);
            invalider_hotbar(hwnd, etat);
            // lParam = -1 : pas de repeinture du cadre par Windows.
            DefWindowProcW(hwnd, message, wparam, -1)
        }
        WM_MOUSEMOVE => {
            if !etat.suivi_souris.get() {
                let mut suivi = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut suivi);
                etat.suivi_souris.set(true);
            }
            let (x, y) = coordonnees_souris(hwnd, lparam);
            // Windows renvoie des WM_MOUSEMOVE sans déplacement (après un défilement, par exemple) :
            // on ne les laisse pas écraser la sélection faite au clavier.
            let bouge = (x, y) != etat.derniere_souris.get();
            etat.derniere_souris.set((x, y));
            if bouge {
                etat.clavier_actif.set(false);
            }
            let bouton = disposition(hwnd, etat).bouton_a(x, y);
            if bouton != etat.survol.get() {
                etat.survol.set(bouton);
                invalider_hotbar(hwnd, etat);
            }
            if !etat.parametres_ouverts.get() && bouge {
                let case = case_a(hwnd, etat, x, y);
                if case != etat.survol_case.get() {
                    etat.survol_case.set(case);
                    invalider_tout(hwnd, etat);
                }
                // Clic maintenu sur une app puis déplacement : glisser-déposer.
                if let Some(Cible::App(i)) = etat.appuye_case.get() {
                    let (dx, dy) = etat.depart_glisse.get();
                    let seuil = mise_a_echelle(6, etat.dpi.get());
                    if etat.glisse.get().is_some() || (x - dx).abs() > seuil || (y - dy).abs() > seuil {
                        etat.glisse.set(Some((i, x, y)));
                        invalider_tout(hwnd, etat);
                    }
                }
            }
            if etat.parametres_ouverts.get() {
                let controle = controle_page(hwnd, etat, x, y);
                if controle != etat.survol_page.get() {
                    etat.survol_page.set(controle);
                    invalider_tout(hwnd, etat);
                }
                let appuye = etat.appuye_page.get();
                if appuye.est_curseur() {
                    regler_curseur(hwnd, etat, appuye, x);
                }
            }
            0
        }
        WM_MOUSELEAVE => {
            etat.suivi_souris.set(false);
            if etat.survol.get() != Bouton::Aucun {
                etat.survol.set(Bouton::Aucun);
                invalider_hotbar(hwnd, etat);
            }
            if etat.survol_case.get().is_some() && etat.appuye_case.get().is_none() && !etat.clavier_actif.get() {
                etat.survol_case.set(None);
                invalider_tout(hwnd, etat);
            }
            if etat.survol_page.get() != Controle::Aucun && etat.appuye_page.get() == Controle::Aucun {
                etat.survol_page.set(Controle::Aucun);
                invalider_tout(hwnd, etat);
            }
            0
        }
        WM_NCMOUSEMOVE => {
            if etat.survol.get() != Bouton::Aucun {
                etat.survol.set(Bouton::Aucun);
                invalider_hotbar(hwnd, etat);
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_SETCURSOR => {
            let zone = (lparam & 0xFFFF) as u32;
            if zone == HTCLIENT
                && (etat.survol.get() != Bouton::Aucun
                    || etat.survol_page.get() != Controle::Aucun
                    || etat.survol_case.get().is_some())
            {
                natif::definir_curseur(true);
                1
            } else {
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
        }
        WM_LBUTTONDOWN => {
            let (x, y) = coordonnees_souris(hwnd, lparam);
            if etat.renommage.borrow().is_some() {
                valider_renommage(etat);
                invalider_tout(hwnd, etat);
            }
            if etat.capture_app.take().is_some() {
                invalider_tout(hwnd, etat);
            }
            let bouton = disposition(hwnd, etat).bouton_a(x, y);
            if bouton != Bouton::Aucun {
                etat.appuye.set(bouton);
                etat.survol.set(bouton);
                SetCapture(hwnd);
                invalider_hotbar(hwnd, etat);
            } else if etat.parametres_ouverts.get() {
                let controle = controle_page(hwnd, etat, x, y);
                if controle != Controle::Aucun {
                    etat.appuye_page.set(controle);
                    etat.survol_page.set(controle);
                    SetCapture(hwnd);
                    if controle.est_curseur() {
                        regler_curseur(hwnd, etat, controle, x);
                    }
                    invalider_tout(hwnd, etat);
                }
            } else if let Some(case) = case_a(hwnd, etat, x, y) {
                etat.appuye_case.set(Some(case));
                etat.survol_case.set(Some(case));
                etat.depart_glisse.set((x, y));
                SetCapture(hwnd);
                invalider_tout(hwnd, etat);
            }
            0
        }
        WM_RBUTTONUP => {
            let (x, y) = coordonnees_souris(hwnd, lparam);
            if let Some(Cible::App(i)) = case_a(hwnd, etat, x, y) {
                menu_app(hwnd, etat, i, x, y);
            }
            0
        }
        WM_LBUTTONUP => {
            let appuye = etat.appuye.replace(Bouton::Aucun);
            if appuye != Bouton::Aucun {
                ReleaseCapture();
                let (x, y) = coordonnees_souris(hwnd, lparam);
                let sous_curseur = disposition(hwnd, etat).bouton_a(x, y);
                invalider_hotbar(hwnd, etat);
                if sous_curseur == appuye {
                    executer(hwnd, etat, appuye);
                }
            }
            if let Some(case) = etat.appuye_case.replace(None) {
                ReleaseCapture();
                let (x, y) = coordonnees_souris(hwnd, lparam);
                invalider_tout(hwnd, etat);
                if let Some((i, _, _)) = etat.glisse.take() {
                    deposer(etat, i, case_a(hwnd, etat, x, y));
                    etat.survol_case.set(None);
                } else if case_a(hwnd, etat, x, y) == Some(case) {
                    activer_cible(hwnd, etat, case);
                }
            }
            let appuye_page = etat.appuye_page.replace(Controle::Aucun);
            if appuye_page != Controle::Aucun {
                ReleaseCapture();
                let (x, y) = coordonnees_souris(hwnd, lparam);
                if appuye_page.est_curseur() {
                    etat.reglages.borrow().enregistrer();
                    invalider_tout(hwnd, etat);
                } else if controle_page(hwnd, etat, x, y) == appuye_page {
                    executer_page(hwnd, etat, appuye_page);
                } else {
                    invalider_tout(hwnd, etat);
                }
            }
            0
        }
        WM_CAPTURECHANGED => {
            if etat.appuye.get() != Bouton::Aucun {
                etat.appuye.set(Bouton::Aucun);
                invalider_hotbar(hwnd, etat);
            }
            if etat.appuye_page.get() != Controle::Aucun {
                etat.appuye_page.set(Controle::Aucun);
                invalider_tout(hwnd, etat);
            }
            if etat.appuye_case.replace(None).is_some() {
                etat.glisse.set(None);
                invalider_tout(hwnd, etat);
            }
            0
        }
        WM_MOUSEWHEEL => {
            if let Some(page) = page_actuelle(hwnd, etat) {
                let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16 as i32;
                let pas = delta * mise_a_echelle(60, etat.dpi.get()) / 120;
                let nouveau = (page.defilement - pas).clamp(0, page.defilement_max);
                if nouveau != etat.defilement.get() {
                    etat.defilement.set(nouveau);
                    invalider_tout(hwnd, etat);
                }
            } else {
                // Accueil : défilement quand il y a beaucoup d'applications.
                let accueil = accueil_actuel(hwnd, etat);
                let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16 as i32;
                let pas = delta * mise_a_echelle(60, etat.dpi.get()) / 120;
                let nouveau = (etat.defilement_accueil.get().min(accueil.defilement_max) - pas)
                    .clamp(0, accueil.defilement_max);
                if nouveau != etat.defilement_accueil.get() {
                    etat.defilement_accueil.set(nouveau);
                    invalider_tout(hwnd, etat);
                }
            }
            0
        }
        WM_DROPFILES => {
            // Fichiers glissés depuis l'Explorateur : chacun est ajouté (dans la catégorie visée).
            let (chemins, (_, y)) = natif::fichiers_deposes(wparam as isize);
            let categorie = categorie_au_point(hwnd, etat, y);
            let mut change = false;
            for chemin in &chemins {
                change |= ajouter_chemin(etat, chemin, &categorie);
            }
            if change {
                invalider_tout(hwnd, etat);
            }
            0
        }
        WM_CHAR => {
            recevoir_caractere(hwnd, etat, wparam as u32);
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let repetition = (lparam >> 30) & 1 == 1;
            if touche_pressee(hwnd, etat, wparam as u32, repetition) {
                return 0;
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_SETTINGCHANGE => {
            // Thème de Windows modifié : on suit s'il est en « Auto ».
            etat.systeme_sombre.set(natif::theme_systeme_sombre());
            if etat.reglages.borrow().theme == Theme::Auto {
                invalider_tout(hwnd, etat);
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_DPICHANGED => {
            etat.dpi.set(dpi_valide((wparam & 0xFFFF) as u32));
            let suggestion = &*(lparam as *const RECT);
            SetWindowPos(
                hwnd,
                null_mut(),
                suggestion.left,
                suggestion.top,
                suggestion.right - suggestion.left,
                suggestion.bottom - suggestion.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            invalider_tout(hwnd, etat);
            0
        }
        WM_CLOSE => {
            // « Fermer » cache la fenêtre près de l'horloge si le réglage est actif ;
            // le menu de l'icône (Quitter) ferme pour de bon.
            if etat.reglages.borrow().fermer_vers_zone && !etat.quitter.get() {
                valider_renommage(etat);
                ShowWindow(hwnd, SW_HIDE);
                0
            } else {
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
        }
        WM_ICONE => {
            match (lparam & 0xFFFF) as u32 {
                0x0202 | 0x0203 => afficher_fenetre(hwnd, etat), // clic gauche / double-clic
                0x0205 => {
                    // clic droit : menu
                    let choix = natif::menu_au_curseur(hwnd, &[(1, "Ouvrir Orbite"), (2, "Quitter")]);
                    match choix {
                        1 => afficher_fenetre(hwnd, etat),
                        2 => {
                            etat.quitter.set(true);
                            PostMessageW(hwnd, WM_CLOSE, 0, 0);
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
            0
        }
        WM_HOTKEY => {
            if wparam as i32 == ID_RACCOURCI_GLOBAL {
                // Visible et au premier plan : on cache ; sinon on affiche et on prend le focus.
                let au_premier_plan = IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 && GetForegroundWindow() == hwnd;
                if au_premier_plan {
                    valider_renommage(etat);
                    ShowWindow(hwnd, SW_HIDE);
                } else {
                    afficher_fenetre(hwnd, etat);
                }
            }
            0
        }
        WM_DESTROY => {
            natif::raccourci_global(hwnd, ID_RACCOURCI_GLOBAL, 0, 0, false);
            natif::zone_notification(hwnd, 2, icone_programme(), WM_ICONE, TITRE);
            PostQuitMessage(0);
            0
        }
        WM_NCDESTROY => {
            // On NE libère PAS l'état ici : une boîte de dialogue modale (sélecteur d'image)
            // fait tourner sa propre boucle de messages, et si la fenêtre est détruite pendant
            // ce temps, le code appelant utiliserait ensuite un état déjà libéré
            // (use-after-free). `lancer` le libère une fois la boucle principale terminée.
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

// ───────────────────────────── Rendu ─────────────────────────────

fn preparer_fond(etat: &Etat, largeur: i32, hauteur: i32) {
    if etat.reglages.borrow().fond == ModeFond::Image {
        etat.fond.borrow_mut().preparer(largeur, hauteur);
    }
}

/// Mode opaque : peinture double-tamponnée limitée à la zone invalide.
unsafe fn peindre(hwnd: HWND, etat: &Etat) {
    let mut peinture: PAINTSTRUCT = zeroed();
    let contexte = BeginPaint(hwnd, &mut peinture);
    let client = rectangle_client(hwnd);
    let zone = peinture.rcPaint;
    preparer_fond(etat, client.right, client.bottom);

    if let Some(mut tampon) = Tampon::nouveau(contexte, zone) {
        {
            let mut surface = tampon.surface();
            avec_scene(hwnd, etat, |p| scene::dessiner(&mut surface, p));
            let textes = std::mem::take(&mut surface.textes);
            rendre_textes(&mut surface, contexte, &textes);
        }
        BitBlt(
            contexte,
            zone.left,
            zone.top,
            zone.right - zone.left,
            zone.bottom - zone.top,
            tampon.contexte,
            zone.left,
            zone.top,
            SRCCOPY,
        );
    }
    EndPaint(hwnd, &peinture);
}

/// Mode translucide : tout est redessiné dans un tampon ARGB puis affiché par UpdateLayeredWindow.
unsafe fn rendre_couches(hwnd: HWND, etat: &Etat) {
    let client = rectangle_client(hwnd);
    let (largeur, hauteur) = (client.right, client.bottom);
    if largeur <= 0 || hauteur <= 0 {
        return;
    }
    // Le zoom d'affichage de la fenêtre peut avoir changé sans qu'on ait reçu WM_DPICHANGED.
    let dpi_reel = dpi_valide(GetDpiForWindow(hwnd));
    if dpi_reel != etat.dpi.get() {
        etat.dpi.set(dpi_reel);
    }
    if etat.diagnostic_restant.get() > 0 {
        etat.diagnostic_restant.set(etat.diagnostic_restant.get() - 1);
        let mut fenetre: RECT = zeroed();
        GetWindowRect(hwnd, &mut fenetre);
        let mut client: RECT = zeroed();
        GetClientRect(hwnd, &mut client);
        let reglages = etat.reglages.borrow();
        natif::journal(&format!(
            "couches: agrandie={} position={},{} dpi_fenetre={} dpi_etat={} dpi_systeme={} conscience={} fenetre={}x{} client={}x{} tampon={}x{} opacite={} fond={:?}",
            IsZoomed(hwnd) != 0,
            fenetre.left,
            fenetre.top,
            GetDpiForWindow(hwnd),
            etat.dpi.get(),
            GetDpiForSystem(),
            GetAwarenessFromDpiAwarenessContext(GetWindowDpiAwarenessContext(hwnd)),
            fenetre.right - fenetre.left,
            fenetre.bottom - fenetre.top,
            client.right,
            client.bottom,
            largeur,
            hauteur,
            reglages.opacite,
            reglages.fond,
        ));
    }
    preparer_fond(etat, largeur, hauteur);

    // Le tampon couvre la FENÊTRE entière : UpdateLayeredWindow redimensionne la fenêtre à sa
    // taille, il doit donc valoir exactement la taille de la fenêtre. Fenêtre agrandie, Windows
    // la fait déborder de 8 px autour de la zone de travail (1382×736 pour 1366×720) alors que
    // notre zone client est calée sur la zone de travail. On dessine donc uniquement dans la zone
    // client (même repère que le mode opaque : mise en page, souris et dessin identiques) ;
    // le débordement reste transparent.
    let mut cadre: RECT = zeroed();
    let mut origine = POINT { x: 0, y: 0 };
    if GetWindowRect(hwnd, &mut cadre) == 0 || ClientToScreen(hwnd, &mut origine) == 0 {
        return;
    }
    let (tampon_l, tampon_h) = (cadre.right - cadre.left, cadre.bottom - cadre.top);
    if tampon_l <= 0 || tampon_h <= 0 {
        return;
    }
    let (dx, dy) = (origine.x - cadre.left, origine.y - cadre.top);

    let ecran = natif::dc_ecran();
    let zone = RECT { left: -dx, top: -dy, right: tampon_l - dx, bottom: tampon_h - dy };
    if let Some(mut tampon) = Tampon::nouveau(ecran, zone) {
        {
            let mut surface = tampon.surface();
            avec_scene(hwnd, etat, |p| scene::dessiner(&mut surface, p));
            let textes = std::mem::take(&mut surface.textes);
            rendre_textes(&mut surface, ecran, &textes);
            if IsZoomed(hwnd) == 0 {
                surface.arrondir_coins(RAYON_COINS * etat.dpi.get() as f32 / 96.0);
            }
            surface.alpha_minimum();
        }
        // Origine du DC remise à zéro : UpdateLayeredWindow lit le tampon depuis son coin haut-gauche.
        SetViewportOrgEx(tampon.contexte, 0, 0, null_mut());
        natif::presenter(hwnd, ecran, tampon.contexte, tampon_l, tampon_h);
    }
    natif::liberer_dc_ecran(ecran);
}

pub fn lancer() {
    unsafe {
        // Doit être appelé avant de créer la moindre fenêtre (netteté sur écrans HiDPI).
        SetProcessDpiAwarenessContext(-4isize as DPI_AWARENESS_CONTEXT); // PER_MONITOR_AWARE_V2
        natif::securiser_chargement_dll();

        let instance = GetModuleHandleW(null());
        let nom_classe = texte_large("HotbarWin32Fenetre");
        let classe = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(procedure_fenetre),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            // Icône intégrée par build.rs (ressource n° 1) ; null si absente = icône par défaut.
            hIcon: LoadIconW(instance, 1 as *const u16),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(), // pas de fond : on peint tout
            lpszMenuName: null(),
            lpszClassName: nom_classe.as_ptr(),
            hIconSm: LoadIconW(instance, 1 as *const u16),
        };
        if RegisterClassExW(&classe) == 0 {
            return;
        }

        let dpi_systeme = dpi_valide(GetDpiForSystem());
        let reglages = Reglages::charger();
        let image_enregistree = reglages.image.clone();
        // Lancé par Windows au démarrage de la session : on reste caché dans la zone de notification.
        let demarrage_cache = std::env::args().any(|a| a == "--demarrage");
        if reglages.demarrer_avec_windows {
            // Remet la commande à jour (si le dossier d'Orbite a changé).
            natif::definir_demarrage(true);
        }
        natif::initialiser_com();
        let mut apps_enregistrees = apps::charger();
        for app in apps_enregistrees.iter_mut() {
            app.icone = charger_icone_app(app);
        }
        let etat = Box::into_raw(Box::new(Etat {
            survol: Cell::new(Bouton::Aucun),
            appuye: Cell::new(Bouton::Aucun),
            suivi_souris: Cell::new(false),
            active: Cell::new(true),
            parametres_ouverts: Cell::new(false),
            dpi: Cell::new(dpi_systeme),
            survol_page: Cell::new(Controle::Aucun),
            appuye_page: Cell::new(Controle::Aucun),
            defilement: Cell::new(0),
            erreur_image: Cell::new(false),
            reglages: RefCell::new(reglages),
            fond: RefCell::new(Fond::vide()),
            systeme_sombre: Cell::new(natif::theme_systeme_sombre()),
            en_couches: Cell::new(false),
            flou: Cell::new(false),
            rendu_en_attente: Cell::new(false),
            apps: RefCell::new(apps_enregistrees),
            categories: RefCell::new(apps::charger_categories()),
            survol_case: Cell::new(None),
            appuye_case: Cell::new(None),
            defilement_accueil: Cell::new(0),
            recherche_ouverte: Cell::new(false),
            requete: RefCell::new(String::new()),
            renommage: RefCell::new(None),
            quitter: Cell::new(false),
            capture_app: Cell::new(None),
            scan: RefCell::new(Vec::new()),
            clavier_actif: Cell::new(false),
            derniere_souris: Cell::new((-1, -1)),
            msg_barre: Cell::new(0),
            glisse: Cell::new(None),
            depart_glisse: Cell::new((0, 0)),
            edition: RefCell::new(None),
            section: Cell::new(Section::Apparence),
            capture: Cell::new(None),
            diagnostic_restant: Cell::new(0),
        }));
        if !image_enregistree.is_empty() {
            charger_fond(&*etat, &image_enregistree);
        }

        // Créée cachée : on l'affiche seulement quand tout est prêt.
        let titre = texte_large(TITRE);
        let hwnd = CreateWindowExW(
            0,
            nom_classe.as_ptr(),
            titre.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            mise_a_echelle(LARGEUR_INITIALE, dpi_systeme),
            mise_a_echelle(HAUTEUR_INITIALE, dpi_systeme),
            null_mut(),
            null_mut(),
            instance,
            etat as *const c_void,
        );
        if hwnd.is_null() {
            drop(Box::from_raw(etat));
            return;
        }
        (*etat).dpi.set(dpi_valide(GetDpiForWindow(hwnd)));
        natif::accepter_fichiers(hwnd);
        (*etat).msg_barre.set(natif::message_barre_des_taches());
        natif::zone_notification(hwnd, 0, icone_programme(), WM_ICONE, TITRE);
        // Au démarrage, un raccourci global déjà pris par un autre programme est ignoré sans bruit.
        appliquer_raccourci_global(hwnd, &*etat);

        // Ombre + coins arrondis Windows 11 (ignoré sur les versions qui ne le gèrent pas).
        let marges = MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 1, cyBottomHeight: 0 };
        DwmExtendFrameIntoClientArea(hwnd, &marges);
        let preference_coins: u32 = 2; // DWMWCP_ROUND
        DwmSetWindowAttribute(
            hwnd,
            33, // DWMWA_WINDOW_CORNER_PREFERENCE
            &preference_coins as *const u32 as *const c_void,
            size_of::<u32>() as u32,
        );
        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );

        // Réglages sauvegardés : fenêtre translucide / flou dès le démarrage.
        synchroniser_fenetre(hwnd, &*etat);

        if !demarrage_cache {
            ShowWindow(hwnd, SW_SHOW);
            if (*etat).en_couches.get() {
                rendre_couches(hwnd, &*etat);
            } else {
                UpdateWindow(hwnd);
            }
        }

        let mut message: MSG = zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        // La fenêtre est détruite et la boucle terminée : plus personne n'utilise l'état.
        drop(Box::from_raw(etat));
    }
}
