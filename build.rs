fn main() {
    println!("cargo:rerun-if-changed=ressources/icone.ico");
    // Dépôt où chercher les mises à jour : GitHub le donne pendant sa compilation, sinon celui du projet.
    println!("cargo:rerun-if-env-changed=GITHUB_REPOSITORY");
    println!("cargo:rustc-env=DEPOT_GITHUB={}", std::env::var("GITHUB_REPOSITORY").unwrap_or_else(|_| "stevSTANY/Gipdada-Router".into()));
    let mut r = winresource::WindowsResource::new();
    r.set_icon("ressources/icone.ico").set("ProductName", "Gipdada-Router").set("FileDescription", "Gipdada-Router");
    // Sans le SDK Windows, l'exe est simplement construit sans icône.
    if let Err(e) = r.compile() { println!("cargo:warning=icône non intégrée : {e}"); }
}
