use jni::objects::{JClass, JString};
use jni::sys::{jint, jstring};
use jni::JNIEnv;
use std::sync::OnceLock;
use tokio::runtime::Runtime;

use crate::service::MovieBoxService;

static SERVICE: OnceLock<MovieBoxService> = OnceLock::new();
static RUNTIME: OnceLock<Runtime> = OnceLock::new();

fn runtime() -> Result<&'static Runtime, String> {
    if let Some(rt) = RUNTIME.get() {
        return Ok(rt);
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;

    let _ = RUNTIME.set(rt);
    RUNTIME.get().ok_or_else(|| "Tokio runtime unavailable".to_string())
}

fn service() -> &'static MovieBoxService {
    SERVICE.get_or_init(MovieBoxService::new)
}

fn to_json_string(env: &mut JNIEnv, value: String) -> jstring {
    match env.new_string(value) {
        Ok(s) => s.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_movieboxtui_NativeBridge_homepageJson(
    mut env: JNIEnv,
    _class: JClass,
    tab: JString,
    page: jint,
) -> jstring {
    let tab: String = match env.get_string(&tab) {
        Ok(value) => value.into(),
        Err(_) => return to_json_string(&mut env, r#"{"error":"Invalid tab"}"#.to_string()),
    };

    let result = match runtime() {
        Ok(rt) => rt.block_on(service().homepage(&tab, page.max(1) as usize)),
        Err(e) => Err(e),
    };

    match result {
        Ok((items, _metrics)) => {
            let json = serde_json::to_string(&items)
                .unwrap_or_else(|e| format!(r#"{{"error":"{}"}}"#, e));
            to_json_string(&mut env, json)
        }
        Err(e) => {
            let json = serde_json::json!({"error": e}).to_string();
            to_json_string(&mut env, json)
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_movieboxtui_NativeBridge_searchJson(
    mut env: JNIEnv,
    _class: JClass,
    provider: JString,
    query: JString,
    page: jint,
) -> jstring {
    let provider: String = match env.get_string(&provider) {
        Ok(value) => value.into(),
        Err(_) => return to_json_string(&mut env, r#"{"error":"Invalid provider"}"#.to_string()),
    };

    let query: String = match env.get_string(&query) {
        Ok(value) => value.into(),
        Err(_) => return to_json_string(&mut env, r#"{"error":"Invalid query"}"#.to_string()),
    };

    let Some(provider) = crate::providers::models::ProviderKind::parse(&provider) else {
        return to_json_string(&mut env, r#"{"error":"Unknown provider"}"#.to_string());
    };

    let result = match runtime() {
        Ok(rt) => rt.block_on(service().search_typed(provider, &query, page.max(1) as usize)),
        Err(e) => Err(crate::providers::models::ProviderError::Unavailable(e)),
    };

    match result {
        Ok(items) => {
            let json = serde_json::to_string(&items)
                .unwrap_or_else(|e| format!(r#"{{"error":"{}"}}"#, e));
            to_json_string(&mut env, json)
        }
        Err(e) => {
            let json = serde_json::json!({"error": e.to_string()}).to_string();
            to_json_string(&mut env, json)
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_movieboxtui_NativeBridge_detailsJson(
    mut env: JNIEnv,
    _class: JClass,
    provider: JString,
    subject_id: JString,
) -> jstring {
    let provider: String = match env.get_string(&provider) {
        Ok(value) => value.into(),
        Err(_) => return to_json_string(&mut env, r#"{"error":"Invalid provider"}"#.to_string()),
    };

    let subject_id: String = match env.get_string(&subject_id) {
        Ok(value) => value.into(),
        Err(_) => return to_json_string(&mut env, r#"{"error":"Invalid subject ID"}"#.to_string()),
    };

    let Some(provider) = crate::providers::models::ProviderKind::parse(&provider) else {
        return to_json_string(&mut env, r#"{"error":"Unknown provider"}"#.to_string());
    };

    let result = match runtime() {
        Ok(rt) => rt.block_on(service().details_typed(provider, &subject_id)),
        Err(e) => return to_json_string(
            &mut env,
            serde_json::json!({"error": e}).to_string(),
        ),
    };

    match result {
        Ok(details) => {
            let json = serde_json::to_string(&details)
                .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()}).to_string());
            to_json_string(&mut env, json)
        }
        Err(e) => to_json_string(
            &mut env,
            serde_json::json!({"error": e.to_string()}).to_string(),
        ),
    }
}
