mod common;

use axum::http::{Method, StatusCode};
use common::*;

const URI: &str = "/api/v1/pota/activation/export";

#[tokio::test]
async fn the_activation_export_is_only_from_this_pc() {
    let s = state();
    let cookie = cookie_for(&s);
    let resp = call(&router(&s), req(Method::POST, URI).cookie(&cookie).json("{\"park\":\"IT-0001\",\"start_ms\":1795860000000}")).await;
    status_is(&resp, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn the_activation_export_checks_park_range_and_folder() {
    let s = state();
    let cookie = cookie_for(&s);
    let bad_park = call(&router(&s), req(Method::POST, URI).cookie(&cookie).via_loopback().json("{\"park\":\"ITALIA\",\"start_ms\":1795860000000}")).await;
    status_is(&bad_park, StatusCode::BAD_REQUEST);
    let bad_range = call(&router(&s), req(Method::POST, URI).cookie(&cookie).via_loopback().json("{\"park\":\"IT-0001\",\"start_ms\":1795860000000,\"end_ms\":1}")).await;
    status_is(&bad_range, StatusCode::BAD_REQUEST);
    // log in memoria e nessuna cartella degli ADIF: non c'e' dove scrivere
    let no_folder = call(&router(&s), req(Method::POST, URI).cookie(&cookie).via_loopback().json("{\"park\":\"it-0001\",\"start_ms\":1795860000000}")).await;
    status_is(&no_folder, StatusCode::NOT_FOUND);
}
