use super::{Line, PAGE_HEIGHT, PAGE_WIDTH, Sheet, paginate};
use jni::objects::{JClass, JObject, JValue};
use jni::{Env, jni_sig, jni_str};

const PRINT_CLASS: &str = "io.github.promethyxx.oxyshop.PrintPdf";

fn draw(env: &mut Env, canvas: &JObject, top: f32, line: &Line) -> jni::errors::Result<()> {
    for cell in &line.cells {
        env.with_local_frame(8, |env| -> jni::errors::Result<()> {
            let paint = env.new_object(
                jni_str!("android/graphics/Paint"),
                jni_sig!("(I)V"),
                &[JValue::Int(1)],
            )?;
            env.call_method(
                &paint,
                jni_str!("setTextSize"),
                jni_sig!("(F)V"),
                &[JValue::Float(line.size)],
            )?;
            env.call_method(
                &paint,
                jni_str!("setFakeBoldText"),
                jni_sig!("(Z)V"),
                &[JValue::Bool(line.bold)],
            )?;
            let mut shown = cell.text.clone();
            let mut cut = cell.text.clone();
            loop {
                let java = env.new_string(&shown)?;
                let width = env
                    .call_method(
                        &paint,
                        jni_str!("measureText"),
                        jni_sig!("(Ljava/lang/String;)F"),
                        &[JValue::Object(java.as_ref())],
                    )?
                    .f()?;
                if width <= cell.width || cut.pop().is_none() {
                    env.call_method(
                        canvas,
                        jni_str!("drawText"),
                        jni_sig!("(Ljava/lang/String;FFLandroid/graphics/Paint;)V"),
                        &[
                            JValue::Object(java.as_ref()),
                            JValue::Float(cell.x),
                            JValue::Float(top + line.size),
                            JValue::Object(&paint),
                        ],
                    )?;
                    return Ok(());
                }
                shown = format!("{cut}…");
            }
        })?;
    }
    Ok(())
}

fn write_pdf(env: &mut Env, sheet: &Sheet, path: &str) -> jni::errors::Result<()> {
    let document = env.new_object(
        jni_str!("android/graphics/pdf/PdfDocument"),
        jni_sig!("()V"),
        &[],
    )?;

    let pages = paginate(sheet, |line| line.size * 1.4);
    for (number, lines) in (1..).zip(pages) {
        env.with_local_frame(8, |env| -> jni::errors::Result<()> {
            let builder = env.new_object(
                jni_str!("android/graphics/pdf/PdfDocument$PageInfo$Builder"),
                jni_sig!("(III)V"),
                &[
                    JValue::Int(PAGE_WIDTH as i32),
                    JValue::Int(PAGE_HEIGHT as i32),
                    JValue::Int(number),
                ],
            )?;
            let info = env
                .call_method(
                    &builder,
                    jni_str!("create"),
                    jni_sig!("()Landroid/graphics/pdf/PdfDocument$PageInfo;"),
                    &[],
                )?
                .l()?;
            let page = env
                .call_method(
                    &document,
                    jni_str!("startPage"),
                    jni_sig!(
                        "(Landroid/graphics/pdf/PdfDocument$PageInfo;)Landroid/graphics/pdf/PdfDocument$Page;"
                    ),
                    &[JValue::Object(&info)],
                )?
                .l()?;
            let canvas = env
                .call_method(
                    &page,
                    jni_str!("getCanvas"),
                    jni_sig!("()Landroid/graphics/Canvas;"),
                    &[],
                )?
                .l()?;
            for (top, line) in &lines {
                draw(env, &canvas, *top, line)?;
            }
            env.call_method(
                &document,
                jni_str!("finishPage"),
                jni_sig!("(Landroid/graphics/pdf/PdfDocument$Page;)V"),
                &[JValue::Object(&page)],
            )?;
            Ok(())
        })?;
    }

    let path = env.new_string(path)?;
    let stream = env.new_object(
        jni_str!("java/io/FileOutputStream"),
        jni_sig!("(Ljava/lang/String;)V"),
        &[JValue::Object(path.as_ref())],
    )?;
    env.call_method(
        &document,
        jni_str!("writeTo"),
        jni_sig!("(Ljava/io/OutputStream;)V"),
        &[JValue::Object(&stream)],
    )?;
    env.call_method(&stream, jni_str!("close"), jni_sig!("()V"), &[])?;
    env.call_method(&document, jni_str!("close"), jni_sig!("()V"), &[])?;
    Ok(())
}

/// Hands the file to the Kotlin class that opens the system print dialog.
fn open_dialog(env: &mut Env, activity: &JObject, path: &str) -> jni::errors::Result<()> {
    let loader = env
        .call_method(
            activity,
            jni_str!("getClassLoader"),
            jni_sig!("()Ljava/lang/ClassLoader;"),
            &[],
        )?
        .l()?;
    let name = env.new_string(PRINT_CLASS)?;
    let class = env
        .call_method(
            &loader,
            jni_str!("loadClass"),
            jni_sig!("(Ljava/lang/String;)Ljava/lang/Class;"),
            &[JValue::Object(name.as_ref())],
        )?
        .l()?;
    let class = env.cast_local::<JClass>(class)?;
    let path = env.new_string(path)?;
    let job = env.new_object(
        &class,
        jni_sig!("(Landroid/app/Activity;Ljava/lang/String;)V"),
        &[JValue::Object(activity), JValue::Object(path.as_ref())],
    )?;
    env.call_method(
        activity,
        jni_str!("runOnUiThread"),
        jni_sig!("(Ljava/lang/Runnable;)V"),
        &[JValue::Object(&job)],
    )?;
    Ok(())
}

pub fn print(sheet: &Sheet) -> Result<(), String> {
    let path = crate::storage::android_data_dir().join("oxyshop-print.pdf");
    let path = path.to_string_lossy();
    let platform = crate::platform::get().ok_or("Android")?;
    platform
        .with_activity(|env, activity| {
            let result =
                write_pdf(env, sheet, &path).and_then(|()| open_dialog(env, activity, &path));
            if result.is_err() {
                env.exception_clear();
            }
            result
        })
        .ok_or_else(|| "PDF".to_string())
}
