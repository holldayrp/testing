use axum::{
    extract::Json,
    http::{header, HeaderValue, Method, StatusCode},
    response::IntoResponse,
    routing::post,
    Router,
};
use base64::{engine::general_purpose, Engine as _};
use reqwest::multipart::{Form, Part};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::{SystemTime, UNIX_EPOCH};
use tower_http::cors::{Any, CorsLayer};

const GRAPHQL_FRIENDLY_NAME: &str = "ProfileCometProfilePictureSetMutation";
const GRAPHQL_DOC_ID: &str = "8707340955997640";
const EXTENSION_ORIGIN: &str = "chrome-extension://lndhgifadjkdgpjhdcmpbklnjafcgbda";

#[derive(Deserialize)]
struct ImagePayload {
    name: Option<String>,
    #[serde(rename = "type")]
    mime_type: Option<String>,
    #[serde(rename = "dataUrl")]
    data_url: String,
}

#[derive(Deserialize)]
struct RunRequest {
    uid: String,
    xs: String,
    image: ImagePayload,
}

#[derive(Serialize)]
struct ApiResponse {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    fbid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
}

fn extract_between(haystack: &str, prefix: &str, suffix: &str) -> Option<String> {
    let start_idx = haystack.find(prefix)? + prefix.len();
    let rest = &haystack[start_idx..];
    let end_idx = rest.find(suffix)?;
    Some(rest[..end_idx].to_string())
}

fn extract_digits_after(haystack: &str, prefix: &str) -> Option<String> {
    let start_idx = haystack.find(prefix)? + prefix.len();
    let rest = &haystack[start_idx..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        Some(digits)
    }
}

fn parse_data_url(data_url: &str, fallback_mime: &str) -> Result<(Vec<u8>, String), String> {
    let (mime, b64_part) = if let Some(comma_idx) = data_url.find(',') {
        let header_part = &data_url[..comma_idx];
        let payload_part = &data_url[comma_idx + 1..];
        let detected_mime = header_part
            .strip_prefix("data:")
            .and_then(|s| s.split(';').next())
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback_mime);
        (detected_mime.to_string(), payload_part)
    } else {
        (fallback_mime.to_string(), data_url)
    };

    let bytes = general_purpose::STANDARD
        .decode(b64_part.trim())
        .map_err(|e| format!("gagal decode base64: {e}"))?;

    Ok((bytes, mime))
}

fn now_secs() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_else(|_| "0".to_string())
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

