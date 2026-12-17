// Ship exactly the compiled UI. Never expose the install directory over HTTP.
use std::{env, fs, path::PathBuf};
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var_os("CARGO_FEATURE_PORTABLE").is_none() {
        return;
    }
    let dist = PathBuf::from("../frontend/dist");
    println!("cargo:rerun-if-changed={}", dist.display());
    let mut pages = vec![PathBuf::from("index.html")];
    for entry in fs::read_dir(dist.join("assets")).expect("Run npm run build:frontend first") {
        pages.push(PathBuf::from("assets").join(entry.unwrap().file_name()));
    }
    pages.sort();
    let mut body = String::from("match path {\n");
    for page in pages {
        let mime = match page.extension().and_then(|s| s.to_str()) {
            Some("html") => "text/html; charset=utf-8",
            Some("css") => "text/css; charset=utf-8",
            Some("js") => "text/javascript; charset=utf-8",
            Some("woff2") => "font/woff2",
            Some("svg") => "image/svg+xml",
            Some("png") => "image/png",
            _ => continue,
        };
        let url = format!("/{}", page.to_str().unwrap().replace('\\', "/"));
        let file = dist
            .join(page)
            .canonicalize()
            .expect("Missing frontend asset");
        body.push_str(&format!(
            "{url:?} => Some(({mime:?}, &include_bytes!({file:?})[..])),\n"
        ));
    }
    body.push_str("_ => None,\n}");
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("pages.rs"),
        body,
    )
    .unwrap();
}
