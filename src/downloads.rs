//! Writes into the public Download/Oxyshop folder, reachable from any file manager.

use jni::objects::{JObject, JValue};
use jni::{Env, jni_sig, jni_str};

pub const FOLDER: &str = "Download/Oxyshop";

pub fn save(name: &str, mime: &str, bytes: &[u8]) -> bool {
    crate::platform::get().is_some_and(|platform| {
        platform
            .with_activity(|env, activity| write(env, activity, name, mime, bytes))
            .is_some()
    })
}

fn put(env: &mut Env, values: &JObject, key: &str, value: &str) -> jni::errors::Result<()> {
    let key = env.new_string(key)?;
    let value = env.new_string(value)?;
    env.call_method(
        values,
        jni_str!("put"),
        jni_sig!("(Ljava/lang/String;Ljava/lang/String;)V"),
        &[JValue::Object(&key), JValue::Object(&value)],
    )?;
    Ok(())
}

fn write(
    env: &mut Env,
    context: &JObject,
    name: &str,
    mime: &str,
    bytes: &[u8],
) -> jni::errors::Result<()> {
    let resolver = env
        .call_method(
            context,
            jni_str!("getContentResolver"),
            jni_sig!("()Landroid/content/ContentResolver;"),
            &[],
        )?
        .l()?;
    let values = env.new_object(
        jni_str!("android/content/ContentValues"),
        jni_sig!("()V"),
        &[],
    )?;
    put(env, &values, "_display_name", name)?;
    put(env, &values, "mime_type", mime)?;
    put(env, &values, "relative_path", FOLDER)?;

    let collection = env
        .get_static_field(
            jni_str!("android/provider/MediaStore$Downloads"),
            jni_str!("EXTERNAL_CONTENT_URI"),
            jni_sig!("Landroid/net/Uri;"),
        )?
        .l()?;
    let uri = env
        .call_method(
            &resolver,
            jni_str!("insert"),
            jni_sig!("(Landroid/net/Uri;Landroid/content/ContentValues;)Landroid/net/Uri;"),
            &[JValue::Object(&collection), JValue::Object(&values)],
        )?
        .l()?;
    if uri.is_null() {
        return Err(jni::errors::Error::NullPtr("MediaStore insert"));
    }
    let stream = env
        .call_method(
            &resolver,
            jni_str!("openOutputStream"),
            jni_sig!("(Landroid/net/Uri;)Ljava/io/OutputStream;"),
            &[JValue::Object(&uri)],
        )?
        .l()?;
    let data = env.byte_array_from_slice(bytes)?;
    env.call_method(
        &stream,
        jni_str!("write"),
        jni_sig!("([B)V"),
        &[JValue::Object(&data)],
    )?;
    env.call_method(&stream, jni_str!("close"), jni_sig!("()V"), &[])?;
    Ok(())
}
