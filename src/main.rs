mod assets;
mod engine;
mod handlers;
mod models;
mod parser;
mod state;

use std::env;
use std::net::SocketAddr;

use crate::handlers::build_router;
use crate::state::SessionStore;

#[tokio::main]
async fn main() {
    let host = env::var("HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    let port: u16 = env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(3000);

    let addr: SocketAddr = format!("{host}:{port}")
        .parse()
        .expect("HOST:PORT debe formar una dirección válida");

    let app = build_router(SessionStore::new());
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("No se pudo abrir el puerto especificado");

    println!("Language Games listo en http://{addr}");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("Error en el servidor HTTP");
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    println!("\nCerrando servidor...");
}
