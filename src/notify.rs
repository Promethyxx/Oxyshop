use crate::app::state::App;
use crate::domain::reminder::{self, Message, Snapshot};
use crate::platform;
use crate::storage::android_data_dir;
use jni::objects::{JClass, JObject, JString, JValue};
use jni::sys::jint;
use jni::{Env, EnvUnowned, jni_sig, jni_str};
use std::path::PathBuf;

const PERMISSION: &str = "android.permission.POST_NOTIFICATIONS";
const SERVICE: &str = "io.github.promethyxx.oxyshop.NotifyJob";
const CHANNEL: &str = "expiry";
const FIRST_JOB_ID: i32 = 1;
const NOTIFICATION_ID: i32 = 1;
const WINDOW_MS: i64 = 30 * 60 * 1000;
const SDK_TIRAMISU: i32 = 33;
const IMPORTANCE_DEFAULT: i32 = 3;
const FLAG_IMMUTABLE: i32 = 0x0400_0000;

pub fn write_snapshot(app: &App) {
    let snapshot = Snapshot::new(
        &app.state,
        app.config.prefs.notify_enabled,
        app.config.prefs.notify_days,
        app.config.prefs.notify_hour,
        crate::i18n::locale(),
    );
    if let Err(e) = snapshot.save(&android_data_dir()) {
        eprintln!("notify snapshot: {e}");
    }
    crate::widget::refresh();
}

pub fn apply(app: &App) {
    write_snapshot(app);
    let Some(plat) = platform::get() else { return };
    let enabled = app.config.prefs.notify_enabled;
    let delay = reminder::next_delay(&android_data_dir(), app.config.prefs.notify_hour);
    let _ = plat.with_activity(|env, activity| {
        let scheduler = system_service(env, activity, "jobscheduler")?;
        env.call_method(&scheduler, jni_str!("cancelAll"), jni_sig!("()V"), &[])?;
        if enabled {
            if !has_permission(env, activity)? {
                request_permission(env, activity)?;
            }
            schedule(env, activity, FIRST_JOB_ID, delay)?;
        }
        Ok(())
    });
}

pub fn settings_changed(app: &App) {
    reminder::clear_done(&android_data_dir());
    apply(app);
}

pub fn test(app: &App) {
    let Some(plat) = platform::get() else { return };
    let lang = crate::i18n::locale().to_string();
    let message = Snapshot::new(
        &app.state,
        app.config.prefs.notify_enabled,
        app.config.prefs.notify_days,
        app.config.prefs.notify_hour,
        &lang,
    )
    .test_message(crate::domain::expiry::today());
    let _ = plat.with_activity(|env, activity| {
        if has_permission(env, activity)? {
            post(env, activity, &message, &lang)?;
        } else {
            request_permission(env, activity)?;
        }
        Ok(())
    });
}

fn system_service<'local>(
    env: &mut Env<'local>,
    context: &JObject,
    name: &str,
) -> jni::errors::Result<JObject<'local>> {
    let name = env.new_string(name)?;
    env.call_method(
        context,
        jni_str!("getSystemService"),
        jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"),
        &[JValue::Object(name.as_ref())],
    )?
    .l()
}

fn schedule(
    env: &mut Env,
    context: &JObject,
    job_id: i32,
    delay_secs: i64,
) -> jni::errors::Result<()> {
    let delay_ms = delay_secs * 1000;
    let class_name = env.new_string(SERVICE)?;
    let component = env.new_object(
        jni_str!("android/content/ComponentName"),
        jni_sig!("(Landroid/content/Context;Ljava/lang/String;)V"),
        &[JValue::Object(context), JValue::Object(class_name.as_ref())],
    )?;
    let builder = env.new_object(
        jni_str!("android/app/job/JobInfo$Builder"),
        jni_sig!("(ILandroid/content/ComponentName;)V"),
        &[JValue::Int(job_id), JValue::Object(&component)],
    )?;
    env.call_method(
        &builder,
        jni_str!("setMinimumLatency"),
        jni_sig!("(J)Landroid/app/job/JobInfo$Builder;"),
        &[JValue::Long(delay_ms)],
    )?;
    env.call_method(
        &builder,
        jni_str!("setOverrideDeadline"),
        jni_sig!("(J)Landroid/app/job/JobInfo$Builder;"),
        &[JValue::Long(delay_ms + WINDOW_MS)],
    )?;
    env.call_method(
        &builder,
        jni_str!("setPersisted"),
        jni_sig!("(Z)Landroid/app/job/JobInfo$Builder;"),
        &[JValue::Bool(true)],
    )?;
    let job = env
        .call_method(
            &builder,
            jni_str!("build"),
            jni_sig!("()Landroid/app/job/JobInfo;"),
            &[],
        )?
        .l()?;
    let scheduler = system_service(env, context, "jobscheduler")?;
    env.call_method(
        &scheduler,
        jni_str!("schedule"),
        jni_sig!("(Landroid/app/job/JobInfo;)I"),
        &[JValue::Object(&job)],
    )?;
    Ok(())
}

