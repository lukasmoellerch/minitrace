use std::env;
use std::path::Path;
use std::process::Command;

fn main() {
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").unwrap();
    let frontend_dir = Path::new(&manifest_dir).join("../frontend");
    let dist_dir = frontend_dir.join("dist");

    // Tell Cargo to rerun if frontend source files change
    println!("cargo:rerun-if-changed=../frontend/src");
    println!("cargo:rerun-if-changed=../frontend/index.html");
    println!("cargo:rerun-if-changed=../frontend/styles.css");
    println!("cargo:rerun-if-changed=../frontend/Cargo.toml");

    // Skip frontend build if dist already exists and SKIP_FRONTEND_BUILD is set
    if dist_dir.exists() && env::var("SKIP_FRONTEND_BUILD").is_ok() {
        println!("cargo:warning=Skipping frontend build (SKIP_FRONTEND_BUILD is set)");
        return;
    }

    // Check if trunk is installed
    let trunk_check = Command::new("trunk").arg("--version").output();
    if trunk_check.is_err() || !trunk_check.unwrap().status.success() {
        panic!(
            "\n\
            ========================================\n\
            ERROR: trunk is not installed!\n\
            \n\
            Install it with: cargo install trunk\n\
            ========================================\n"
        );
    }

    // Check if wasm32-unknown-unknown target is installed
    let rustup_check = Command::new("rustup")
        .args(["target", "list", "--installed"])
        .output();

    if let Ok(output) = rustup_check {
        let installed = String::from_utf8_lossy(&output.stdout);
        if !installed.contains("wasm32-unknown-unknown") {
            panic!(
                "\n\
                ========================================\n\
                ERROR: wasm32-unknown-unknown target is not installed!\n\
                \n\
                Install it with: rustup target add wasm32-unknown-unknown\n\
                ========================================\n"
            );
        }
    }

    // Build the frontend with trunk
    println!("cargo:warning=Building frontend with trunk...");

    let status = Command::new("trunk")
        .args(["build", "--release"])
        .current_dir(&frontend_dir)
        // Clear NO_COLOR as trunk mishandles NO_COLOR=1 (expects true/false)
        .env_remove("NO_COLOR")
        .status()
        .expect("Failed to run trunk build");

    if !status.success() {
        panic!(
            "\n\
            ========================================\n\
            ERROR: Frontend build failed!\n\
            \n\
            Check the output above for details.\n\
            ========================================\n"
        );
    }

    println!("cargo:warning=Frontend build complete!");
}
