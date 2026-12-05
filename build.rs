// Intègre icone/orbite.ico à l'exécutable (icône dans l'Explorateur, la barre des tâches
// et la fenêtre). N'échoue jamais : sans outil de ressources, on compile sans icône.
fn main() {
    println!("cargo:rerun-if-changed=icone/orbite.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winres::WindowsResource::new();
        res.set_icon("icone/orbite.ico");
        // Manifeste : l'application déclare dès le démarrage qu'elle gère elle-même le zoom
        // d'affichage de Windows (125 %, 150 %…). Sans cela, Windows peut l'étirer ou, en mode
        // translucide, la laisser à la mauvaise échelle (page « dézoomée »).
        res.set_manifest(MANIFESTE);
        res.set("ProductName", "Orbite");
        res.set("FileDescription", "Orbite - hub de lancement");
        if let Err(e) = res.compile() {
            println!("cargo:warning=icone non integree : {e}");
        }
    }
}

const MANIFESTE: &str = r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2,PerMonitor</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>"#;