fn has_permission(env: &mut Env, context: &JObject) -> jni::errors::Result<bool> {
    let sdk = env
        .get_static_field(
            jni_str!("android/os/Build$VERSION"),
            jni_str!("SDK_INT"),
            jni_sig!("I"),
        )?
        .i()?;
    if sdk < SDK_TIRAMISU {
        return Ok(true);
    }
    let permission = env.new_string(PERMISSION)?;
    let granted = env
        .call_method(
            context,
            jni_str!("checkSelfPermission"),
            jni_sig!("(Ljava/lang/String;)I"),
            &[JValue::Object(permission.as_ref())],
        )?
        .i()?;
    Ok(granted == 0)
}

fn request_permission(env: &mut Env, activity: &JObject) -> jni::errors::Result<()> {
    let permission = env.new_string(PERMISSION)?;
    let class = env.find_class(jni_str!("java/lang/String"))?;
    let array = env.new_object_array(1, &class, &permission)?;
    env.call_method(
        activity,
        jni_str!("requestPermissions"),
        jni_sig!("([Ljava/lang/String;I)V"),
        &[JValue::Object(array.as_ref()), JValue::Int(2)],
    )?;
    Ok(())
}

fn files_dir(env: &mut Env, context: &JObject) -> jni::errors::Result<PathBuf> {
    let file = env
        .call_method(
            context,
            jni_str!("getFilesDir"),
            jni_sig!("()Ljava/io/File;"),
            &[],
        )?
        .l()?;
    let path = env
        .call_method(
            &file,
            jni_str!("getAbsolutePath"),
            jni_sig!("()Ljava/lang/String;"),
            &[],
        )?
        .l()?;
    let path = env.cast_local::<JString>(path)?;
    Ok(PathBuf::from(path.try_to_string(env)?))
}

fn launch_intent<'local>(
    env: &mut Env<'local>,
    context: &JObject,
) -> jni::errors::Result<JObject<'local>> {
    let manager = env
        .call_method(
            context,
            jni_str!("getPackageManager"),
            jni_sig!("()Landroid/content/pm/PackageManager;"),
            &[],
        )?
        .l()?;
    let package = env
        .call_method(
            context,
            jni_str!("getPackageName"),
            jni_sig!("()Ljava/lang/String;"),
            &[],
        )?
        .l()?;
    let intent = env
        .call_method(
            &manager,
            jni_str!("getLaunchIntentForPackage"),
            jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;"),
            &[JValue::Object(&package)],
        )?
        .l()?;
    env.call_static_method(
        jni_str!("android/app/PendingIntent"),
        jni_str!("getActivity"),
        jni_sig!(
            "(Landroid/content/Context;ILandroid/content/Intent;I)Landroid/app/PendingIntent;"
        ),
        &[
            JValue::Object(context),
            JValue::Int(0),
            JValue::Object(&intent),
            JValue::Int(FLAG_IMMUTABLE),
        ],
    )?
    .l()
}

