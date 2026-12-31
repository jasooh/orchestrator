//! Android's side. The database key comes from its Keystore before anything
//! else runs, and its alarms wake the app for alerts and for the other
//! devices' changes, also when no window is open. The Kotlin that calls this is
//! in `gen/android/app/src/main/java`.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::OnceLock;

use chrono::Utc;
use jni::objects::{JByteArray, JClass, JString};
use jni::sys::{jboolean, jstring};
use jni::JNIEnv;
use planner_core::store::Key;
use tauri::{AppHandle, Builder, Manager, Wry};
use tauri_plugin_biometric::{AuthOptions, BiometricExt};

use crate::{desk, notify, sync, Failure, Open};

static KEY: OnceLock<[u8; 32]> = OnceLock::new();

pub fn add(app: Builder<Wry>) -> Builder<Wry> {
    app.plugin(tauri_plugin_barcode_scanner::init())
        .plugin(tauri_plugin_biometric::init())
        .setup(|app| {
            let key = KEY.get().ok_or("Android gave no key")?;
            app.manage(Key(*key));
            tauri::async_runtime::spawn(sync::run(app.handle().clone()));
            Ok(())
        })
}

pub fn can_ask_finger(app: &AppHandle) -> bool {
    app.biometric().status().is_ok_and(|s| s.is_available)
}

pub fn ask_finger(app: &AppHandle) -> bool {
    let options = AuthOptions {
        title: Some("Money".into()),
        cancel_title: Some("PIN".into()),
        confirmation_required: Some(false),
        ..Default::default()
    };
    app.biometric().authenticate("Unlock".into(), options).is_ok()
}

/// Before the app starts, or before anything else that wakes it.
#[no_mangle]
extern "system" fn Java_app_planner_desktop_Native_key(env: JNIEnv, _: JClass, key: JByteArray) {
    let bytes = env.convert_byte_array(key).unwrap_or_default();
    if let Ok(key) = bytes.try_into() {
        let _ = KEY.set(key);
    }
}

/// Whether someone is looking, and whether alerts can be shown.
#[no_mangle]
extern "system" fn Java_app_planner_desktop_Native_seen(_: JNIEnv, _: JClass, seen: jboolean, alerts: jboolean) {
    sync::SEEN.store(seen != 0, Ordering::Relaxed);
    notify::ALLOWED.store(alerts != 0, Ordering::Relaxed);
}

/// Alerts to show now, and when to look again, as JSON. Asks the other devices
/// first if `sync` is set. None if `alerts` can't be shown. Empty if it failed,
/// and then it is tried again later.
#[no_mangle]
extern "system" fn Java_app_planner_desktop_Native_look(
    mut env: JNIEnv,
    _: JClass,
    folder: JString,
    sync: jboolean,
    alerts: jboolean,
) -> jstring {
    let folder: String = env.get_string(&folder).map(Into::into).unwrap_or_default();
    // A fault must not reach Java, which would end the app.
    let found = std::panic::catch_unwind(|| look(Path::new(&folder), sync != 0, alerts != 0));
    let text = found.ok().and_then(Result::ok).unwrap_or_default();
    env.new_string(text)
        .map(|t| t.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

fn look(folder: &Path, sync: bool, alerts: bool) -> Result<String, Failure> {
    let key = KEY.get().ok_or_else(|| Failure::Internal("no key".into()))?;
    if sync {
        let place = folder.to_owned();
        let open: Open = Box::new(move || desk(&place, &Key(*key)));
        let run = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(anyhow::Error::from)?;
        let with = sync::Sync {
            syncing: &sync::SYNCING,
            open,
            now: Utc::now,
            name: sync::NAME,
        };
        // Without a network there are still alerts to show.
        let _ = run.block_on(with.go());
    }
    let found = notify::look(&desk(folder, &Key(*key))?, alerts, Utc::now())?;
    let told = serde_json::json!({ "show": found.show, "next": found.next.timestamp_millis() });
    Ok(told.to_string())
}
