use jni::JNIEnv;
use jni::objects::{GlobalRef, JClass, JObject, JString};
use jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jint, jstring};
use std::ffi::c_void;
use std::sync::OnceLock;
use tokio::runtime::Runtime;

use crate::service::MovieBoxService;

static SERVICE: OnceLock<MovieBoxService> = OnceLock::new();
static RUNTIME: OnceLock<Runtime> = OnceLock::new();
static ANDROID_CONTEXT: OnceLock<GlobalRef> = OnceLock::new();

fn runtime() -> Result<&'static Runtime, String> {
    if let Some(rt) = RUNTIME.get() {
        return Ok(rt);
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;

    let _ = RUNTIME.set(rt);
    RUNTIME
        .get()
        .ok_or_else(|| "Tokio runtime unavailable".to_string())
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
pub extern "system" fn Java_com_example_movieboxtui_NativeBridge_initializeAndroidContext(
    mut env: JNIEnv,
    _class: JClass,
    context: JObject,
) -> jboolean {
    if ANDROID_CONTEXT.get().is_some() {
        return JNI_TRUE;
    }

    let vm = match env.get_java_vm() {
        Ok(vm) => vm,
        Err(_) => return JNI_FALSE,
    };

    let global_context = match env.new_global_ref(&context) {
        Ok(context) => context,
        Err(_) => return JNI_FALSE,
    };

    let vm_ptr = vm.get_java_vm_pointer() as *mut c_void;
    let context_ptr = global_context.as_obj().as_raw() as *mut c_void;

    if ANDROID_CONTEXT.set(global_context).is_err() {
        return JNI_FALSE;
    }

    unsafe {
        ndk_context::initialize_android_context(vm_ptr, context_ptr);
    }

    if let Ok(files_dir) = env
        .call_method(&context, "getFilesDir", "()Ljava/io/File;", &[])
        .and_then(|v| v.l())
    {
        if let Ok(path_obj) = env
            .call_method(&files_dir, "getAbsolutePath", "()Ljava/lang/String;", &[])
            .and_then(|v| v.l())
        {
            if let Ok(path) = env.get_string(&JString::from(path_obj)) {
                let data_dir = std::path::PathBuf::from(path.to_string_lossy().as_ref())
                    .join("moviebox-tui");
                unsafe {
                    std::env::set_var("MOVIEBOX_DATA_DIR", data_dir);
                }
                crate::logging::init();
            }
        }
    }

    JNI_TRUE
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
            let json =
                serde_json::to_string(&items).unwrap_or_else(|e| format!(r#"{{"error":"{}"}}"#, e));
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
            let json =
                serde_json::to_string(&items).unwrap_or_else(|e| format!(r#"{{"error":"{}"}}"#, e));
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
        Err(e) => return to_json_string(&mut env, serde_json::json!({"error": e}).to_string()),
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

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_movieboxtui_NativeBridge_streamsJson(
    mut env: JNIEnv,
    _class: JClass,
    provider: JString,
    subject_id: JString,
    season: jint,
    episode: jint,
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
        Ok(rt) => rt.block_on(service().episode_streams(
            provider,
            &subject_id,
            season.max(0) as usize,
            episode.max(0) as usize,
        )),
        Err(e) => {
            return to_json_string(&mut env, serde_json::json!({"error": e}).to_string());
        }
    };

    match result {
        Ok(releases) => {
            let json = serde_json::to_string(&releases)
                .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()}).to_string());
            to_json_string(&mut env, json)
        }
        Err(e) => to_json_string(
            &mut env,
            serde_json::json!({"error": e.to_string()}).to_string(),
        ),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_movieboxtui_NativeBridge_resolveStreamJson(
    mut env: JNIEnv,
    _class: JClass,
    release_json: JString,
    intent: JString,
    subject_id: JString,
) -> jstring {
    let release_json: String = match env.get_string(&release_json) {
        Ok(value) => value.into(),
        Err(_) => {
            return to_json_string(&mut env, r#"{"error":"Invalid release JSON"}"#.to_string());
        }
    };

    let intent: String = match env.get_string(&intent) {
        Ok(value) => value.into(),
        Err(_) => return to_json_string(&mut env, r#"{"error":"Invalid intent"}"#.to_string()),
    };

    let release: crate::providers::models::Release = match serde_json::from_str(&release_json) {
        Ok(value) => value,
        Err(e) => {
            return to_json_string(
                &mut env,
                serde_json::json!({"error": e.to_string()}).to_string(),
            );
        }
    };

    let intent = match intent.as_str() {
        "playback" => crate::providers::models::ResolutionIntent::Playback,
        "download" => crate::providers::models::ResolutionIntent::Download,
        _ => {
            return to_json_string(
                &mut env,
                r#"{"error":"Unknown resolution intent"}"#.to_string(),
            );
        }
    };

    let subject_id: String = match env.get_string(&subject_id) {
        Ok(value) => value.into(),
        Err(_) => return to_json_string(&mut env, r#"{"error":"Invalid subject ID"}"#.to_string()),
    };

    let result = match runtime() {
        Ok(rt) => {
            rt.block_on(service().resolve_release_with_context(&release, intent, &subject_id))
        }
        Err(e) => {
            return to_json_string(&mut env, serde_json::json!({"error": e}).to_string());
        }
    };

    match result {
        Ok(source) => {
            let json = serde_json::to_string(&source)
                .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()}).to_string());
            to_json_string(&mut env, json)
        }
        Err(e) => to_json_string(
            &mut env,
            serde_json::json!({"error": e.to_string()}).to_string(),
        ),
    }
}
