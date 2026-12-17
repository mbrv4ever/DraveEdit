// DraveEdit 1.0 - website-bouwer zonder code (Dravenlock, Roger & Claudio).
// Rust + WebView2 (de browser-motor die al in Windows zit). De editor zelf is
// dezelfde HTML/JS als in 0.21 (src/editor.html); dit bestand doet het werk eromheen:
// openen, opslaan, exporteren, voorbeeld in de browser, instellingen.
#![windows_subsystem = "windows"]

use std::borrow::Cow;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rfd::{FileDialog, MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use serde_json::{json, Map, Value};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::windows::IconExtWindows;
use tao::window::{Icon, Window, WindowBuilder};
use wry::{WebContext, WebView, WebViewBuilder};

const APP: &str = "DraveEdit";
const VERSIE: &str = env!("CARGO_PKG_VERSION");
const DONATIE: &str = "https://paypal.me/roger076";
const MAIL: &str = "service@dravenlock.nl";
const EDITOR: &str = include_str!("editor.html");
const ICON_192: &[u8] = include_bytes!("../assets/icon-192.png");
const ICON_512: &[u8] = include_bytes!("../assets/icon-512.png");
const BG: &str = "#0e0e11";

const SW_JS: &str = "const CACHE = 'draveedit-v1';
const ASSETS = ['./', './index.html', './icons/icon-192.png', './icons/icon-512.png'];
self.addEventListener('install', e => {
  e.waitUntil(caches.open(CACHE).then(c => c.addAll(ASSETS)));
  self.skipWaiting();
});
self.addEventListener('activate', e => { e.waitUntil(self.clients.claim()); });
self.addEventListener('fetch', e => {
  e.respondWith(caches.match(e.request).then(r => r || fetch(e.request)));
});
";

enum Ev {
    Ipc(String),
}

struct Staat {
    cfg: Map<String, Value>,
    pad: Option<PathBuf>,
    vuil: bool,
    poort: Option<u16>,
    en: bool,
}

// ---------------------------------------------------------------- paden
fn app_map() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}
fn cfg_pad() -> PathBuf {
    app_map().join("draveedit_config.json")
}
fn log_fout(s: &str) {
    let p = app_map().join("cache");
    let _ = std::fs::create_dir_all(&p);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p.join("error.log")) {
        let _ = writeln!(f, "{}", s);
    }
}
fn dbg() -> bool { app_map().join("debug.txt").exists() }
fn lees_cfg() -> Map<String, Value> {
    std::fs::read_to_string(cfg_pad())
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}
fn bewaar_cfg(c: &Map<String, Value>) {
    if let Ok(s) = serde_json::to_string_pretty(&Value::Object(c.clone())) {
        let _ = std::fs::write(cfg_pad(), s);
    }
}

fn t<'a>(en: bool, nl: &'a str, eng: &'a str) -> &'a str {
    if en { eng } else { nl }
}

// ---------------------------------------------------------------- helpers
fn js(wv: &WebView, code: &str) {
    if let Err(e) = wv.evaluate_script(code) {
        log_fout(&format!("js: {e}"));
    }
}
fn toast(wv: &WebView, msg: &str) {
    js(wv, &format!("try{{DE.toast({})}}catch(_){{}}", Value::String(msg.to_string())));
}
fn open_extern(url: &str) {
    if url.starts_with("https://") || url.starts_with("http://") || url.starts_with("mailto:") {
        // via ShellExecute "open": opent de standaardbrowser (niet de Verkenner)
        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(h: isize, op: *const u16, file: *const u16, params: *const u16, dir: *const u16, show: i32) -> isize;
        }
        let w = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let (op, f) = (w("open"), w(url));
        unsafe {
            ShellExecuteW(0, op.as_ptr(), f.as_ptr(), std::ptr::null(), std::ptr::null(), 1);
        }
    }
}
fn melding(win: &Window, titel: &str, tekst: &str, niveau: MessageLevel) {
    let _ = MessageDialog::new()
        .set_parent(win)
        .set_level(niveau)
        .set_title(titel)
        .set_description(tekst)
        .set_buttons(MessageButtons::Ok)
        .show();
}
fn str_veld<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("")
}

