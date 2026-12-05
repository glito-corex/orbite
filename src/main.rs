#![windows_subsystem = "windows"]

mod apps;
mod dessin;
mod fenetre;
mod fond;
mod hotbar;
mod icones;
mod natif;
mod page_reglages;
mod reglages;
mod sauvegarde;
mod scene;
mod tampon;

fn main() {
    fenetre::lancer();
}
