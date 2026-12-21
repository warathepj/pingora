บทเรียนและแล็บโค้ดนี้ถูกออกแบบมาให้คุณ **เห็นภาพจริงผ่านการลงมือสร้าง** ด้วย Rust โดยแยกเป็น 3 ส่วนหลัก: ความเข้าใจเชิงสถาปัตยกรรม, Checklist การสร้างระบบ และโค้ดจำลองที่รันทดสอบได้จริง

---

## 1. Gateway คืออะไร และต่างจาก Reverse Proxy / Load Balancer อย่างไร

ในระบบเครือข่าย **Gateway** คือจุดเชื่อมต่อหรือจุดกั้นกลาง (Boundary) ที่รับทราฟฟิกจากฝั่งหนึ่งแล้วส่งต่อไปยังอีกฝั่งหนึ่ง อาจทำงานที่ระดับ Transport (L4) หรือ Application (L7) คำว่า Gateway มักถูกใช้เป็นคำรวม แต่ในงานจริงเรามักแยกบทบาทให้ชัดดังนี้:

| มุมมอง | Reverse Proxy | Load Balancer | API Gateway |
| --- | --- | --- | --- |
| **หน้าที่หลัก** | รับคำขอแทน Backend Server ซ่อนโครงสร้างภายใน | กระจายโหลดไปยังหลาย Instance ให้สมดุลและทนทาน | เป็นประตูหน้าสำหรับ API จัดการ Rule ระดับ Business/Protocol |
| **Layer ที่เด่น** | L7 (HTTP/HTTPS) | L4 (TCP/UDP) และ L7 | L7 (HTTP/gRPC/GraphQL) |
| **Auth / JWT** | มักทำแค่ TLS termination / Basic auth | แทบไม่ทำ (ยกเว้นบางฟีเจอร์ edge) | ทำเป็นหลัก (Verify JWT, API Key, Scope) |
| **Rate Limiting / Quota** | ทำได้ระดับ IP/Connection | ทำได้ระดับ Connection/Burst | ทำละเอียดตาม User, Tier, Route, Plan |
| **Routing** | ตาม Host / Path พื้นฐาน | ตาม Pool / Health | ตาม Version, Header, Consumer, Aggregation |
| **Observability** | Access log, latency | Health check, active connections | Audit log, tracing, billing/metering |

### จัดหมวดหน้าที่จากสถานการณ์จำลอง

สมมติแอป **E-Commerce** มีผู้ใช้งาน 50,000 คน/นาที ช่วง Flash Sale มีทั้งเว็บหน้าร้าน, มือถือ, และ Webhook จากระบบจ่ายเงิน:

1. **Reverse Proxy**
* รับ HTTPS (TLS Termination) จากอินเทอร์เน็ต
* ซ่อน IP/พอร์ตจริงของ Internal Services
* ทำ Caching สำหรับ Static/Public response บางส่วน


2. **Load Balancer**
* ตรวจ Health Check (`/health`) ของ `order-svc-1`, `order-svc-2`, `order-svc-3`
* กระจายทราฟฟิกด้วย Round-Robin / Least Connections
* ตัด Instance ที่ตอบสนองช้าหรือล่มออกจาก Pool อัตโนมัติ


3. **API Gateway**
* ตรวจ JWT Token และ Role ก่อนเข้า `/api/v1/orders`
* บังคับ Rate Limit (เช่น Free 60 req/min, Pro 1,000 req/min)
* แปลง/รวมข้อมูล (เช่น เรียก `user-svc` + `cart-svc` ในคำขอเดียว) หรือ Reject Request ที่ Schema ผิดตั้งแต่หน้าบ้าน



> **หมายเหตุเชิงปฏิบัติ:** ในระบบจริง ทั้ง 3 บทบาทมักซ้อนกันอยู่ใน Edge Layer เดียวกัน (เช่น Envoy, Kong, Nginx, Cloudflare หรือ Pingora) แต่เวลา **ออกแบบและดีบัก** ควรแยกคิดคนละชั้นเสมอ

---

## Checklist สร้างระบบเพื่อเรียนรู้ (Learning Lab)

* [ ] **Phase 0: เตรียมฐาน**
* [ ] สร้าง Cargo Workspace แยก crate (`common`, `backends`, `lb-proxy`, `api-gateway`)
* [ ] ทำ Endpoint `/health` และ `/metrics` ขั้นต่ำให้ทุก Service


* [ ] **Phase 1: Reverse Proxy พื้นฐาน**
* [ ] รับ HTTP Request แล้ว Forward ไปยัง Backend เดียว
* [ ] ส่งต่อ Header ที่จำเป็น (`X-Forwarded-For`, `X-Request-Id`) และจัดการ Timeout


* [ ] **Phase 2: Load Balancer**
* [ ] ทำ Pool ของ Backend หลายพอร์ต
* [ ] 実装 Round-Robin และ Circuit Breaker / Passive Health Check (ข้าม Node ที่ Error ติดต่อกัน)


* [ ] **Phase 3: API Gateway Layer**
* [ ] Route ตาม Path Prefix (`/api/users`, `/api/orders`)
* [ ] Middleware ตรวจ `Authorization: Bearer <token>` (หรือ API Key สำหรับ Lab)
* [ ] Token Bucket Rate Limiter ต่อ `client_id`