fn post(
    env: &mut Env,
    context: &JObject,
    message: &Message,
    lang: &str,
) -> jni::errors::Result<bool> {
    let manager = system_service(env, context, "notification")?;
    let enabled = env
        .call_method(
            &manager,
            jni_str!("areNotificationsEnabled"),
            jni_sig!("()Z"),
            &[],
        )?
        .z()?;
    if !enabled {
        return Ok(false);
    }
    let channel_id = env.new_string(CHANNEL)?;
    let channel_name = env.new_string(t!("channel_expiry", locale = lang))?;
    let channel = env.new_object(
        jni_str!("android/app/NotificationChannel"),
        jni_sig!("(Ljava/lang/String;Ljava/lang/CharSequence;I)V"),
        &[
            JValue::Object(channel_id.as_ref()),
            JValue::Object(channel_name.as_ref()),
            JValue::Int(IMPORTANCE_DEFAULT),
        ],
    )?;
    env.call_method(
        &manager,
        jni_str!("createNotificationChannel"),
        jni_sig!("(Landroid/app/NotificationChannel;)V"),
        &[JValue::Object(&channel)],
    )?;

    let title = env.new_string(&message.title)?;
    let body = env.new_string(&message.body)?;
    let icon = env
        .get_static_field(
            jni_str!("android/R$drawable"),
            jni_str!("ic_dialog_info"),
            jni_sig!("I"),
        )?
        .i()?;
    let builder = env.new_object(
        jni_str!("android/app/Notification$Builder"),
        jni_sig!("(Landroid/content/Context;Ljava/lang/String;)V"),
        &[JValue::Object(context), JValue::Object(channel_id.as_ref())],
    )?;
    env.call_method(
        &builder,
        jni_str!("setSmallIcon"),
        jni_sig!("(I)Landroid/app/Notification$Builder;"),
        &[JValue::Int(icon)],
    )?;
    env.call_method(
        &builder,
        jni_str!("setContentTitle"),
        jni_sig!("(Ljava/lang/CharSequence;)Landroid/app/Notification$Builder;"),
        &[JValue::Object(title.as_ref())],
    )?;
    env.call_method(
        &builder,
        jni_str!("setContentText"),
        jni_sig!("(Ljava/lang/CharSequence;)Landroid/app/Notification$Builder;"),
        &[JValue::Object(body.as_ref())],
    )?;
    let style = env.new_object(
        jni_str!("android/app/Notification$BigTextStyle"),
        jni_sig!("()V"),
        &[],
    )?;
    env.call_method(
        &style,
        jni_str!("bigText"),
        jni_sig!("(Ljava/lang/CharSequence;)Landroid/app/Notification$BigTextStyle;"),
        &[JValue::Object(body.as_ref())],
    )?;
    env.call_method(
        &builder,
        jni_str!("setStyle"),
        jni_sig!("(Landroid/app/Notification$Style;)Landroid/app/Notification$Builder;"),
        &[JValue::Object(&style)],
    )?;
    let intent = launch_intent(env, context)?;
    env.call_method(
        &builder,
        jni_str!("setContentIntent"),
        jni_sig!("(Landroid/app/PendingIntent;)Landroid/app/Notification$Builder;"),
        &[JValue::Object(&intent)],
    )?;
    env.call_method(
        &builder,
        jni_str!("setAutoCancel"),
        jni_sig!("(Z)Landroid/app/Notification$Builder;"),
        &[JValue::Bool(true)],
    )?;
    let notification = env
        .call_method(
            &builder,
            jni_str!("build"),
            jni_sig!("()Landroid/app/Notification;"),
            &[],
        )?
        .l()?;
    env.call_method(
        &manager,
        jni_str!("notify"),
        jni_sig!("(ILandroid/app/Notification;)V"),
        &[JValue::Int(NOTIFICATION_ID), JValue::Object(&notification)],
    )?;
    Ok(true)
}

fn run_job(env: &mut Env, context: &JObject, job_id: i32) -> jni::errors::Result<()> {
    let dir = files_dir(env, context)?;
    let Some(snapshot) = Snapshot::load(&dir) else {
        return Ok(());
    };
    if !snapshot.enabled {
        return Ok(());
    }
    let today = crate::domain::expiry::today();
    let delivered = match snapshot.message(today) {
        Some(message) => post(env, context, &message, &snapshot.lang)?,
        None => true,
    };
    if delivered {
        reminder::mark_done(&dir, today);
    }
    let delay = if delivered {
        reminder::next_delay(&dir, snapshot.hour)
    } else {
        24 * 3600
    };
    let next_id = if job_id == FIRST_JOB_ID {
        FIRST_JOB_ID + 1
    } else {
        FIRST_JOB_ID
    };
    schedule(env, context, next_id, delay)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_promethyxx_oxyshop_NotifyJob_run<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    context: JObject<'local>,
    job_id: jint,
) {
    env.with_env(|env| run_job(env, &context, job_id))
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}
