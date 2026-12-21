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
        .route("/metrics", get(metrics))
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

async fn metrics(State(st): State<AppState>) -> (StatusCode, String) {
    (StatusCode::OK, format!("instance_id={}\n", st.instance_id))
}
