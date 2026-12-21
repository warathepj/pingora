use axum::{
    body::Body,
    extract::{Request, State},
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::{any, get},
    Router,
};
use reqwest::Client;
use std::{
    collections::HashMap,
    sync::Arc,
    time::Instant,
};
use tokio::sync::Mutex;

struct Bucket {
    tokens: f64,
    last_refill: Instant,
}

#[derive(Clone)]
struct GatewayState {
    upstream: String,
    client: Client,
    buckets: Arc<Mutex<HashMap<String, Bucket>>>,
    capacity: f64,
    refill_per_sec: f64,
}

#[tokio::main]
async fn main() {
    let state = GatewayState {
        upstream: "http://127.0.0.1:8081".into(),
        client: Client::new(),
        buckets: Arc::new(Mutex::new(HashMap::new())),
        capacity: 5.0,        // ยิง burst ได้ 5 ครั้ง
        refill_per_sec: 1.0,  // เติม 1 token/วินาที
    };

    let app = Router::new()
        .route("/api/*path", any(gateway_handler))
        .route("/health", get(health))
        .route("/metrics", get(metrics))
        .with_state(state);

    let addr = "127.0.0.1:8080";
    println!("API Gateway listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

async fn gateway_handler(State(st): State<GatewayState>, req: Request) -> Response {
    // 1) Authentication (ตัวอย่าง Lab)
    let client_id = match extract_client_id(req.headers()) {
        Some(id) => id,
        None => {
            return Response::builder()
                .status(StatusCode::UNAUTHORIZED)
                .body(Body::from("Missing or invalid Bearer token"))
                .unwrap();
        }
    };

    // 2) Rate Limiting (Token Bucket)
    if !allow_request(&st, &client_id).await {
        return Response::builder()
            .status(StatusCode::TOO_MANY_REQUESTS)
            .header("retry-after", "1")
            .body(Body::from("Rate limit exceeded"))
            .unwrap();
    }

    // 3) Route translation: /api/orders -> /orders
    let raw_path = req.uri().path();
    let forward_path = raw_path.strip_prefix("/api").unwrap_or(raw_path);
    let target = format!("{}{}", st.upstream, forward_path);

    match st
        .client
        .get(&target)
        .header("x-gateway-verified", client_id)
        .send()
        .await
    {
        Ok(resp) => {
            let status = resp.status();
            let bytes = resp.bytes().await.unwrap_or_default();
            Response::builder()
                .status(status)
                .body(Body::from(bytes))
                .unwrap()
        }
        Err(_) => Response::builder()
            .status(StatusCode::GATEWAY_TIMEOUT)
            .body(Body::from("Upstream timeout"))
            .unwrap(),
    }
}

fn extract_client_id(headers: &HeaderMap) -> Option<String> {
    let auth = headers.get("authorization")?.to_str().ok()?;
    let token = auth.strip_prefix("Bearer ")?.trim();
    match token {
        "secret-client-a" => Some("client-a".into()),
        "secret-client-b" => Some("client-b".into()),
        _ => None,
    }
}

async fn allow_request(st: &GatewayState, client_id: &str) -> bool {
    let mut map = st.buckets.lock().await;
    let now = Instant::now();
    let bucket = map.entry(client_id.to_string()).or_insert(Bucket {
        tokens: st.capacity,
        last_refill: now,
    });

    let elapsed = now.duration_since(bucket.last_refill).as_secs_f64();
    bucket.tokens = (bucket.tokens + elapsed * st.refill_per_sec).min(st.capacity);
    bucket.last_refill = now;

    if bucket.tokens >= 1.0 {
        bucket.tokens -= 1.0;
        true
    } else {
        false
    }
}

async fn health() -> StatusCode {
    StatusCode::OK
}

async fn metrics(State(st): State<GatewayState>) -> (StatusCode, String) {
    let map = st.buckets.lock().await;
    (StatusCode::OK, format!("clients={}\n", map.len()))
}