fn titel(win: &Window, st: &Staat) {
    let naam = st
        .pad
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| t(st.en, "Naamloos", "Untitled").to_string());
    win.set_title(&format!("{APP} \u{2014} {naam}{}", if st.vuil { "*" } else { "" }));
}

// ---------------------------------------------------------------- PWA / site
fn manifest(naam: &str) -> String {
    let kort: String = naam.chars().take(12).collect();
    serde_json::to_string_pretty(&json!({
        "name": naam, "short_name": kort, "start_url": ".", "display": "standalone",
        "background_color": "#ffffff", "theme_color": BG,
        "icons": [
            {"src": "icons/icon-192.png", "sizes": "192x192", "type": "image/png"},
            {"src": "icons/icon-512.png", "sizes": "512x512", "type": "image/png", "purpose": "any maskable"}
        ]
    }))
    .unwrap_or_default()
}
fn met_pwa(doc: &str) -> String {
    let mut d = doc.to_string();
    let kop = format!("  <link rel=\"manifest\" href=\"manifest.json\">\n  <meta name=\"theme-color\" content=\"{BG}\">\n");
    if let Some(i) = d.find("</head>") {
        d.insert_str(i, &kop);
    }
    let reg = "<script>if(\"serviceWorker\" in navigator){window.addEventListener(\"load\",function(){navigator.serviceWorker.register(\"sw.js\");});}</script>\n";
    if let Some(i) = d.find("</body>") {
        d.insert_str(i, reg);
    }
    d
}
fn site_bestanden(naam: &str, parts: &str) -> Vec<(String, Vec<u8>)> {
    let v: Value = serde_json::from_str(parts).unwrap_or(Value::Null);
    let html = str_veld(&v, "html");
    let css = str_veld(&v, "css");
    vec![
        ("index.html".into(), met_pwa(html).into_bytes()),
        ("css/index_style.css".into(), css.as_bytes().to_vec()),
        ("manifest.json".into(), manifest(naam).into_bytes()),
        ("sw.js".into(), SW_JS.as_bytes().to_vec()),
        ("icons/icon-192.png".into(), ICON_192.to_vec()),
        ("icons/icon-512.png".into(), ICON_512.to_vec()),
    ]
}
fn schrijf_map(map: &Path, files: &[(String, Vec<u8>)]) -> std::io::Result<()> {
    for (rel, data) in files {
        let doel = map.join(rel.replace('/', "\\"));
        if let Some(p) = doel.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::write(doel, data)?;
    }
    Ok(())
}
fn schrijf_zip(pad: &Path, files: &[(String, Vec<u8>)]) -> Result<(), String> {
    let f = std::fs::File::create(pad).map_err(|e| e.to_string())?;
    let mut z = zip::ZipWriter::new(f);
    let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (rel, data) in files {
        z.start_file(rel.as_str(), opt).map_err(|e| e.to_string())?;
        z.write_all(data).map_err(|e| e.to_string())?;
    }
    z.finish().map_err(|e| e.to_string())?;
    Ok(())
}

