mod common;

use std::sync::{Arc, Mutex};

use axum::http::{Method, StatusCode};
use common::*;
use mode_sstv::{
    RgbImage,
    store::{EntryExtra, ImageStore},
};
use remote_api::AppState;

/// Una foto con rumore (disegno e valori fissi): pulita cambia, originale no.
fn noisy() -> RgbImage {
    let (w, h) = (64u32, 48u32);
    let mut data = Vec::with_capacity((w * h * 3) as usize);
    let mut seed = 12_345u32;
    for y in 0..h {
        for x in 0..w {
            for c in 0..3u32 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let base = if (x / 16 + y / 16) % 2 == 0 { 60 + c * 40 } else { 190 - c * 30 };
                data.push((base + (seed >> 28)) as u8);
            }
        }
    }
    RgbImage { width: w, height: h, data }
}

fn setup(tag: &str, dialog: remote_api::SaveFileDialog) -> (AppState, String, std::path::PathBuf) {
    let root = std::env::temp_dir().join(format!("aurora-sstv-save-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    let history = root.join("storia");
    std::fs::create_dir_all(&history).unwrap();
    std::fs::write(root.join("sstv.json"), serde_json::json!({ "folder": history.display().to_string() }).to_string()).unwrap();
    let entry = ImageStore::open(&history).add("rx", "scottie2", &noisy(), EntryExtra { complete: true, ..EntryExtra::default() }).unwrap();
    let s = state().with_sstv(Arc::new(mode_sstv::SstvService::open(&root))).with_save_dialog_if(Some(dialog));
    (s, entry.id, root)
}

async fn post(s: &AppState, uri: &str, body: &str, local: bool) -> axum::response::Response {
    let cookie = cookie_for(s);
    let mut r = req(Method::POST, uri).cookie(&cookie).json(body);
    if local {
        r = r.via_loopback();
    }
    call(&router(s), r).await
}

#[tokio::test]
async fn salvando_la_pulita_si_scrive_l_immagine_filtrata_con_i_parametri_scelti_e_non_l_originale() {
    let out_dir = std::env::temp_dir().join(format!("aurora-sstv-save-out-{}", std::process::id()));
    std::fs::remove_dir_all(&out_dir).ok();
    std::fs::create_dir_all(&out_dir).unwrap();
    let seen = Arc::new(Mutex::new(String::new()));
    let (out, seen2) = (out_dir.clone(), Arc::clone(&seen));
    let (s, id, root) = setup(
        "pulita",
        Arc::new(move |name: &str| {
            *seen2.lock().unwrap() = name.to_string();
            Some(out.join(name))
        }),
    );
    let svc = s.sstv.clone().unwrap();
    let original = svc.image_png(&id).unwrap();

    let resp = post(&s, &format!("/api/v1/sstv/images/{id}/save"), r#"{"clean":true,"order":2,"smooth":0.7}"#, true).await;
    status_is(&resp, StatusCode::OK);
    let v = body_json(resp).await;
    assert_eq!(v["cancelled"], false);
    let name = seen.lock().unwrap().clone();
    assert!(name.ends_with("-pulita.png"), "{name}");
    let written = std::fs::read(v["path"].as_str().unwrap()).unwrap();
    assert_eq!(written, svc.image_clean_png(&id, 2, 0.7).unwrap(), "il file e' l'immagine pulita con ordine 2 e levigatezza 0,7");
    assert_ne!(written, original, "non e' l'originale");
    // quella che si vede e quella che si salva sono gli stessi byte
    let shown = call(&router(&s), req(Method::GET, &format!("/api/v1/sstv/images/{id}/clean?order=2&smooth=0.7")).cookie(&cookie_for(&s))).await;
    assert_eq!(axum::body::to_bytes(shown.into_body(), 1 << 24).await.unwrap().to_vec(), written);

    // senza «clean» si salva l'originale, col nome del file
    let v = body_json(post(&s, &format!("/api/v1/sstv/images/{id}/save"), "{}", true).await).await;
    assert_eq!(std::fs::read(v["path"].as_str().unwrap()).unwrap(), original);
    assert!(!seen.lock().unwrap().contains("-pulita"));
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&out_dir);
}

#[tokio::test]
async fn il_salvataggio_si_puo_annullare_ed_e_solo_dal_pc() {
    let (s, id, root) = setup("annulla", Arc::new(|_: &str| None));
    let uri = format!("/api/v1/sstv/images/{id}/save");
    let v = body_json(post(&s, &uri, r#"{"clean":true}"#, true).await).await;
    assert_eq!((v["ok"].as_bool(), v["cancelled"].as_bool()), (Some(true), Some(true)));
    status_is(&post(&s, &uri, r#"{"clean":true}"#, false).await, StatusCode::FORBIDDEN);
    status_is(&post(&s, "/api/v1/sstv/images/nonc-e/save", "{}", true).await, StatusCode::NOT_FOUND);
    let _ = std::fs::remove_dir_all(&root);
}
