use axum::{
    body::Body,
    extract::{Request, State},
    http::StatusCode,
    response::Response,
    routing::{any, get},
    Router,
};
use reqwest::Client;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use std::time::Duration;

#[derive(Clone)]
struct ProxyState {
    backends: Vec<String>,
    counter: Arc<AtomicUsize>,
    client: Client,
}

#[tokio::main]
async fn main() {
    let backends = vec![
        "http://127.0.0.1:3001".to_string(),
        "http://127.0.0.1:3002".to_string(),
    ];

    let client = Client::builder()
        .timeout(Duration::from_secs(3))
        .build()
        .unwrap();

    let state = ProxyState {
        backends,
        counter: Arc::new(AtomicUsize::new(0)),
        client,
    };

    let app = Router::new()
        .route("/health", get(health))
        .route("/metrics", get(metrics))
        .route("/*path", any(proxy_handler))
        .with_state(state);

    let addr = "127.0.0.1:8081";
    println!("Edge Proxy (Reverse Proxy + LB) listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

async fn proxy_handler(State(st): State<ProxyState>, req: Request) -> Response {
    let n = st.backends.len();
    let start = st.counter.fetch_add(1, Ordering::Relaxed);

    let path_and_query = req
        .uri()
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or("/");

    // ลองสลับ Backend สูงสุด n รอบ (Failover เบื้องต้น)
    for offset in 0..n {
        let base = &st.backends[(start + offset) % n];
        let target_url = format!("{base}{path_and_query}");

        let method = req.method().clone();
        let mut builder = st.client.request(method, &target_url);

        if let Some(auth) = req.headers().get("x-gateway-verified") {
            builder = builder.header("x-gateway-verified", auth.clone());
        }

        match builder.send().await {
            Ok(resp) if resp.status().is_server_error() => continue,
            Ok(resp) => {
                let status = resp.status();
                let bytes = resp.bytes().await.unwrap_or_default();
                return Response::builder()
                    .status(status)
                    .header("x-proxied-by", base.as_str())
                    .body(Body::from(bytes))
                    .unwrap();
            }
            Err(_) => continue,
        }
    }

    Response::builder()
        .status(StatusCode::BAD_GATEWAY)
        .body(Body::from("All backends unavailable"))
        .unwrap()
}

async fn health() -> StatusCode {
    StatusCode::OK
}

async fn metrics(State(st): State<ProxyState>) -> (StatusCode, String) {
    (StatusCode::OK, format!("backends={}\n", st.backends.len()))
}