// ---------------------------------------------------------------- voorbeeld-server
fn start_server(map: PathBuf) -> Option<u16> {
    let srv = tiny_http::Server::http("127.0.0.1:0").ok()?;
    let poort = srv.server_addr().to_ip().map(|a| a.port())?;
    std::thread::spawn(move || {
        for req in srv.incoming_requests() {
            let url = req.url().split('?').next().unwrap_or("/").to_string();
            let mut rel = url.trim_start_matches('/').to_string();
            if rel.is_empty() || rel.ends_with('/') {
                rel.push_str("index.html");
            }
            let rel = rel.replace("%20", " ");
            if rel.contains("..") {
                let _ = req.respond(tiny_http::Response::empty(403));
                continue;
            }
            let p = map.join(rel.replace('/', "\\"));
            match std::fs::read(&p) {
                Ok(data) => {
                    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                    let mime = match ext.as_str() {
                        "html" => "text/html; charset=utf-8",
                        "css" => "text/css; charset=utf-8",
                        "js" => "text/javascript; charset=utf-8",
                        "json" => "application/json",
                        "png" => "image/png",
                        "jpg" | "jpeg" => "image/jpeg",
                        "svg" => "image/svg+xml",
                        _ => "application/octet-stream",
                    };
                    let h = tiny_http::Header::from_bytes(&b"Content-Type"[..], mime.as_bytes()).unwrap();
                    let nc = tiny_http::Header::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]).unwrap();
                    let _ = req.respond(tiny_http::Response::from_data(data).with_header(h).with_header(nc));
                }
                Err(_) => {
                    let _ = req.respond(tiny_http::Response::empty(404));
                }
            }
        }
    });
    Some(poort)
}

// ---------------------------------------------------------------- opslaan
fn schrijf_project(win: &Window, wv: &WebView, st: &mut Staat, pad: PathBuf, html: &str) -> bool {
    match std::fs::write(&pad, html) {
        Ok(_) => {
            let naam = pad.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            st.pad = Some(pad);
            st.vuil = false;
            js(wv, "try{DE.clearDirty()}catch(_){}");
            titel(win, st);
            toast(wv, &format!("{}: {naam}", t(st.en, "Opgeslagen", "Saved")));
            true
        }
        Err(e) => {
            melding(win, t(st.en, "Kon niet opslaan", "Could not save"), &e.to_string(), MessageLevel::Error);
            false
        }
    }
}
fn opslaan_als(win: &Window, wv: &WebView, st: &mut Staat, html: &str) -> bool {
    let start = st
        .pad
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| t(st.en, "mijn-project.dehtml", "my-project.dehtml").to_string());
    let mut dlg = FileDialog::new()
        .set_parent(win)
        .set_title(t(st.en, "Project opslaan", "Save project"))
        .set_file_name(&start)
        .add_filter(t(st.en, "DraveEdit-project", "DraveEdit project"), &["dehtml"]);
    if let Some(d) = st.pad.as_ref().and_then(|p| p.parent()) {
        dlg = dlg.set_directory(d);
    }
    match dlg.save_file() {
        Some(mut p) => {
            if !p.to_string_lossy().to_lowercase().ends_with(".dehtml") {
                p = PathBuf::from(format!("{}.dehtml", p.to_string_lossy()));
            }
            schrijf_project(win, wv, st, p, html)
        }
        None => false,
    }
}
fn opslaan(win: &Window, wv: &WebView, st: &mut Staat, html: &str) -> bool {
    match st.pad.clone() {
        Some(p) => schrijf_project(win, wv, st, p, html),
        None => opslaan_als(win, wv, st, html),
    }
}
/// Vraagt bij niet-opgeslagen werk: opslaan / niet opslaan / annuleren. true = doorgaan.
fn mag_door(win: &Window, wv: &WebView, st: &mut Staat, html: &str) -> bool {
    if !st.vuil {
        return true;
    }
    let ja = t(st.en, "Opslaan", "Save").to_string();
    let nee = t(st.en, "Niet opslaan", "Don't save").to_string();
    let terug = t(st.en, "Annuleren", "Cancel").to_string();
    let r = MessageDialog::new()
        .set_parent(win)
        .set_level(MessageLevel::Warning)
        .set_title(t(st.en, "Niet-opgeslagen wijzigingen", "Unsaved changes"))
        .set_description(t(st.en, "Wil je de wijzigingen opslaan?", "Do you want to save your changes?"))
        .set_buttons(MessageButtons::YesNoCancelCustom(ja.clone(), nee.clone(), terug))
        .show();
    match r {
        MessageDialogResult::Custom(k) if k == ja => opslaan(win, wv, st, html),
        MessageDialogResult::Yes => opslaan(win, wv, st, html),
        MessageDialogResult::Custom(k) if k == nee => true,
        MessageDialogResult::No => true,
        _ => false,
    }
}

