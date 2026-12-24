#[cfg(target_os = "android")]
mod android {
    use jni::{
        jni_sig, jni_str,
        objects::{JObject, JString},
        refs::Global,
        vm::JavaVM,
        Env, JValue,
    };
    use std::sync::Mutex;
    use winit::platform::android::activity::AndroidApp;

    static ANDROID_APP: Mutex<Option<AndroidApp>> = Mutex::new(None);

    pub fn set_android_app(app: AndroidApp) {
        if let Ok(mut slot) = ANDROID_APP.lock() {
            *slot = Some(app);
        }
    }

    fn with_activity<T>(
        f: impl FnOnce(&mut Env<'_>, &JObject<'_>) -> jni::errors::Result<T>,
    ) -> Option<T> {
        let app = ANDROID_APP.lock().ok()?.clone()?;
        let vm_ptr = app.vm_as_ptr();
        let raw_activity = app.activity_as_ptr() as jni::sys::jobject;
        if vm_ptr.is_null() || raw_activity.is_null() {
            return None;
        }
        // SAFETY: `vm_ptr` and `raw_activity` stay valid while `app` is held in scope.
        let vm = unsafe { JavaVM::from_raw(vm_ptr.cast()) };
        vm.attach_current_thread(|env| -> jni::errors::Result<T> {
            let activity = unsafe { env.as_cast_raw::<Global<JObject>>(&raw_activity)? };
            f(env, &activity)
        })
        .ok()
    }

    pub fn read_text() -> Option<String> {
        with_activity(|env, activity| {
            let val = env
                .call_method(
                    activity,
                    jni_str!("readClipboardText"),
                    jni_sig!("()Ljava/lang/String;"),
                    &[],
                )?
                .l()?;
            if val.is_null() {
                return Ok(String::new());
            }
            let jstr = env.cast_local::<JString>(val)?;
            jstr.try_to_string(env)
        })
        .filter(|s| !s.is_empty())
    }

    pub fn write_text(text: &str) -> bool {
        with_activity(|env, activity| {
            let jtext = env.new_string(text)?;
            env.call_method(
                activity,
                jni_str!("writeClipboardText"),
                jni_sig!("(Ljava/lang/String;)Z"),
                &[JValue::Object(&jtext)],
            )?
            .z()
        })
        .unwrap_or(false)
    }

    pub fn set_screen_orientation(mode: i32) -> bool {
        with_activity(|env, activity| {
            env.call_method(
                activity,
                jni_str!("setScreenOrientationMode"),
                jni_sig!("(I)Z"),
                &[JValue::Int(mode)],
            )?
            .z()
        })
        .unwrap_or(false)
    }
}

#[cfg(target_os = "android")]
pub use android::set_android_app;

#[cfg(target_os = "android")]
pub fn read_text() -> Option<String> {
    android::read_text()
}

#[cfg(target_os = "android")]
pub fn set_screen_orientation(mode: i32) -> bool {
    android::set_screen_orientation(mode)
}

pub fn copy_text(ctx: &egui::Context, text: &str) -> bool {
    ctx.copy_text(text.to_string());
    #[cfg(target_os = "android")]
    {
        android::write_text(text)
    }
    #[cfg(not(target_os = "android"))]
    {
        true
    }
}