* [ ] **Phase 4: สถานการณ์จำลอง & สังเกตผล**
* [ ] ยิง Load Test แล้วปิด Backend 1 ตัวกลางคัน -> สังเกตว่า Traffic ย้ายไปตัวอื่นไหม
* [ ] ยิงเกิน Rate Limit -> ยืนยันว่าได้ `429 Too Many Requests`
* [ ] ส่ง Token ผิด -> ยืนยันว่าได้ `401 Unauthorized` ก่อนถึง Backend



---

## โครงสร้างโปรเจกต์ Rust (Workspace)

```text
gateway-lab/
├── Cargo.toml
└── crates/
    ├── backends/      # จำลอง Service หลังบ้าน 2 พอร์ต (3001, 3002)
    ├── edge-proxy/    # Reverse Proxy + Load Balancer (8081)
    └── api-gateway/   # Auth + Rate Limit + Routing -> เรียก edge-proxy (8080)

```

### `Cargo.toml` (Root)

```toml
[workspace]
resolver = "2"
members = [
    "crates/backends",
    "crates/edge-proxy",
    "crates/api-gateway",
]

[workspace.dependencies]
tokio = { version = "1", features = ["full"] }
axum = "0.7"
reqwest = { version = "0.12", features = ["json"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
tracing = "0.1"
tracing-subscriber = "0.3"

```

---

## โค้ดตัวอย่าง Rust ที่รันทดลองได้

### 1. `crates/backends/src/main.rs` (Mock Backend Services)

รัน 2 อินสแตนซ์เพื่อจำลอง Cluster หลังบ้าน:

```rust
use axum::{extract::State, http::StatusCode, routing::get, Json, Router};
use serde::Serialize;
use std::env;

#[derive(Clone)]
struct AppState {
    instance_id: String,
    fail_mode: bool,
}

#[derive(Serialize)]
struct Reply {
    service: String,
    instance_id: String,
    data: String,
}

#[tokio::main]
async fn main() {
    let port = env::var("PORT").unwrap_or_else(|_| "3001".into());
    let instance_id = env::var("INSTANCE_ID").unwrap_or_else(|_| format!("svc-{port}"));
    let fail_mode = env::var("FAIL_MODE").unwrap_or_else(|_| "false".into()) == "true";

    let state = AppState { instance_id, fail_mode };

    let app = Router::new()
        .route("/health", get(health))
        .route("/orders", get(orders))
        .route("/users", get(users))
        .with_state(state);

    let addr = format!("127.0.0.1:{port}");
    println!("Backend listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

async fn health(State(st): State<AppState>) -> StatusCode {
    if st.fail_mode {
        StatusCode::SERVICE_UNAVAILABLE
    } else {
        StatusCode::OK
    }
}

async fn orders(State(st): State<AppState>) -> Result<Json<Reply>, StatusCode> {
    if st.fail_mode {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    }
    Ok(Json(Reply {
        service: "orders".into(),
        instance_id: st.instance_id,
        data: "order_101, order_102".into(),
    }))
}

async fn users(State(st): State<AppState>) -> Json<Reply> {
    Json(Reply {
        service: "users".into(),
        instance_id: st.instance_id,
        data: "alice, bob".into(),
    })
}

```

### 2. `crates/edge-proxy/src/main.rs` (Reverse Proxy + Round-Robin Load Balancer)

ทำหน้าที่เป็น Edge Proxy รับทราฟฟิกจาก API Gateway แล้วกระจายไปยัง Backend พร้อมตรวจ Health แบบง่าย:

```rust
use axum::{
    body::Body,
    extract::{Request, State},
    http::StatusCode,
    response::Response,
    routing::any,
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

    let app = Router::new().route("/*path", any(proxy_handler)).with_state(state);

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

```

### 3. `crates/api-gateway/src/main.rs` (Auth + Token Bucket Rate Limit + Routing)

ทำหน้าที่เป็น API Gateway หน้าบ้าน: ตรวจ Token, จำกัดโควตาต่อ Client, แล้วค่อยส่งต่อให้ `edge-proxy`:

```rust
use axum::{
    body::Body,
    extract::{Request, State},
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::any,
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

```

---

## วิธีรันและทดลองสถานการณ์จำลอง

เปิด Terminal 4 ช่อง (หรือใช้ multiplexer):

1. **Backend #1:** `PORT=3001 INSTANCE_ID=orders-1 cargo run -p backends`
2. **Backend #2:** `PORT=3002 INSTANCE_ID=orders-2 cargo run -p backends`
3. **Edge Proxy + LB:** `cargo run -p edge-proxy`
4. **API Gateway:** `cargo run -p api-gateway`

ทดสอบ:

* **กระจายโหลด:** ยิง `curl -i -H "Authorization: Bearer secret-client-a" [http://127.0.0.1:8080/api/orders](http://127.0.0.1:8080/api/orders)` ซ้ำ ๆ แล้วดู `instance_id` ที่เปลี่ยนไป
* **ทดสอบ Rate Limit:** ยิงรัว ๆ 10 ครั้งติดกัน -> จะเริ่มเห็น `429 Too Many Requests`
* **ทดสอบ Failover:** สั่งรัน Backend #2 ด้วย `PORT=3002 FAIL_MODE=true cargo run -p backends` แล้วดูว่าคำขอยังไปต่อที่ `orders-1` ได้ไหม

ในก้าวถัดไป คุณอยากต่อยอดฟีเจอร์ไหนใน Lab นี้ก่อน เช่น **JWT จริง (RS256/JWKS)**, **Active Health Check แบบ Background Task**, หรือ **Request Aggregation (รวม `/users` + `/orders` ใน Gateway)**?