// ---------------------------------------------------------------- berichten van de editor
fn verwerk(win: &Window, wv: &WebView, st: &mut Staat, ruw: &str, cf: &mut ControlFlow) {
    let v: Value = match serde_json::from_str(ruw) {
        Ok(v) => v,
        Err(_) => return,
    };
    let en = st.en;
    match str_veld(&v, "cmd") {
        "ready" => titel(win, st),
        "dirty" => {
            st.vuil = v.get("d").and_then(|x| x.as_bool()).unwrap_or(false);
            titel(win, st);
        }
        "cfg" => {
            let k = str_veld(&v, "key").to_string();
            if !k.is_empty() {
                st.cfg.insert(k.clone(), v.get("value").cloned().unwrap_or(Value::Null));
                bewaar_cfg(&st.cfg);
                if k == "lang" {
                    let l = str_veld(&v, "value");
                    st.en = if l == "en" { true } else if l == "nl" { false } else { !systeem_nl() };
                    titel(win, st);
                }
            }
        }
        "zoom" => {
            let f = v.get("f").and_then(|x| x.as_f64()).unwrap_or(1.0).clamp(0.8, 2.2);
            let _ = wv.zoom(f);
            st.cfg.insert("zoom".into(), json!(f));
            bewaar_cfg(&st.cfg);
        }
        "new" => {
            if mag_door(win, wv, st, str_veld(&v, "html")) {
                st.pad = None;
                st.vuil = false;
                js(wv, "DE.newDoc()");
                titel(win, st);
            }
        }
        "template" => {
            if mag_door(win, wv, st, str_veld(&v, "html")) {
                st.pad = None;
                js(wv, &format!("DE.loadTemplate({})", Value::String(str_veld(&v, "key").into())));
                titel(win, st);
            }
        }
        "open" => {
            if !mag_door(win, wv, st, str_veld(&v, "html")) {
                return;
            }
            let mut dlg = FileDialog::new()
                .set_parent(win)
                .set_title(t(en, "Project openen", "Open project"))
                .add_filter(t(en, "DraveEdit-project", "DraveEdit project"), &["dehtml", "html", "htm"])
                .add_filter(t(en, "Alle bestanden", "All files"), &["*"]);
            if let Some(d) = st.pad.as_ref().and_then(|p| p.parent()) {
                dlg = dlg.set_directory(d);
            }
            if let Some(p) = dlg.pick_file() {
                match std::fs::read(&p) {
                    Ok(b) => {
                        let tekst = String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string();
                        js(wv, &format!("DE.loadProjectHTML({})", Value::String(tekst)));
                        st.pad = Some(p);
                        st.vuil = false;
                        titel(win, st);
                    }
                    Err(e) => melding(win, t(en, "Kon niet openen", "Could not open"), &e.to_string(), MessageLevel::Error),
                }
            }
        }
        "save" => {
            opslaan(win, wv, st, str_veld(&v, "html"));
        }
        "saveas" => {
            opslaan_als(win, wv, st, str_veld(&v, "html"));
        }
        "export_html" => {
            if let Some(mut p) = FileDialog::new()
                .set_parent(win)
                .set_title(t(en, "Exporteer als 1 HTML-bestand", "Export as a single HTML file"))
                .set_file_name("index.html")
                .add_filter("HTML", &["html"])
                .save_file()
            {
                if !p.to_string_lossy().to_lowercase().ends_with(".html") {
                    p = PathBuf::from(format!("{}.html", p.to_string_lossy()));
                }
                match std::fs::write(&p, str_veld(&v, "doc")) {
                    Ok(_) => toast(wv, t(en, "HTML-bestand geexporteerd", "HTML file exported")),
                    Err(e) => melding(win, t(en, "Kon niet exporteren", "Could not export"), &e.to_string(), MessageLevel::Error),
                }
            }
        }
        "export_zip" => {
            if let Some(mut p) = FileDialog::new()
                .set_parent(win)
                .set_title(t(en, "Exporteer website-zip (HTML + CSS + PWA)", "Export website zip (HTML + CSS + PWA)"))
                .set_file_name(t(en, "mijn-website.zip", "my-website.zip"))
                .add_filter("Zip", &["zip"])
                .save_file()
            {
                if !p.to_string_lossy().to_lowercase().ends_with(".zip") {
                    p = PathBuf::from(format!("{}.zip", p.to_string_lossy()));
                }
                let naam = p.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Mijn website".into());
                match schrijf_zip(&p, &site_bestanden(&naam, str_veld(&v, "parts"))) {
                    Ok(_) => melding(
                        win,
                        t(en, "Website-zip klaar", "Website zip ready"),
                        &format!(
                            "{}\n{}\n\n{}",
                            t(en, "Opgeslagen:", "Saved:"),
                            p.display(),
                            t(en,
                              "Alles zit erin: index.html, css/index_style.css, manifest.json, sw.js en icons/.\nPak uit op een HTTPS-adres (of localhost) om als PWA te kunnen installeren.",
                              "Everything is inside: index.html, css/index_style.css, manifest.json, sw.js and icons/.\nUnpack it on an HTTPS address (or localhost) to install it as a PWA.")
                        ),
                        MessageLevel::Info,
                    ),
                    Err(e) => melding(win, t(en, "Kon zip niet maken", "Could not create zip"), &e, MessageLevel::Error),
                }
            }
        }
        "export_folder" => {
            if let Some(map) = FileDialog::new()
                .set_parent(win)
                .set_title(t(en, "Kies een (lege) map voor de website", "Choose an (empty) folder for the website"))
                .pick_folder()
            {
                let naam = map.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Mijn website".into());
                match schrijf_map(&map, &site_bestanden(&naam, str_veld(&v, "parts"))) {
                    Ok(_) => melding(
                        win,
                        t(en, "Website geexporteerd", "Website exported"),
                        &format!(
                            "{}\n{}\n\n{}",
                            t(en, "Klaar in:", "Done in:"),
                            map.display(),
                            t(en,
                              "Alles zit erin (HTML + CSS + PWA). Zet de map op een HTTPS-adres (of localhost) om als PWA te installeren.",
                              "Everything is inside (HTML + CSS + PWA). Put the folder on an HTTPS address (or localhost) to install it as a PWA.")
                        ),
                        MessageLevel::Info,
                    ),
                    Err(e) => melding(win, t(en, "Kon niet exporteren", "Could not export"), &e.to_string(), MessageLevel::Error),
                }
            }
        }
        "preview" => {
            let map = app_map().join("cache").join("voorbeeld");
            let _ = std::fs::remove_dir_all(&map);
            if let Err(e) = schrijf_map(&map, &site_bestanden("Voorbeeld", str_veld(&v, "parts"))) {
                melding(win, t(en, "Kon voorbeeld niet openen", "Could not open preview"), &e.to_string(), MessageLevel::Error);
                return;
            }
            if st.poort.is_none() {
                st.poort = start_server(map.clone());
            }
            match st.poort {
                Some(p) => {
                    let nu = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    open_extern(&format!("http://127.0.0.1:{p}/index.html?t={nu}"));
                }
                None => melding(win, t(en, "Kon voorbeeld niet openen", "Could not open preview"), "server", MessageLevel::Error),
            }
        }
        "open_url" => open_extern(str_veld(&v, "url")),
        "about" => {
            let tekst = format!(
                "{APP} v{VERSIE}\n\n{}\n\nDravenlock - Roger & Claudio\n{MAIL}\n{DONATIE}",
                t(en, "Website-bouwer zonder code, met live voorbeeld en PWA-export.\nNu in Rust: klein en snel.",
                  "Website builder without code, with live preview and PWA export.\nNow in Rust: small and fast.")
            );
            melding(win, t(en, "Over", "About"), &tekst, MessageLevel::Info);
        }
        "update" => {
            let auto = st.cfg.get("update_auto").and_then(|x| x.as_bool()).unwrap_or(true);
            match str_veld(&v, "state") {
                "new" => {
                    let nieuw = str_veld(&v, "version");
                    let link = str_veld(&v, "link").to_string();
                    let dl = t(en, "Downloaden", "Download").to_string();
                    let later = t(en, "Later", "Later").to_string();
                    let nooit = t(en, "Niet meer vragen", "Don't ask again").to_string();
                    let r = MessageDialog::new()
                        .set_parent(win)
                        .set_level(MessageLevel::Info)
                        .set_title(&format!("{} {APP}", t(en, "Nieuwe versie van", "New version of")))
                        .set_description(&if en {
                            format!("There is a new version of {APP}!\n\nYou have version {VERSIE}.\nNew: version {nieuw}.\n\nDo you want to download the new version?")
                        } else {
                            format!("Er is een nieuwe versie van {APP}!\n\nJij hebt versie {VERSIE}.\nNieuw: versie {nieuw}.\n\nWil je de nieuwe versie downloaden?")
                        })
                        .set_buttons(MessageButtons::YesNoCancelCustom(dl.clone(), later, nooit.clone()))
                        .show();
                    match r {
                        MessageDialogResult::Custom(k) if k == dl => open_extern(&link),
                        MessageDialogResult::Yes => open_extern(&link),
                        MessageDialogResult::Custom(k) if k == nooit => {
                            st.cfg.insert("update_auto".into(), json!(false));
                            bewaar_cfg(&st.cfg);
                            js(wv, "try{__deApp.setCfg('update_auto',false)}catch(_){}");
                        }
                        _ => {}
                    }
                }
                "current" => {
                    let ok = "OK".to_string();
                    let wissel = if auto {
                        t(en, "Automatisch controleren uitzetten", "Turn off automatic checks")
                    } else {
                        t(en, "Automatisch controleren aanzetten", "Turn on automatic checks")
                    }
                    .to_string();
                    let r = MessageDialog::new()
                        .set_parent(win)
                        .set_level(MessageLevel::Info)
                        .set_title("Updates")
                        .set_description(&if en {
                            format!("{APP} is up to date: you have the newest version ({VERSIE}).\nAutomatic checking at startup is {}.", if auto { "on" } else { "off" })
                        } else {
                            format!("{APP} is helemaal bij: je hebt de nieuwste versie ({VERSIE}).\nAutomatisch controleren bij het opstarten staat {}.", if auto { "aan" } else { "uit" })
                        })
                        .set_buttons(MessageButtons::OkCancelCustom(ok, wissel.clone()))
                        .show();
                    let wil_wissel = match r {
                        MessageDialogResult::Custom(ref k) => *k == wissel,
                        MessageDialogResult::Cancel => true,
                        _ => false,
                    };
                    if wil_wissel {
                        st.cfg.insert("update_auto".into(), json!(!auto));
                        bewaar_cfg(&st.cfg);
                        js(wv, &format!("try{{__deApp.setCfg('update_auto',{})}}catch(_){{}}", !auto));
                    }
                }
                _ => melding(win, "Updates", t(en, "Kon niet controleren op updates.\nIs er internet?", "Could not check for updates.\nIs there internet?"), MessageLevel::Info),
            }
        }
        "quit" => {
            if mag_door(win, wv, st, str_veld(&v, "html")) {
                *cf = ControlFlow::Exit;
            }
        }
        _ => {}
    }
}

