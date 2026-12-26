//! Opens the system file picker and waits for the copy made by `ImportActivity`.

use jni::objects::{JObject, JValue};
use jni::{Env, jni_sig, jni_str};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

const ACTIVITY: &str = "io.github.promethyxx.oxyshop.ImportActivity";

fn marker(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

fn forget(path: &Path) {
    for file in [
        path.to_path_buf(),
        marker(path, ".part"),
        marker(path, ".cancelled"),
        marker(path, ".failed"),
    ] {
        let _ = std::fs::remove_file(file);
    }
}

fn open(path: &Path) -> bool {
    crate::platform::get().is_some_and(|platform| {
        platform
            .with_activity(|env, activity| start(env, activity, path))
            .is_some()
    })
}

fn start(env: &mut Env, activity: &JObject, path: &Path) -> jni::errors::Result<()> {
    let intent = env.new_object(jni_str!("android/content/Intent"), jni_sig!("()V"), &[])?;
    let class = env.new_string(ACTIVITY)?;
    env.call_method(
        &intent,
        jni_str!("setClassName"),
        jni_sig!("(Landroid/content/Context;Ljava/lang/String;)Landroid/content/Intent;"),
        &[JValue::Object(activity), JValue::Object(class.as_ref())],
    )?;
    let key = env.new_string("path")?;
    let value = env.new_string(path.to_string_lossy())?;
    env.call_method(
        &intent,
        jni_str!("putExtra"),
        jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;"),
        &[JValue::Object(key.as_ref()), JValue::Object(value.as_ref())],
    )?;
    env.call_method(
        activity,
        jni_str!("startActivity"),
        jni_sig!("(Landroid/content/Intent;)V"),
        &[JValue::Object(&intent)],
    )?;
    Ok(())
}

/// Calls `done` once the picked file is at `path`. The returned timer must be kept: dropping
/// it gives up the wait. `done` is not called if the user cancels.
pub fn pick(path: PathBuf, done: impl Fn(Result<&Path, ()>) + 'static) -> Option<Rc<slint::Timer>> {
    forget(&path);
    if !open(&path) {
        return None;
    }
    let timer = Rc::new(slint::Timer::default());
    let weak = Rc::downgrade(&timer);
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(500),
        move || {
            let outcome = if path.exists() {
                Some(Ok(path.as_path()))
            } else if marker(&path, ".failed").exists() {
                Some(Err(()))
            } else if marker(&path, ".cancelled").exists() {
                None
            } else {
                return;
            };
            if let Some(timer) = weak.upgrade() {
                timer.stop();
            }
            if let Some(outcome) = outcome {
                done(outcome);
            }
            forget(&path);
        },
    );
    Some(timer)
}
