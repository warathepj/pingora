use axum::{
    body::Body,
    extract::{Request, State},
    http::StatusCode,
    response::Response,
    routing::{any, get},
    Router,
};
use reqwest::Client;
use std::collections::HashSet;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use std::time::Duration;
use tokio::sync::Mutex;

#[derive(Clone)]
struct ProxyState {
    backends: Vec<String>,
    unhealthy: Arc<Mutex<HashSet<String>>>,
    counter: Arc<AtomicUsize>,
    client: Client,
}

impl ProxyState {
    async fn healthy_backends(&self) -> Vec<String> {
        let unhealthy = self.unhealthy.lock().await;
        self.backends
            .iter()
            .filter(|b| !unhealthy.contains(*b))
            .cloned()
            .collect()
    }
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
        unhealthy: Arc::new(Mutex::new(HashSet::new())),
        counter: Arc::new(AtomicUsize::new(0)),
        client,
    };

    // Passive Health Check: periodically probe each backend's /health
    // and remove nodes that fail from the rotation.
    let monitor_state = state.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            check_backends(&monitor_state).await;
        }
    });

    let app = Router::new()
        .route("/health", get(health))
        .route("/metrics", get(metrics))
        .route("/*path", any(proxy_handler))
        .with_state(state);

    let addr = "0.0.0.0:8081";
    println!("Edge Proxy (Reverse Proxy + LB) listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

async fn check_backends(state: &ProxyState) {
    let probe = Client::builder()
        .timeout(Duration::from_secs(1))
        .build()
        .unwrap();
    let mut unhealthy = state.unhealthy.lock().await;
    for base in &state.backends {
        if unhealthy.contains(base) {
            continue;
        }
        match probe.get(format!("{base}/health")).send().await {
            Ok(resp) if resp.status().is_success() => {}
            _ => {
                println!("backend {base} is unhealthy, excluding from pool");
                unhealthy.insert(base.clone());
            }
        }
    }
}

async fn proxy_handler(State(st): State<ProxyState>, req: Request) -> Response {
    let available = st.healthy_backends().await;
    if available.is_empty() {
        return Response::builder()
            .status(StatusCode::BAD_GATEWAY)
            .body(Body::from("All backends unavailable"))
            .unwrap();
    }
    let n = available.len();
    let start = st.counter.fetch_add(1, Ordering::Relaxed);

    let path_and_query = req
        .uri()
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or("/");

    // Failover: try backends starting from the round-robin position.
    for offset in 0..n {
        let base = &available[(start + offset) % n];
        let target_url = format!("{base}{path_and_query}");

        let method = req.method().clone();
        let mut builder = st.client.request(method, &target_url);

        if let Some(auth) = req.headers().get("x-gateway-verified") {
            builder = builder.header("x-gateway-verified", auth.clone());
        }
        // Forward client headers.
        if let Some(v) = req.headers().get("x-forwarded-for") {
            builder = builder.header("x-forwarded-for", v.clone());
        }
        if let Some(v) = req.headers().get("x-request-id") {
            builder = builder.header("x-request-id", v.clone());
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
    let unhealthy = st.unhealthy.lock().await;
    (
        StatusCode::OK,
        format!("backends={}\nunhealthy={}\n", st.backends.len(), unhealthy.len()),
    )
}