fn systeem_nl() -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultLocaleName(buf: *mut u16, len: i32) -> i32;
    }
    let mut buf = [0u16; 85];
    let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    if n <= 1 {
        return true;
    }
    String::from_utf16_lossy(&buf[..(n as usize - 1)]).to_lowercase().starts_with("nl")
}

fn main() {
    std::panic::set_hook(Box::new(|info| log_fout(&format!("paniek: {info}"))));

    let mut cfg = lees_cfg();
    let l = cfg.get("lang").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let en = if l == "en" { true } else if l == "nl" { false } else { !systeem_nl() };
    let zoom = cfg.get("zoom").and_then(|x| x.as_f64()).unwrap_or(1.0).clamp(0.8, 2.2);
    cfg.insert("version".into(), json!(VERSIE));
    let init = format!("window.__deCfg = {};", Value::Object(cfg.clone()));
    cfg.remove("version");

    let ev = EventLoopBuilder::<Ev>::with_user_event().build();
    let proxy: EventLoopProxy<Ev> = ev.create_proxy();

    let mut wb = WindowBuilder::new()
        .with_title(APP)
        .with_inner_size(tao::dpi::LogicalSize::new(1280.0, 860.0));
    if let Ok(icon) = Icon::from_resource(1, None) {
        wb = wb.with_window_icon(Some(icon));
    }
    let win = match wb.build(&ev) {
        Ok(w) => w,
        Err(e) => {
            log_fout(&format!("venster: {e}"));
            return;
        }
    };

    let data = app_map().join("cache").join("webview");
    let _ = std::fs::create_dir_all(&data);
    let mut ctx = WebContext::new(Some(data));
    let p2 = proxy.clone();
    let wv = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_initialization_script(&init)
        .with_custom_protocol("draveedit".into(), |_id, req| {
            if dbg() { log_fout(&format!("proto {}", req.uri())); }
            let pad = req.uri().path().to_string();
            if pad == "/" || pad.is_empty() || pad == "/index.html" {
                wry::http::Response::builder()
                    .header("Content-Type", "text/html; charset=utf-8")
                    .body(Cow::Borrowed(EDITOR.as_bytes()))
                    .unwrap()
            } else {
                wry::http::Response::builder().status(404).body(Cow::Borrowed(&b""[..])).unwrap()
            }
        })
        .with_url("http://draveedit.localhost/")
        .with_ipc_handler(move |req| {
            if dbg() { log_fout(&format!("ipc {}", req.body().chars().take(80).collect::<String>())); }
            let _ = p2.send_event(Ev::Ipc(req.body().clone()));
        })
        .with_navigation_handler(|url| {
            if dbg() { log_fout(&format!("nav {url}")); }
            if url.starts_with("http://draveedit.localhost") || url.starts_with("draveedit:") || url.starts_with("about:") || url.starts_with("data:") {
                true
            } else {
                open_extern(&url);
                false
            }
        })
        .with_new_window_req_handler(|url, _features| {
            open_extern(&url);
            wry::NewWindowResponse::Deny
        })
        .with_devtools(false)
        .build(&win);
    let wv = match wv {
        Ok(w) => w,
        Err(e) => {
            log_fout(&format!("webview: {e}"));
            melding(
                &win,
                APP,
                &format!("{}\n\n{e}", t(en,
                    "De browser-motor van Windows (WebView2) kon niet starten. Installeer 'Microsoft Edge WebView2 Runtime' via microsoft.com en probeer opnieuw.",
                    "The Windows browser engine (WebView2) could not start. Install 'Microsoft Edge WebView2 Runtime' from microsoft.com and try again.")),
                MessageLevel::Error,
            );
            return;
        }
    };
    let _ = wv.zoom(zoom);

    let st = Arc::new(Mutex::new(Staat { cfg, pad: None, vuil: false, poort: None, en }));
    ev.run(move |event, _, cf| {
        *cf = ControlFlow::Wait;
        let _ = &ctx;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                let vuil = st.lock().map(|s| s.vuil).unwrap_or(false);
                if vuil {
                    js(&wv, "try{__deApp.quit()}catch(_){window.ipc.postMessage('{\"cmd\":\"quit\",\"html\":\"\"}')}");
                } else {
                    *cf = ControlFlow::Exit;
                }
            }
            Event::UserEvent(Ev::Ipc(s)) => {
                if let Ok(mut g) = st.lock() {
                    verwerk(&win, &wv, &mut g, &s, cf);
                }
            }
            _ => {}
        }
    });
}