async fn run_handler(Json(payload): Json<RunRequest>) -> impl IntoResponse {
    let uid = payload.uid.trim().to_string();
    let xs = payload.xs.trim().to_string();

    if uid.is_empty() || xs.is_empty() || payload.image.data_url.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(ApiResponse {
                ok: false,
                fbid: None,
                message: Some("data tidak lengkap".to_string()),
            }),
        );
    }

    let cookie_header = format!("c_user={uid}; xs={xs}");
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let profile_url = format!("https://www.facebook.com/profile.php?id={uid}");
    let html = match client
        .get(&profile_url)
        .header(header::COOKIE, &cookie_header)
        .header(header::CACHE_CONTROL, "max-age=0")
        .header("upgrade-insecure-requests", "1")
        .header(
            header::ACCEPT,
            "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8",
        )
        .header(header::ACCEPT_LANGUAGE, "id-ID,id;q=0.9,en-US;q=0.8,en;q=0.7")
        .send()
        .await
    {
        Ok(resp) => match resp.text().await {
            Ok(t) => t,
            Err(e) => {
                return (
                    StatusCode::BAD_GATEWAY,
                    Json(ApiResponse {
                        ok: false,
                        fbid: None,
                        message: Some(format!("gagal baca respon profile: {e}")),
                    }),
                );
            }
        },
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(ApiResponse {
                    ok: false,
                    fbid: None,
                    message: Some(format!("gagal get profile: {e}")),
                }),
            );
        }
    };

    if html.is_empty() {
        return (
            StatusCode::BAD_GATEWAY,
            Json(ApiResponse {
                ok: false,
                fbid: None,
                message: Some("respon kosong".to_string()),
            }),
        );
    }

    let fb_dtsg = extract_between(&html, r#""DTSGInitData",[],{"token":""#, r#"""#)
        .or_else(|| extract_between(&html, r#""dtsg":{"token":""#, r#"""#))
        .unwrap_or_else(|| "NAcMC2x5X2VrJ7jhipS0eIpYv1zLRrDsb5y2wzau2bw3ipw88fbS_9A:0:0".to_string());

    let jazoest = extract_digits_after(&html, "jazoest=")
        .or_else(|| extract_between(&html, r#""jazoest":""#, r#"""#))
        .unwrap_or_else(|| "22366".to_string());

    let lsd = extract_between(&html, r#""LSD",[],{"token":""#, r#"""#).unwrap_or_default();
    let spin_r = extract_digits_after(&html, r#""__spin_r":"#).unwrap_or_else(|| "1008867049".to_string());
    let spin_b = extract_between(&html, r#""__spin_b":""#, r#"""#).unwrap_or_else(|| "trunk".to_string());
    let spin_t = extract_digits_after(&html, r#""__spin_t":"#).unwrap_or_else(now_secs);

    let fallback_mime = payload
        .image
        .mime_type
        .as_deref()
        .unwrap_or("image/jpeg");
    let (img_bytes, mime_type) = match parse_data_url(&payload.image.data_url, fallback_mime) {
        Ok(v) => v,
        Err(err_msg) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(ApiResponse {
                    ok: false,
                    fbid: None,
                    message: Some(err_msg),
                }),
            );
        }
    };

    let file_name = payload
        .image
        .name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "photo.jpg".to_string());

    let file_part = match Part::bytes(img_bytes)
        .file_name(file_name)
        .mime_str(&mime_type)
    {
        Ok(p) => p,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(ApiResponse {
                    ok: false,
                    fbid: None,
                    message: Some(format!("mime tidak valid: {e}")),
                }),
            );
        }
    };

    let upload_params = [
        ("profile_id", uid.as_str()),
        ("photo_source", "57"),
        ("av", uid.as_str()),
        ("__aaid", "0"),
        ("__user", uid.as_str()),
        ("__a", "1"),
        ("__req", "z"),
        ("__hs", "20009.HYP:comet_pkg.2.1..2.1"),
        ("dpr", "1"),
        ("__ccg", "GOOD"),
        ("__rev", spin_r.as_str()),
        ("__s", ""),
        ("__hsi", ""),
        ("__dyn", ""),
        ("__comet_req", "1"),
        ("fb_dtsg", fb_dtsg.as_str()),
        ("jazoest", jazoest.as_str()),
        ("lsd", lsd.as_str()),
        ("__spin_r", spin_r.as_str()),
        ("__spin_b", spin_b.as_str()),
        ("__spin_t", spin_t.as_str()),
    ];

    let upload_lsd_header = if lsd.is_empty() {
        "gvCWfnZU1TQ4mWP_cLav_j"
    } else {
        lsd.as_str()
    };

    let form = Form::new().part("file", file_part);
    let upload_text = match client
        .post("https://www.facebook.com/profile/picture/upload/")
        .query(&upload_params)
        .header(header::COOKIE, &cookie_header)
        .header("X-FB-LSD", upload_lsd_header)
        .header("X-ASBD-ID", "129477")
        .header(header::ORIGIN, "https://www.facebook.com")
        .header(header::REFERER, "https://www.facebook.com/")
        .multipart(form)
        .send()
        .await
    {
        Ok(resp) => match resp.text().await {
            Ok(t) => t,
            Err(e) => {
                return (
                    StatusCode::BAD_GATEWAY,
                    Json(ApiResponse {
                        ok: false,
                        fbid: None,
                        message: Some(format!("gagal baca respon upload: {e}")),
                    }),
                );
            }
        },
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(ApiResponse {
                    ok: false,
                    fbid: None,
                    message: Some(format!("upload gagal: {e}")),
                }),
            );
        }
    };

    let fbid = match extract_digits_after(&upload_text, r#""fbid":""#) {
        Some(id) => id,
        None => {
            return (
                StatusCode::BAD_REQUEST,
                Json(ApiResponse {
                    ok: false,
                    fbid: None,
                    message: Some("upload gagal (no fbid)".to_string()),
                }),
            );
        }
    };

    let haste_session = extract_between(&html, r#""haste_session":""#, r#"""#).unwrap_or_default();
    let hsi = extract_digits_after(&html, r#""hsi":""#).unwrap_or_default();
    let comet_req = extract_digits_after(&html, "__comet_req=").unwrap_or_else(|| "1".to_string());

    let attribution_id = format!(
        "ProfileCometTimelineListViewRoot.react,comet.profile.timeline.list,unexpected,{},117672,190055527696468,,",
        now_millis()
    );

    let variables_json = json!({
        "input": {
            "attribution_id_v2": attribution_id,
            "caption": "",
            "existing_photo_id": fbid,
            "expiration_time": null,
            "profile_id": uid,
            "profile_pic_method": "EXISTING",
            "profile_pic_source": "TIMELINE",
            "scaled_crop_rect": {
                "height": 0.8079,
                "width": 1,
                "x": 0,
                "y": 0.09605
            },
            "skip_cropping": true,
            "actor_id": uid,
            "client_mutation_id": "3"
        },
        "isPage": false,
        "isProfile": true,
        "sectionToken": "UNKNOWN",
        "collectionToken": "UNKNOWN",
        "scale": 3,
        "__relay_internal__pv__ProfileGeminiIsCoinFlipEnabledrelayprovider": false
    })
    .to_string();

    let form_params = [
        ("av", uid.as_str()),
        ("__aaid", "0"),
        ("__user", uid.as_str()),
        ("__a", "1"),
        ("__req", "1d"),
        ("__hs", haste_session.as_str()),
        ("dpr", "3"),
        ("__ccg", "GOOD"),
        ("__rev", spin_r.as_str()),
        ("__s", ""),
        ("__hsi", hsi.as_str()),
        ("__dyn", ""),
        ("__csr", ""),
        ("__comet_req", comet_req.as_str()),
        ("fb_dtsg", fb_dtsg.as_str()),
        ("jazoest", jazoest.as_str()),
        ("lsd", lsd.as_str()),
        ("__spin_r", spin_r.as_str()),
        ("__spin_b", spin_b.as_str()),
        ("__spin_t", spin_t.as_str()),
        ("fb_api_caller_class", "RelayModern"),
        ("fb_api_req_friendly_name", GRAPHQL_FRIENDLY_NAME),
        ("variables", variables_json.as_str()),
        ("server_timestamps", "true"),
        ("doc_id", GRAPHQL_DOC_ID),
    ];

    let set_lsd_header = if lsd.is_empty() {
        "4kxxjo8hSqAFfrnnfAkqQT"
    } else {
        lsd.as_str()
    };

    let set_text = match client
        .post("https://www.facebook.com/api/graphql/")
        .header(header::COOKIE, &cookie_header)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(header::ORIGIN, "https://www.facebook.com")
        .header(header::REFERER, &profile_url)
        .header("x-asbd-id", "129477")
        .header("x-fb-friendly-name", GRAPHQL_FRIENDLY_NAME)
        .header("x-fb-lsd", set_lsd_header)
        .form(&form_params)
        .send()
        .await
    {
        Ok(resp) => match resp.text().await {
            Ok(t) => t,
            Err(e) => {
                return (
                    StatusCode::BAD_GATEWAY,
                    Json(ApiResponse {
                        ok: false,
                        fbid: Some(fbid),
                        message: Some(format!("gagal baca respon graphql: {e}")),
                    }),
                );
            }
        },
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(ApiResponse {
                    ok: false,
                    fbid: Some(fbid),
                    message: Some(format!("set profile gagal: {e}")),
                }),
            );
        }
    };

    if set_text.contains(r#""url":""#) {
        (
            StatusCode::OK,
            Json(ApiResponse {
                ok: true,
                fbid: Some(fbid),
                message: None,
            }),
        )
    } else {
        (
            StatusCode::BAD_REQUEST,
            Json(ApiResponse {
                ok: false,
                fbid: Some(fbid),
                message: Some("set profile pic failed".to_string()),
            }),
        )
    }
}

#[tokio::main]
async fn main() {
    let cors = EXTENSION_ORIGIN
        .parse::<HeaderValue>()
        .map(|origin| {
            CorsLayer::new()
                .allow_origin(origin)
                .allow_methods([Method::POST, Method::OPTIONS])
                .allow_headers(Any)
        })
        .unwrap_or_else(|_| {
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods([Method::POST, Method::OPTIONS])
                .allow_headers(Any)
        });

    let app = Router::new()
        .route("/api/auto-pp/run", post(run_handler))
        .layer(cors);

    let port = std::env::var("PORT").unwrap_or_else(|_| "3000".to_string());
    let addr = format!("0.0.0.0:{port}");
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .expect("gagal bind alamat");

    println!("Rust proxy server running on http://{addr}");
    axum::serve(listener, app).await.expect("server error");
}
