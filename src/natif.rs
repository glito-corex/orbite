//! Appels Windows « optionnels » chargés à la demande (aucune dépendance de
//! compilation en plus) : fenêtre translucide (UpdateLayeredWindow), flou du
//! bureau, thème de Windows, sélecteur de fichier et décodage d'image (GDI+).

use std::ffi::c_void;
use std::mem::{size_of, transmute, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::dessin::texte_large;

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(nom: *const u16) -> *mut c_void;
    fn LoadLibraryExW(nom: *const u16, fichier: *mut c_void, drapeaux: u32) -> *mut c_void;
    fn SetDllDirectoryW(nom: *const u16) -> i32;
    fn GetProcAddress(module: *mut c_void, nom: *const u8) -> *mut c_void;
}

#[link(name = "user32")]
extern "system" {
    fn GetDC(hwnd: *mut c_void) -> *mut c_void;
    fn ReleaseDC(hwnd: *mut c_void, hdc: *mut c_void) -> i32;
    fn UpdateLayeredWindow(
        hwnd: *mut c_void,
        hdc_destination: *mut c_void,
        point_destination: *const Point,
        taille: *const Taille,
        hdc_source: *mut c_void,
        point_source: *const Point,
        cle: u32,
        melange: *const Melange,
        drapeaux: u32,
    ) -> i32;
    fn LoadCursorW(instance: *mut c_void, nom: *const u16) -> *mut c_void;
    fn SetCursor(curseur: *mut c_void) -> *mut c_void;
    fn ClientToScreen(hwnd: *mut c_void, point: *mut Point) -> i32;
    fn CreatePopupMenu() -> *mut c_void;
    fn AppendMenuW(menu: *mut c_void, drapeaux: u32, id: usize, texte: *const u16) -> i32;
    fn TrackPopupMenu(
        menu: *mut c_void,
        drapeaux: u32,
        x: i32,
        y: i32,
        reserve: i32,
        hwnd: *mut c_void,
        rect: *const c_void,
    ) -> i32;
    fn DestroyMenu(menu: *mut c_void) -> i32;
    fn DestroyIcon(icone: *mut c_void) -> i32;
    fn MessageBoxW(hwnd: *mut c_void, texte: *const u16, titre: *const u16, style: u32) -> i32;
}

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Taille {
    cx: i32,
    cy: i32,
}

#[repr(C)]
struct Melange {
    operation: u8,
    drapeaux: u8,
    alpha_source: u8,
    format: u8,
}

/// Retire le dossier courant du chemin de recherche des DLL (à appeler au démarrage).
pub fn securiser_chargement_dll() {
    unsafe {
        let vide = [0u16];
        SetDllDirectoryW(vide.as_ptr());
    }
}

