mod common;

use std::{net::SocketAddr, time::Duration};

use futures_util::StreamExt;
use remote_api::{build_router, AppState};
use tokio::net::TcpListener;
use tokio_tungstenite::{
    connect_async,
    tungstenite::{client::IntoClientRequest, Message},
};

use common::*;

async fn serve(state: &AppState) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = build_router(state.clone());
    tokio::spawn(async move {
        axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await.unwrap();
    });
    addr
}

fn request(addr: SocketAddr, cookie: Option<&str>, proxied: bool) -> tokio_tungstenite::tungstenite::handshake::client::Request {
    let mut r = format!("ws://{addr}/api/v1/audio/rx").into_client_request().unwrap();
    if let Some(c) = cookie {
        r.headers_mut().insert("Cookie", c.parse().unwrap());
    }
    if proxied {
        r.headers_mut().insert("X-Forwarded-For", "203.0.113.9".parse().unwrap());
    }
    r
}

#[tokio::test]
async fn senza_codice_si_rifiuta() {
    let s = state();
    let addr = serve(&s).await;
    let err = connect_async(request(addr, None, false)).await.unwrap_err();
    assert!(err.to_string().contains("401"), "errore: {err}");
    assert_eq!(s.rx_audio.listeners(), 0);
}

#[tokio::test]
async fn attraverso_un_proxy_si_rifiuta() {
    let s = state();
    let addr = serve(&s).await;
    let cookie = cookie_for(&s);
    let err = connect_async(request(addr, Some(&cookie), true)).await.unwrap_err();
    assert!(err.to_string().contains("403"), "errore: {err}");
}

#[tokio::test]
async fn arrivano_i_pacchetti_e_alla_chiusura_il_flusso_si_ferma() {
    let s = state();
    let addr = serve(&s).await;
    let cookie = cookie_for(&s);
    let (mut ws, _) = connect_async(request(addr, Some(&cookie), false)).await.unwrap();
    let hello = tokio::time::timeout(Duration::from_secs(2), ws.next()).await.unwrap().unwrap().unwrap();
    assert!(matches!(hello, Message::Text(ref t) if t.as_str().contains("8000")), "{hello:?}");
    assert_eq!(s.rx_audio.listeners(), 1);
    let block: Vec<f32> = (0..4_800).map(|i| (i as f32 * 0.13).sin() * 0.3).collect();
    s.rx_audio.feed(48_000, &block);
    let packet = tokio::time::timeout(Duration::from_secs(2), ws.next()).await.unwrap().unwrap().unwrap();
    assert!(matches!(packet, Message::Binary(ref b) if b.len() == remote_api::rx_audio::PACKET_SAMPLES * 2), "{packet:?}");

    // un terzo ascoltatore non entra
    let (_b, _) = connect_async(request(addr, Some(&cookie), false)).await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let err = connect_async(request(addr, Some(&cookie), false)).await.unwrap_err();
    assert!(err.to_string().contains("429"), "errore: {err}");

    drop(ws);
    drop(_b);
    for _ in 0..50 {
        if s.rx_audio.listeners() == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(s.rx_audio.listeners(), 0, "il posto torna libero");
}