/// Charge une fonction d'une DLL système (null si absente).
///
/// La recherche est limitée à System32 (LOAD_LIBRARY_SEARCH_SYSTEM32) : sans cela, une DLL
/// piégée du même nom posée à côté de l'exécutable ou dans le dossier courant serait
/// chargée à la place de la vraie (« DLL planting »). Seule gdiplus.dll, qui peut n'exister
/// que dans WinSxS, garde un repli sur la recherche classique.
unsafe fn fonction(bibliotheque: &str, nom: &'static [u8]) -> *mut c_void {
    const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;
    let dll = texte_large(bibliotheque);
    let mut module = LoadLibraryExW(dll.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
    if module.is_null() && bibliotheque.eq_ignore_ascii_case("gdiplus.dll") {
        module = LoadLibraryW(dll.as_ptr());
    }
    if module.is_null() {
        return null_mut();
    }
    GetProcAddress(module, nom.as_ptr())
}

// ───────────────────────────── Affichage ─────────────────────────────

/// DC de l'écran, nécessaire pour créer le tampon et appeler UpdateLayeredWindow.
pub unsafe fn dc_ecran() -> *mut c_void {
    GetDC(null_mut())
}

pub unsafe fn liberer_dc_ecran(dc: *mut c_void) {
    ReleaseDC(null_mut(), dc);
}

/// Affiche le tampon (pixels ARGB prémultipliés) comme contenu de la fenêtre en couches.
pub unsafe fn presenter(hwnd: *mut c_void, dc_ecran: *mut c_void, dc_memoire: *mut c_void, largeur: i32, hauteur: i32) {
    let taille = Taille { cx: largeur, cy: hauteur };
    let origine = Point { x: 0, y: 0 };
    let melange = Melange { operation: 0 /* AC_SRC_OVER */, drapeaux: 0, alpha_source: 255, format: 1 /* AC_SRC_ALPHA */ };
    UpdateLayeredWindow(
        hwnd,
        dc_ecran,
        null(),
        &taille,
        dc_memoire,
        &origine,
        0,
        &melange,
        2, // ULW_ALPHA
    );
}

/// Curseur « main » (survol des boutons) ou flèche.
pub unsafe fn definir_curseur(main: bool) {
    let identifiant: usize = if main { 32649 } else { 32512 }; // IDC_HAND / IDC_ARROW
    let curseur = LoadCursorW(null_mut(), identifiant as *const u16);
    if !curseur.is_null() {
        SetCursor(curseur);
    }
}

// ───────────────────────────── Flou du bureau ─────────────────────────────

#[repr(C)]
struct PolitiqueAccent {
    etat: i32,
    drapeaux: i32,
    couleur: u32,
    animation: i32,
}

#[repr(C)]
struct DonneesAttribut {
    attribut: i32,
    donnees: *mut c_void,
    taille: usize,
}

/// Active / désactive le flou du bureau derrière la fenêtre (API non documentée mais
/// utilisée par de nombreuses applications ; sans effet si Windows ne la propose pas).
pub unsafe fn appliquer_flou(hwnd: *mut c_void, actif: bool) {
    let pointeur = fonction("user32.dll", b"SetWindowCompositionAttribute\0");
    if pointeur.is_null() {
        return;
    }
    type Fonction = unsafe extern "system" fn(*mut c_void, *mut DonneesAttribut) -> i32;
    let appeler: Fonction = transmute(pointeur);
    let mut politique = PolitiqueAccent {
        etat: if actif { 3 } else { 0 }, // ACCENT_ENABLE_BLURBEHIND / ACCENT_DISABLED
        drapeaux: 0,
        couleur: 0,
        animation: 0,
    };
    let mut donnees = DonneesAttribut {
        attribut: 19, // WCA_ACCENT_POLICY
        donnees: &mut politique as *mut PolitiqueAccent as *mut c_void,
        taille: size_of::<PolitiqueAccent>(),
    };
    appeler(hwnd, &mut donnees);
}

// ───────────────────────────── Thème de Windows ─────────────────────────────

/// true si les applications de Windows utilisent le thème sombre.
pub fn theme_systeme_sombre() -> bool {
    unsafe {
        let pointeur = fonction("advapi32.dll", b"RegGetValueW\0");
        if pointeur.is_null() {
            return true;
        }
        type Fonction =
            unsafe extern "system" fn(isize, *const u16, *const u16, u32, *mut u32, *mut c_void, *mut u32) -> i32;
        let lire: Fonction = transmute(pointeur);
        let cle = texte_large("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
        let valeur = texte_large("AppsUseLightTheme");
        let mut donnee: u32 = 1;
        let mut taille: u32 = 4;
        let resultat = lire(
            0x8000_0001u32 as i32 as isize, // HKEY_CURRENT_USER
            cle.as_ptr(),
            valeur.as_ptr(),
            0x10, // RRF_RT_REG_DWORD
            null_mut(),
            &mut donnee as *mut u32 as *mut c_void,
            &mut taille,
        );
        resultat != 0 || donnee == 0
    }
}

// ───────────────────────────── Sélecteur de fichier ─────────────────────────────

#[repr(C)]
struct OuvrirFichier {
    taille_structure: u32,
    proprietaire: *mut c_void,
    instance: *mut c_void,
    filtre: *const u16,
    filtre_perso: *mut u16,
    max_filtre_perso: u32,
    indice_filtre: u32,
    fichier: *mut u16,
    max_fichier: u32,
    titre_fichier: *mut u16,
    max_titre_fichier: u32,
    dossier_initial: *const u16,
    titre: *const u16,
    drapeaux: u32,
    decalage_nom: u16,
    decalage_extension: u16,
    extension_defaut: *const u16,
    donnee_perso: isize,
    crochet: *mut c_void,
    modele: *const u16,
    reserve: *mut c_void,
    reserve_dw: u32,
    drapeaux_ex: u32,
}

/// Boîte de dialogue « Ouvrir » pour choisir une image. Retourne le chemin choisi.
pub fn choisir_image(hwnd: *mut c_void) -> Option<String> {
    choisir_fichier(
        hwnd,
        "Choisir une image de fond",
        &["Images\0*.png;*.jpg;*.jpeg;*.bmp;*.gif\0", "Tous les fichiers\0*.*\0"],
    )
}

/// Boîte de dialogue « Ouvrir » pour choisir une application ou un raccourci.
pub fn choisir_application(hwnd: *mut c_void) -> Option<String> {
    choisir_fichier(
        hwnd,
        "Choisir une application ou un jeu",
        &["Applications et raccourcis\0*.exe;*.lnk;*.url;*.bat;*.cmd\0", "Tous les fichiers\0*.*\0"],
    )
}

/// Boîte de dialogue « Ouvrir » pour choisir une sauvegarde de configuration.
pub fn choisir_sauvegarde(hwnd: *mut c_void) -> Option<String> {
    choisir_fichier(hwnd, "Importer une configuration Orbite", &["Sauvegarde Orbite\0*.orbite\0", "Tous les fichiers\0*.*\0"])
}

/// Boîte de dialogue « Enregistrer sous » pour exporter la configuration.
pub fn enregistrer_sauvegarde(hwnd: *mut c_void) -> Option<String> {
    dialogue_fichier(
        hwnd,
        "Exporter la configuration Orbite",
        &["Sauvegarde Orbite\0*.orbite\0"],
        Some(("orbite-sauvegarde.orbite", "orbite")),
    )
}

/// `filtres` : paires « libellé\0motif\0 ». Retourne le chemin choisi.
fn choisir_fichier(hwnd: *mut c_void, titre: &str, filtres: &[&str]) -> Option<String> {
    dialogue_fichier(hwnd, titre, filtres, None)
}

/// `enregistrer` : Some((nom proposé, extension ajoutée par défaut)) pour « Enregistrer sous »,
/// None pour « Ouvrir ».
fn dialogue_fichier(hwnd: *mut c_void, titre: &str, filtres: &[&str], enregistrer: Option<(&str, &str)>) -> Option<String> {
    unsafe {
        let pointeur = fonction(
            "comdlg32.dll",
            if enregistrer.is_some() { b"GetSaveFileNameW\0" as &[u8] } else { b"GetOpenFileNameW\0" },
        );
        if pointeur.is_null() {
            return None;
        }
        type Fonction = unsafe extern "system" fn(*mut OuvrirFichier) -> i32;
        let ouvrir: Fonction = transmute(pointeur);

        // Filtre : paires « libellé\0motif\0 », terminées par un double \0.
        let mut filtre: Vec<u16> = Vec::new();
        for morceau in filtres {
            filtre.extend(morceau.encode_utf16());
        }
        filtre.push(0);
        let titre = texte_large(titre);
        let mut tampon = vec![0u16; 1024];
        let extension = texte_large(enregistrer.map_or("", |(_, e)| e));
        if let Some((nom, _)) = enregistrer {
            for (i, c) in nom.encode_utf16().take(tampon.len() - 1).enumerate() {
                tampon[i] = c;
            }
        }

        let mut ofn: OuvrirFichier = zeroed();
        ofn.taille_structure = size_of::<OuvrirFichier>() as u32;
        ofn.proprietaire = hwnd;
        ofn.filtre = filtre.as_ptr();
        ofn.indice_filtre = 1;
        ofn.fichier = tampon.as_mut_ptr();
        ofn.max_fichier = tampon.len() as u32;
        ofn.titre = titre.as_ptr();
        if enregistrer.is_some() {
            // EXPLORER | OVERWRITEPROMPT | PATHMUSTEXIST | HIDEREADONLY | NOCHANGEDIR
            ofn.drapeaux = 0x0008_0000 | 0x2 | 0x800 | 0x4 | 0x8;
            ofn.extension_defaut = extension.as_ptr();
        } else {
            // EXPLORER | FILEMUSTEXIST | PATHMUSTEXIST | HIDEREADONLY | NOCHANGEDIR
            ofn.drapeaux = 0x0008_0000 | 0x1000 | 0x0800 | 0x4 | 0x8;
        }

        if ouvrir(&mut ofn) == 0 {
            return None;
        }
        let fin = tampon.iter().position(|c| *c == 0).unwrap_or(tampon.len());
        Some(String::from_utf16_lossy(&tampon[..fin]))
    }
}

// ───────────────────────────── Décodage d'image (GDI+) ─────────────────────────────

pub struct ImageChargee {
    /// Pixels 0x00RRGGBB.
    pub pixels: Vec<u32>,
    pub largeur: i32,
    pub hauteur: i32,
    pub luminance: f32,
}

#[repr(C)]
struct EntreeGdiPlus {
    version: u32,
    rappel_debogage: *mut c_void,
    sans_thread_arriere_plan: i32,
    sans_codecs_externes: i32,
}

#[repr(C)]
struct RectGdiPlus {
    x: i32,
    y: i32,
    largeur: i32,
    hauteur: i32,
}

#[repr(C)]
struct DonneesBitmap {
    largeur: u32,
    hauteur: u32,
    pas: i32,
    format: i32,
    scan0: *mut c_void,
    reserve: usize,
}

static JETON_GDIPLUS: AtomicUsize = AtomicUsize::new(0);

unsafe fn demarrer_gdiplus() -> bool {
    if JETON_GDIPLUS.load(Ordering::Relaxed) != 0 {
        return true;
    }
    let pointeur = fonction("gdiplus.dll", b"GdiplusStartup\0");
    if pointeur.is_null() {
        return false;
    }
    type Fonction = unsafe extern "system" fn(*mut usize, *const EntreeGdiPlus, *mut c_void) -> i32;
    let demarrer: Fonction = transmute(pointeur);
    let entree = EntreeGdiPlus { version: 1, rappel_debogage: null_mut(), sans_thread_arriere_plan: 0, sans_codecs_externes: 0 };
    let mut jeton: usize = 0;
    if demarrer(&mut jeton, &entree, null_mut()) != 0 {
        return false;
    }
    JETON_GDIPLUS.store(jeton, Ordering::Relaxed);
    true
}

/// Décode une image (PNG, JPG, BMP, GIF…) et la réduit à `maximum` pixels sur le grand côté.
pub fn charger_image(chemin: &str, maximum: i32) -> Option<ImageChargee> {
    unsafe {
        if !demarrer_gdiplus() {
            return None;
        }
        type Creer = unsafe extern "system" fn(*const u16, *mut *mut c_void) -> i32;
        type Dimension = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
        type Verrouiller = unsafe extern "system" fn(*mut c_void, *const RectGdiPlus, u32, i32, *mut DonneesBitmap) -> i32;
        type Deverrouiller = unsafe extern "system" fn(*mut c_void, *mut DonneesBitmap) -> i32;
        type Liberer = unsafe extern "system" fn(*mut c_void) -> i32;

        let p_creer = fonction("gdiplus.dll", b"GdipCreateBitmapFromFile\0");
        let p_largeur = fonction("gdiplus.dll", b"GdipGetImageWidth\0");
        let p_hauteur = fonction("gdiplus.dll", b"GdipGetImageHeight\0");
        let p_verrou = fonction("gdiplus.dll", b"GdipBitmapLockBits\0");
        let p_deverrou = fonction("gdiplus.dll", b"GdipBitmapUnlockBits\0");
        let p_liberer = fonction("gdiplus.dll", b"GdipDisposeImage\0");
        if [p_creer, p_largeur, p_hauteur, p_verrou, p_deverrou, p_liberer].iter().any(|p| p.is_null()) {
            return None;
        }
        let creer: Creer = transmute(p_creer);
        let largeur_image: Dimension = transmute(p_largeur);
        let hauteur_image: Dimension = transmute(p_hauteur);
        let verrouiller: Verrouiller = transmute(p_verrou);
        let deverrouiller: Deverrouiller = transmute(p_deverrou);
        let liberer: Liberer = transmute(p_liberer);

        let nom = texte_large(chemin);
        let mut bitmap: *mut c_void = null_mut();
        if creer(nom.as_ptr(), &mut bitmap) != 0 || bitmap.is_null() {
            return None;
        }
        let (mut sl, mut sh) = (0u32, 0u32);
        largeur_image(bitmap, &mut sl);
        hauteur_image(bitmap, &mut sh);
        // Plafond aussi sur le nombre total de pixels : GDI+ convertit toute l'image en
        // ARGB 32 bits au verrouillage (32768 × 32768 = 4 Go).
        if sl == 0 || sh == 0 || sl > 32768 || sh > 32768 || (sl as u64) * (sh as u64) > 100_000_000 {
            liberer(bitmap);
            return None;
        }
        let zone = RectGdiPlus { x: 0, y: 0, largeur: sl as i32, hauteur: sh as i32 };
        let mut donnees: DonneesBitmap = zeroed();
        // ImageLockModeRead (1), PixelFormat32bppARGB (0x0026200A)
        if verrouiller(bitmap, &zone, 1, 0x0026_200A, &mut donnees) != 0 || donnees.scan0.is_null() {
            liberer(bitmap);
            return None;
        }

        let (sl, sh) = (sl as i32, sh as i32);
        let facteur = (maximum as f32 / sl.max(sh) as f32).min(1.0);
        let dl = ((sl as f32 * facteur).round() as i32).max(1);
        let dh = ((sh as f32 * facteur).round() as i32).max(1);
        let mut pixels = vec![0u32; (dl * dh) as usize];
        let mut somme_lum = 0.0f64;

        for y in 0..dh {
            let y0 = (y as i64 * sh as i64 / dh as i64) as i32;
            let y1 = (((y + 1) as i64 * sh as i64 / dh as i64) as i32).max(y0 + 1).min(sh);
            let pas_y = ((y1 - y0) / 3).max(1);
            for x in 0..dl {
                let x0 = (x as i64 * sl as i64 / dl as i64) as i32;
                let x1 = (((x + 1) as i64 * sl as i64 / dl as i64) as i32).max(x0 + 1).min(sl);
                let pas_x = ((x1 - x0) / 3).max(1);
                let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
                let mut sy = y0;
                while sy < y1 {
                    let ligne = (donnees.scan0 as *const u8).offset(sy as isize * donnees.pas as isize) as *const u32;
                    let mut sx = x0;
                    while sx < x1 {
                        let p = *ligne.offset(sx as isize);
                        let a = p >> 24;
                        // Composite sur noir si l'image est transparente.
                        r += ((p >> 16) & 0xFF) * a / 255;
                        g += ((p >> 8) & 0xFF) * a / 255;
                        b += (p & 0xFF) * a / 255;
                        n += 1;
                        sx += pas_x;
                    }
                    sy += pas_y;
                }
                let n = n.max(1);
                let (r, g, b) = (r / n, g / n, b / n);
                pixels[(y * dl + x) as usize] = (r << 16) | (g << 8) | b;
                somme_lum += (0.2126 * r as f64 + 0.7152 * g as f64 + 0.0722 * b as f64) / 255.0;
            }
        }
        deverrouiller(bitmap, &mut donnees);
        liberer(bitmap);

        Some(ImageChargee {
            pixels,
            largeur: dl,
            hauteur: dh,
            luminance: (somme_lum / (dl as f64 * dh as f64)) as f32,
        })
    }
}

// ───────────────────────────── Applications ─────────────────────────────

/// Initialise COM (recommandé par Windows avant ShellExecute et les boîtes de dialogue).
pub fn initialiser_com() {
    unsafe {
        let pointeur = fonction("ole32.dll", b"CoInitializeEx\0");
        if !pointeur.is_null() {
            type Fonction = unsafe extern "system" fn(*mut c_void, u32) -> i32;
            let init: Fonction = transmute(pointeur);
            init(null_mut(), 2); // COINIT_APARTMENTTHREADED
        }
    }
}

/// Lance un programme, un raccourci (.lnk / .url) ou n'importe quel fichier, comme un
/// double-clic dans l'Explorateur. Retourne false si Windows refuse.
pub fn lancer(hwnd: *mut c_void, chemin: &str) -> bool {
    lancer_verbe(hwnd, "open", chemin) > 32
}

/// Comme `lancer`, avec un verbe Windows (« open », « runas » = en administrateur).
/// Retourne le code de ShellExecute : > 32 = réussi, 5 = refusé (ou UAC annulé).
pub fn lancer_verbe(hwnd: *mut c_void, verbe: &str, chemin: &str) -> isize {
    unsafe {
        let pointeur = fonction("shell32.dll", b"ShellExecuteW\0");
        if pointeur.is_null() {
            return 0;
        }
        type Fonction =
            unsafe extern "system" fn(*mut c_void, *const u16, *const u16, *const u16, *const u16, i32) -> isize;
        let executer: Fonction = transmute(pointeur);
        let operation = texte_large(verbe);
        let fichier = texte_large(chemin);
        // Dossier de travail = dossier du programme (beaucoup de jeux en ont besoin).
        let dossier = chemin.rfind(['\\', '/']).filter(|i| *i > 0).map(|i| {
            let d = &chemin[..i];
            texte_large(&if d.ends_with(':') { format!("{d}\\") } else { d.to_string() })
        });
        let dossier_ptr = dossier.as_ref().map_or(null(), |d| d.as_ptr());
        executer(hwnd, operation.as_ptr(), fichier.as_ptr(), null(), dossier_ptr, 1 /* SW_SHOWNORMAL */)
    }
}

/// Ouvre l'Explorateur sur le dossier du fichier, fichier sélectionné.
pub fn ouvrir_emplacement(hwnd: *mut c_void, chemin: &str) -> bool {
    unsafe {
        let pointeur = fonction("shell32.dll", b"ShellExecuteW\0");
        if pointeur.is_null() {
            return false;
        }
        type Fonction =
            unsafe extern "system" fn(*mut c_void, *const u16, *const u16, *const u16, *const u16, i32) -> isize;
        let executer: Fonction = transmute(pointeur);
        let operation = texte_large("open");
        let programme = texte_large("explorer.exe");
        let parametres = texte_large(&format!("/select,\"{}\"", chemin.replace('/', "\\")));
        executer(hwnd, operation.as_ptr(), programme.as_ptr(), parametres.as_ptr(), null(), 1) > 32
    }
}

// ───────────────────────────── Démarrage avec Windows ─────────────────────────────

/// Active ou retire le démarrage d'Orbite avec la session Windows (clé « Run » de l'utilisateur,
/// sans droits administrateur). Orbite est lancé avec `--demarrage` : il reste alors caché
/// dans la zone de notification. Retourne false si le registre refuse.
pub fn definir_demarrage(actif: bool) -> bool {
    unsafe {
        let creer = fonction("advapi32.dll", b"RegCreateKeyExW\0");
        let ecrire = fonction("advapi32.dll", b"RegSetValueExW\0");
        let supprimer = fonction("advapi32.dll", b"RegDeleteValueW\0");
        let fermer = fonction("advapi32.dll", b"RegCloseKey\0");
        if creer.is_null() || ecrire.is_null() || supprimer.is_null() || fermer.is_null() {
            return false;
        }
        type Creer = unsafe extern "system" fn(
            isize,
            *const u16,
            u32,
            *const u16,
            u32,
            u32,
            *const c_void,
            *mut isize,
            *mut u32,
        ) -> i32;
        let creer: Creer = transmute(creer);
        let ecrire: unsafe extern "system" fn(isize, *const u16, u32, u32, *const u8, u32) -> i32 = transmute(ecrire);
        let supprimer: unsafe extern "system" fn(isize, *const u16) -> i32 = transmute(supprimer);
        let fermer: unsafe extern "system" fn(isize) -> i32 = transmute(fermer);

        let sous_cle = texte_large("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
        let nom = texte_large("Orbite");
        let mut cle: isize = 0;
        // HKEY_CURRENT_USER, KEY_SET_VALUE
        if creer(0x8000_0001u32 as i32 as isize, sous_cle.as_ptr(), 0, null(), 0, 0x0002, null(), &mut cle, null_mut()) != 0 {
            return false;
        }
        let ok = if actif {
            match std::env::current_exe() {
                Ok(exe) => {
                    let commande = texte_large(&format!("\"{}\" --demarrage", exe.display()));
                    // `texte_large` termine par un 0 : la taille en octets l'inclut.
                    ecrire(cle, nom.as_ptr(), 0, 1 /* REG_SZ */, commande.as_ptr() as *const u8, (commande.len() * 2) as u32) == 0
                }
                Err(_) => false,
            }
        } else {
            // 2 = valeur déjà absente : c'est le résultat voulu.
            let code = supprimer(cle, nom.as_ptr());
            code == 0 || code == 2
        };
        fermer(cle);
        ok
    }
}

// ───────────────────────────── Zone de notification ─────────────────────────────

/// NOTIFYICONDATAW (disposition Vista et suivantes).
#[repr(C)]
struct DonneesIcone {
    taille: u32,
    hwnd: *mut c_void,
    id: u32,
    drapeaux: u32,
    message: u32,
    icone: *mut c_void,
    info_bulle: [u16; 128],
    etat: u32,
    masque_etat: u32,
    info: [u16; 256],
    version: u32,
    titre_info: [u16; 64],
    drapeaux_info: u32,
    guid: [u8; 16],
    icone_info: *mut c_void,
}

/// Ajoute (0), modifie (1) ou retire (2) l'icône d'Orbite près de l'horloge.
/// `message` : message envoyé à la fenêtre pour les événements souris de l'icône.
pub fn zone_notification(hwnd: *mut c_void, operation: u32, icone: *mut c_void, message: u32, info_bulle: &str) -> bool {
    unsafe {
        let pointeur = fonction("shell32.dll", b"Shell_NotifyIconW\0");
        if pointeur.is_null() {
            return false;
        }
        let notifier: unsafe extern "system" fn(u32, *const DonneesIcone) -> i32 = transmute(pointeur);
        let mut donnees: DonneesIcone = zeroed();
        donnees.taille = size_of::<DonneesIcone>() as u32;
        donnees.hwnd = hwnd;
        donnees.id = 1;
        donnees.drapeaux = 0x1 | 0x2 | 0x4; // NIF_MESSAGE | NIF_ICON | NIF_TIP
        donnees.message = message;
        donnees.icone = icone;
        for (i, c) in info_bulle.encode_utf16().take(127).enumerate() {
            donnees.info_bulle[i] = c;
        }
        notifier(operation, &donnees) != 0
    }
}

/// Numéro du message envoyé par Windows quand l'Explorateur redémarre (il faut alors
/// remettre l'icône de la zone de notification).
pub fn message_barre_des_taches() -> u32 {
    unsafe {
        let pointeur = fonction("user32.dll", b"RegisterWindowMessageW\0");
        if pointeur.is_null() {
            return 0;
        }
        let enregistrer: unsafe extern "system" fn(*const u16) -> u32 = transmute(pointeur);
        let nom = texte_large("TaskbarCreated");
        enregistrer(nom.as_ptr())
    }
}

/// Menu contextuel à l'emplacement actuel du curseur (clic sur l'icône de la zone de notification).
pub fn menu_au_curseur(hwnd: *mut c_void, entrees: &[(u32, &str)]) -> u32 {
    unsafe {
        let position = fonction("user32.dll", b"GetCursorPos\0");
        let premier_plan = fonction("user32.dll", b"SetForegroundWindow\0");
        let poster = fonction("user32.dll", b"PostMessageW\0");
        if position.is_null() || premier_plan.is_null() || poster.is_null() {
            return 0;
        }
        let position: unsafe extern "system" fn(*mut Point) -> i32 = transmute(position);
        let premier_plan: unsafe extern "system" fn(*mut c_void) -> i32 = transmute(premier_plan);
        let poster: unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> i32 = transmute(poster);
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return 0;
        }
        for (id, libelle) in entrees {
            let texte = texte_large(libelle);
            AppendMenuW(menu, 0, *id as usize, texte.as_ptr());
        }
        let mut point = Point { x: 0, y: 0 };
        position(&mut point);
        // Sans cela, le menu d'une icône de notification ne se ferme pas quand on clique ailleurs.
        premier_plan(hwnd);
        let choix = TrackPopupMenu(menu, 0x0100 | 0x0002, point.x, point.y, 0, hwnd, null());
        poster(hwnd, 0, 0, 0); // WM_NULL
        DestroyMenu(menu);
        if choix > 0 {
            choix as u32
        } else {
            0
        }
    }
}

/// Vraie icône d'un programme / raccourci, décodée en pixels ARGB prémultipliés.
pub fn icone_fichier(chemin: &str) -> Option<crate::apps::Icone> {
    unsafe {
        let hicone = obtenir_hicone(chemin)?;
        let resultat = icone_depuis_hicone(hicone);
        DestroyIcon(hicone);
        resultat
    }
}

unsafe fn obtenir_hicone(chemin: &str) -> Option<*mut c_void> {
    let nom = texte_large(chemin);

    // 1. Extraction directe à 256 px (exe, dll, ico) : bien plus nette que les 32 px habituels,
    // et la réduction fine est faite ensuite par notre propre dessin (moins de pixellisation).
    let p = fonction("user32.dll", b"PrivateExtractIconsW\0");
    if !p.is_null() {
        type Fonction =
            unsafe extern "system" fn(*const u16, i32, i32, i32, *mut *mut c_void, *mut u32, u32, u32) -> u32;
        let extraire: Fonction = transmute(p);
        let mut icone: *mut c_void = null_mut();
        let mut identifiant: u32 = 0;
        if extraire(nom.as_ptr(), 0, 256, 256, &mut icone, &mut identifiant, 1, 0) == 1 && !icone.is_null() {
            return Some(icone);
        }
    }

    // 2. Repli : icône de l'Explorateur (fonctionne aussi pour les .lnk / .url), 32 px.
    #[repr(C)]
    struct InfosFichier {
        icone: *mut c_void,
        indice: i32,
        attributs: u32,
        nom_affiche: [u16; 260],
        type_nom: [u16; 80],
    }
    let p = fonction("shell32.dll", b"SHGetFileInfoW\0");
    if p.is_null() {
        return None;
    }
    type Infos = unsafe extern "system" fn(*const u16, u32, *mut InfosFichier, u32, u32) -> usize;
    let infos_fichier: Infos = transmute(p);
    let mut infos: InfosFichier = zeroed();
    // SHGFI_ICON | SHGFI_LARGEICON
    if infos_fichier(nom.as_ptr(), 0, &mut infos, size_of::<InfosFichier>() as u32, 0x100) != 0
        && !infos.icone.is_null()
    {
        return Some(infos.icone);
    }
    None
}

unsafe fn icone_depuis_hicone(hicone: *mut c_void) -> Option<crate::apps::Icone> {
    if !demarrer_gdiplus() {
        return None;
    }
    type Creer = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
    type Dimension = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
    type Verrouiller = unsafe extern "system" fn(*mut c_void, *const RectGdiPlus, u32, i32, *mut DonneesBitmap) -> i32;
    type Deverrouiller = unsafe extern "system" fn(*mut c_void, *mut DonneesBitmap) -> i32;
    type Liberer = unsafe extern "system" fn(*mut c_void) -> i32;

    let p_creer = fonction("gdiplus.dll", b"GdipCreateBitmapFromHICON\0");
    let p_largeur = fonction("gdiplus.dll", b"GdipGetImageWidth\0");
    let p_hauteur = fonction("gdiplus.dll", b"GdipGetImageHeight\0");
    let p_verrou = fonction("gdiplus.dll", b"GdipBitmapLockBits\0");
    let p_deverrou = fonction("gdiplus.dll", b"GdipBitmapUnlockBits\0");
    let p_liberer = fonction("gdiplus.dll", b"GdipDisposeImage\0");
    if [p_creer, p_largeur, p_hauteur, p_verrou, p_deverrou, p_liberer].iter().any(|p| p.is_null()) {
        return None;
    }
    let creer: Creer = transmute(p_creer);
    let largeur_image: Dimension = transmute(p_largeur);
    let hauteur_image: Dimension = transmute(p_hauteur);
    let verrouiller: Verrouiller = transmute(p_verrou);
    let deverrouiller: Deverrouiller = transmute(p_deverrou);
    let liberer: Liberer = transmute(p_liberer);

    let mut bitmap: *mut c_void = null_mut();
    if creer(hicone, &mut bitmap) != 0 || bitmap.is_null() {
        return None;
    }
    let (mut l, mut h) = (0u32, 0u32);
    largeur_image(bitmap, &mut l);
    hauteur_image(bitmap, &mut h);
    if l == 0 || h == 0 || l > 512 || h > 512 {
        liberer(bitmap);
        return None;
    }
    let zone = RectGdiPlus { x: 0, y: 0, largeur: l as i32, hauteur: h as i32 };
    let mut donnees: DonneesBitmap = zeroed();
    // ImageLockModeRead (1), PixelFormat32bppPARGB (0x000E200B) : GDI+ prémultiplie pour nous.
    if verrouiller(bitmap, &zone, 1, 0x000E_200B, &mut donnees) != 0 || donnees.scan0.is_null() {
        liberer(bitmap);
        return None;
    }
    let mut pixels = Vec::with_capacity((l * h) as usize);
    let mut visible = false;
    for y in 0..h as isize {
        let ligne = (donnees.scan0 as *const u8).offset(y * donnees.pas as isize) as *const u32;
        for x in 0..l as isize {
            let p = *ligne.offset(x);
            visible |= (p >> 24) != 0;
            pixels.push(p);
        }
    }
    deverrouiller(bitmap, &mut donnees);
    liberer(bitmap);
    if !visible {
        return None; // icône entièrement transparente : on préfère la pastille colorée
    }
    Some(crate::apps::Icone { pixels, largeur: l as i32, hauteur: h as i32 })
}

/// Image choisie comme icône d'application : recadrée au carré (centre), réduite à `maximum` px
/// au plus, en pixels ARGB prémultipliés (la transparence d'un PNG est conservée).
pub fn charger_icone_image(chemin: &str, maximum: i32) -> Option<crate::apps::Icone> {
    unsafe {
        if !demarrer_gdiplus() {
            return None;
        }
        type Creer = unsafe extern "system" fn(*const u16, *mut *mut c_void) -> i32;
        type Dimension = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
        type Verrouiller = unsafe extern "system" fn(*mut c_void, *const RectGdiPlus, u32, i32, *mut DonneesBitmap) -> i32;
        type Deverrouiller = unsafe extern "system" fn(*mut c_void, *mut DonneesBitmap) -> i32;
        type Liberer = unsafe extern "system" fn(*mut c_void) -> i32;
        let p_creer = fonction("gdiplus.dll", b"GdipCreateBitmapFromFile\0");
        let p_largeur = fonction("gdiplus.dll", b"GdipGetImageWidth\0");
        let p_hauteur = fonction("gdiplus.dll", b"GdipGetImageHeight\0");
        let p_verrou = fonction("gdiplus.dll", b"GdipBitmapLockBits\0");
        let p_deverrou = fonction("gdiplus.dll", b"GdipBitmapUnlockBits\0");
        let p_liberer = fonction("gdiplus.dll", b"GdipDisposeImage\0");
        if [p_creer, p_largeur, p_hauteur, p_verrou, p_deverrou, p_liberer].iter().any(|p| p.is_null()) {
            return None;
        }
        let creer: Creer = transmute(p_creer);
        let largeur_image: Dimension = transmute(p_largeur);
        let hauteur_image: Dimension = transmute(p_hauteur);
        let verrouiller: Verrouiller = transmute(p_verrou);
        let deverrouiller: Deverrouiller = transmute(p_deverrou);
        let liberer: Liberer = transmute(p_liberer);

        let nom = texte_large(chemin);
        let mut bitmap: *mut c_void = null_mut();
        if creer(nom.as_ptr(), &mut bitmap) != 0 || bitmap.is_null() {
            return None;
        }
        let (mut sl, mut sh) = (0u32, 0u32);
        largeur_image(bitmap, &mut sl);
        hauteur_image(bitmap, &mut sh);
        if sl == 0 || sh == 0 || sl > 16384 || sh > 16384 || (sl as u64) * (sh as u64) > 64_000_000 {
            liberer(bitmap);
            return None;
        }
        let zone = RectGdiPlus { x: 0, y: 0, largeur: sl as i32, hauteur: sh as i32 };
        let mut donnees: DonneesBitmap = zeroed();
        // ImageLockModeRead (1), PixelFormat32bppPARGB (0x000E200B)
        if verrouiller(bitmap, &zone, 1, 0x000E_200B, &mut donnees) != 0 || donnees.scan0.is_null() {
            liberer(bitmap);
            return None;
        }
        let (sl, sh) = (sl as i32, sh as i32);
        let cote = sl.min(sh);
        let (ox, oy) = ((sl - cote) / 2, (sh - cote) / 2);
        let d = cote.min(maximum.max(16));
        let mut pixels = vec![0u32; (d * d) as usize];
        for y in 0..d {
            let y0 = oy + (y as i64 * cote as i64 / d as i64) as i32;
            let y1 = (oy + ((y + 1) as i64 * cote as i64 / d as i64) as i32).max(y0 + 1).min(sh);
            let pas_y = ((y1 - y0) / 3).max(1);
            for x in 0..d {
                let x0 = ox + (x as i64 * cote as i64 / d as i64) as i32;
                let x1 = (ox + ((x + 1) as i64 * cote as i64 / d as i64) as i32).max(x0 + 1).min(sl);
                let pas_x = ((x1 - x0) / 3).max(1);
                let (mut a, mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32, 0u32);
                let mut sy = y0;
                while sy < y1 {
                    let ligne = (donnees.scan0 as *const u8).offset(sy as isize * donnees.pas as isize) as *const u32;
                    let mut sx = x0;
                    while sx < x1 {
                        let p = *ligne.offset(sx as isize);
                        a += p >> 24;
                        r += (p >> 16) & 0xFF;
                        g += (p >> 8) & 0xFF;
                        b += p & 0xFF;
                        n += 1;
                        sx += pas_x;
                    }
                    sy += pas_y;
                }
                let n = n.max(1);
                pixels[(y * d + x) as usize] = ((a / n) << 24) | ((r / n) << 16) | ((g / n) << 8) | (b / n);
            }
        }
        deverrouiller(bitmap, &mut donnees);
        liberer(bitmap);
        if pixels.iter().all(|p| p >> 24 == 0) {
            return None;
        }
        Some(crate::apps::Icone { pixels, largeur: d, hauteur: d })
    }
}

/// Question Oui / Non (retourne true pour Oui).
pub fn confirmer(hwnd: *mut c_void, texte: &str) -> bool {
    unsafe {
        let t = texte_large(texte);
        let titre = texte_large("Orbite");
        // MB_YESNO | MB_ICONQUESTION ; IDYES = 6
        MessageBoxW(hwnd, t.as_ptr(), titre.as_ptr(), 0x4 | 0x20) == 6
    }
}

/// Enregistre (`actif`) ou libère le raccourci global n° `id`. Retourne false si Windows refuse
/// (combinaison déjà prise par un autre programme).
pub fn raccourci_global(hwnd: *mut c_void, id: i32, modificateurs: u32, touche: u32, actif: bool) -> bool {
    unsafe {
        let enregistrer = fonction("user32.dll", b"RegisterHotKey\0");
        let liberer = fonction("user32.dll", b"UnregisterHotKey\0");
        if enregistrer.is_null() || liberer.is_null() {
            return false;
        }
        let enregistrer: unsafe extern "system" fn(*mut c_void, i32, u32, u32) -> i32 = transmute(enregistrer);
        let liberer: unsafe extern "system" fn(*mut c_void, i32) -> i32 = transmute(liberer);
        liberer(hwnd, id);
        if !actif {
            return true;
        }
        enregistrer(hwnd, id, modificateurs, touche) != 0
    }
}

/// Menu contextuel à la position (x, y) en coordonnées client. `entrees` : (identifiant > 0, libellé).
/// Retourne l'identifiant choisi (0 = menu fermé sans choix).
pub fn menu_contextuel(hwnd: *mut c_void, x: i32, y: i32, entrees: &[(u32, &str)]) -> u32 {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return 0;
        }
        for (id, libelle) in entrees {
            let texte = texte_large(libelle);
            AppendMenuW(menu, 0 /* MF_STRING */, *id as usize, texte.as_ptr());
        }
        let mut point = Point { x, y };
        ClientToScreen(hwnd, &mut point);
        // TPM_RETURNCMD | TPM_RIGHTBUTTON : renvoie l'identifiant au lieu d'envoyer WM_COMMAND.
        let choix = TrackPopupMenu(menu, 0x0100 | 0x0002, point.x, point.y, 0, hwnd, null());
        DestroyMenu(menu);
        if choix > 0 {
            choix as u32
        } else {
            0
        }
    }
}

/// Autorise le glisser-déposer de fichiers depuis l'Explorateur sur la fenêtre (WM_DROPFILES).
pub fn accepter_fichiers(hwnd: *mut c_void) {
    unsafe {
        let p = fonction("shell32.dll", b"DragAcceptFiles\0");
        if !p.is_null() {
            let f: unsafe extern "system" fn(*mut c_void, i32) = transmute(p);
            f(hwnd, 1);
        }
    }
}

/// Lit (et libère) un WM_DROPFILES : chemins déposés + point de dépôt (coordonnées client).
pub fn fichiers_deposes(hdrop: isize) -> (Vec<String>, (i32, i32)) {
    #[repr(C)]
    struct Pt {
        x: i32,
        y: i32,
    }
    unsafe {
        let mut chemins = Vec::new();
        let mut point = (0, 0);
        let hdrop = hdrop as *mut c_void;
        let interroger = fonction("shell32.dll", b"DragQueryFileW\0");
        let position = fonction("shell32.dll", b"DragQueryPoint\0");
        let finir = fonction("shell32.dll", b"DragFinish\0");
        if !interroger.is_null() {
            let interroger: unsafe extern "system" fn(*mut c_void, u32, *mut u16, u32) -> u32 =
                transmute(interroger);
            let nombre = interroger(hdrop, 0xFFFF_FFFF, null_mut(), 0).min(64);
            for i in 0..nombre {
                let mut tampon = vec![0u16; 1024];
                let n = interroger(hdrop, i, tampon.as_mut_ptr(), tampon.len() as u32) as usize;
                if n > 0 && n < tampon.len() {
                    chemins.push(String::from_utf16_lossy(&tampon[..n]));
                }
            }
        }
        if !position.is_null() {
            let position: unsafe extern "system" fn(*mut c_void, *mut Pt) -> i32 = transmute(position);
            let mut pt = Pt { x: 0, y: 0 };
            position(hdrop, &mut pt);
            point = (pt.x, pt.y);
        }
        if !finir.is_null() {
            let finir: unsafe extern "system" fn(*mut c_void) = transmute(finir);
            finir(hdrop);
        }
        (chemins, point)
    }
}

/// Petite boîte d'avertissement.
pub fn avertir(hwnd: *mut c_void, texte: &str) {
    unsafe {
        let t = texte_large(texte);
        let titre = texte_large("Orbite");
        MessageBoxW(hwnd, t.as_ptr(), titre.as_ptr(), 0x30 /* MB_OK | MB_ICONWARNING */);
    }
}

// ───────────────────────────── Diagnostic ─────────────────────────────

/// Ajoute une ligne à `%APPDATA%\Orbite\diagnostic.txt` (le fichier est vidé au-delà de 64 Ko).
pub fn journal(ligne: &str) {
    use std::io::Write;
    let Some(mut chemin) = crate::reglages::Reglages::chemin() else { return };
    let _ = std::fs::create_dir_all(&chemin);
    chemin.push("diagnostic.txt");
    if std::fs::metadata(&chemin).map(|m| m.len() > 64 * 1024).unwrap_or(false) {
        let _ = std::fs::remove_file(&chemin);
    }
    if let Ok(mut fichier) = std::fs::OpenOptions::new().create(true).append(true).open(&chemin) {
        let _ = writeln!(fichier, "{ligne}");
    }
}
