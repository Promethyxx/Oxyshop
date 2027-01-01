use crate::domain::expiry::{rel_text, today};
use crate::domain::reminder::Snapshot;
use crate::storage::android_data_dir;
use jni::objects::{JClass, JObject, JString, JValue};
use jni::{Env, EnvUnowned, jni_sig, jni_str};
use std::path::{Path, PathBuf};

const EXPIRY_PROVIDER: &str = "io.github.promethyxx.oxyshop.ExpiryWidget";
const SHOPPING_PROVIDER: &str = "io.github.promethyxx.oxyshop.ShoppingWidget";
const FLAG_UPDATE_CURRENT: i32 = 0x0800_0000;
const FLAG_MUTABLE: i32 = 0x0200_0000;
const FLAG_IMMUTABLE: i32 = 0x0400_0000;
const RED: u32 = 0xFFD9_6459;
const GOLD: u32 = 0xFFE8_A87C;
const AMBER: u32 = 0xFFF2_D388;
const GREY: u32 = 0xFF9A_9690;

struct Row {
    name: String,
    value: String,
    value_color: u32,
    dot_color: u32,
}

struct Panel {
    provider: &'static str,
    layout: &'static str,
    title: String,
    empty: String,
    rows: Vec<Row>,
}

pub fn refresh() {
    let Some(plat) = crate::platform::get() else {
        return;
    };
    plat.with_activity(|env, activity| render_or_clear(env, activity, &android_data_dir()));
}

fn render_or_clear(env: &mut Env, context: &JObject, dir: &Path) -> jni::errors::Result<()> {
    if let Err(e) = render(env, context, dir) {
        env.exception_clear();
        eprintln!("widget: {e}");
    }
    Ok(())
}

fn render(env: &mut Env, context: &JObject, dir: &Path) -> jni::errors::Result<()> {
    let Some(snapshot) = Snapshot::load(dir) else {
        return Ok(());
    };
    for panel in [expiry_panel(&snapshot), shopping_panel(&snapshot)] {
        push(env, context, &panel)?;
    }
    Ok(())
}

fn expiry_panel(s: &Snapshot) -> Panel {
    let rows = s
        .due(today())
        .into_iter()
        .map(|(days, name)| {
            let color = match days {
                d if d < 0 => RED,
                0 | 1 => GOLD,
                _ => AMBER,
            };
            Row {
                name: name.to_string(),
                value: rel_text(days, &s.lang),
                value_color: color,
                dot_color: color,
            }
        })
        .collect();
    Panel {
        provider: EXPIRY_PROVIDER,
        layout: "widget_expiry",
        title: t!("widget_expiry_title", locale = &s.lang).into_owned(),
        empty: t!("nothing_expiring", locale = &s.lang).into_owned(),
        rows,
    }
}

fn shopping_panel(s: &Snapshot) -> Panel {
    let rows = s
        .courses
        .iter()
        .map(|c| Row {
            name: c.name.clone(),
            value: if c.need > 0 {
                format!("×{}", c.need)
            } else {
                String::new()
            },
            value_color: GOLD,
            dot_color: parse_hex(&c.color).unwrap_or(GREY),
        })
        .collect();
    Panel {
        provider: SHOPPING_PROVIDER,
        layout: "widget_shopping",
        title: t!("widget_shopping_title", locale = &s.lang).into_owned(),
        empty: t!("nothing_to_buy", locale = &s.lang).into_owned(),
        rows,
    }
}

fn parse_hex(hex: &str) -> Option<u32> {
    let h = hex.trim_start_matches('#');
    (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok().map(|v| 0xFF00_0000 | v))?
}

fn push(env: &mut Env, context: &JObject, panel: &Panel) -> jni::errors::Result<()> {
    let pkg = env
        .call_method(
            context,
            jni_str!("getPackageName"),
            jni_sig!("()Ljava/lang/String;"),
            &[],
        )?
        .l()?;
    let res = env
        .call_method(
            context,
            jni_str!("getResources"),
            jni_sig!("()Landroid/content/res/Resources;"),
            &[],
        )?
        .l()?;
    let layout = res_id(env, &res, &pkg, panel.layout, "layout")?;
    let row_layout = res_id(env, &res, &pkg, "widget_row", "layout")?;
    let root_id = res_id(env, &res, &pkg, "widget_root", "id")?;
    let title_id = res_id(env, &res, &pkg, "widget_title", "id")?;
    let list_id = res_id(env, &res, &pkg, "widget_list", "id")?;
    let empty_id = res_id(env, &res, &pkg, "widget_empty", "id")?;
    let row_id = res_id(env, &res, &pkg, "widget_row", "id")?;
    let dot_id = res_id(env, &res, &pkg, "widget_row_dot", "id")?;
    let name_id = res_id(env, &res, &pkg, "widget_row_name", "id")?;
    let value_id = res_id(env, &res, &pkg, "widget_row_value", "id")?;

    let views = remote_views(env, &pkg, layout)?;
    set_text(env, &views, title_id, &panel.title)?;
    set_text(env, &views, empty_id, &panel.empty)?;

    let builder = env.new_object(
        jni_str!("android/widget/RemoteViews$RemoteCollectionItems$Builder"),
        jni_sig!("()V"),
        &[],
    )?;
    for (i, row) in panel.rows.iter().enumerate() {
        let item = remote_views(env, &pkg, row_layout)?;
        set_text(env, &item, name_id, &row.name)?;
        set_text(env, &item, value_id, &row.value)?;
        set_color(env, &item, value_id, row.value_color)?;
        set_color(env, &item, dot_id, row.dot_color)?;
        let fill = env.new_object(jni_str!("android/content/Intent"), jni_sig!("()V"), &[])?;
        env.call_method(
            &item,
            jni_str!("setOnClickFillInIntent"),
            jni_sig!("(ILandroid/content/Intent;)V"),
            &[JValue::Int(row_id), JValue::Object(&fill)],
        )?;
        env.call_method(
            &builder,
            jni_str!("addItem"),
            jni_sig!("(JLandroid/widget/RemoteViews;)Landroid/widget/RemoteViews$RemoteCollectionItems$Builder;"),
            &[JValue::Long(i as i64), JValue::Object(&item)],
        )?;
    }
    env.call_method(
        &builder,
        jni_str!("setViewTypeCount"),
        jni_sig!("(I)Landroid/widget/RemoteViews$RemoteCollectionItems$Builder;"),
        &[JValue::Int(1)],
    )?;
    let items = env
        .call_method(
            &builder,
            jni_str!("build"),
            jni_sig!("()Landroid/widget/RemoteViews$RemoteCollectionItems;"),
            &[],
        )?
        .l()?;
    env.call_method(
        &views,
        jni_str!("setRemoteAdapter"),
        jni_sig!("(ILandroid/widget/RemoteViews$RemoteCollectionItems;)V"),
        &[JValue::Int(list_id), JValue::Object(&items)],
    )?;
    env.call_method(
        &views,
        jni_str!("setEmptyView"),
        jni_sig!("(II)V"),
        &[JValue::Int(list_id), JValue::Int(empty_id)],
    )?;

    let open = launch(env, context, &pkg, 0, FLAG_UPDATE_CURRENT | FLAG_IMMUTABLE)?;
    if !open.is_null() {
        env.call_method(
            &views,
            jni_str!("setOnClickPendingIntent"),
            jni_sig!("(ILandroid/app/PendingIntent;)V"),
            &[JValue::Int(root_id), JValue::Object(&open)],
        )?;
    }
    let template = launch(env, context, &pkg, 1, FLAG_UPDATE_CURRENT | FLAG_MUTABLE)?;
    if !template.is_null() {
        env.call_method(
            &views,
            jni_str!("setPendingIntentTemplate"),
            jni_sig!("(ILandroid/app/PendingIntent;)V"),
            &[JValue::Int(list_id), JValue::Object(&template)],
        )?;
    }

    let manager = env
        .call_static_method(
            jni_str!("android/appwidget/AppWidgetManager"),
            jni_str!("getInstance"),
            jni_sig!("(Landroid/content/Context;)Landroid/appwidget/AppWidgetManager;"),
            &[JValue::Object(context)],
        )?
        .l()?;
    let cls = env.new_string(panel.provider)?;
    let component = env.new_object(
        jni_str!("android/content/ComponentName"),
        jni_sig!("(Ljava/lang/String;Ljava/lang/String;)V"),
        &[JValue::Object(&pkg), JValue::Object(&cls)],
    )?;
    env.call_method(
        &manager,
        jni_str!("updateAppWidget"),
        jni_sig!("(Landroid/content/ComponentName;Landroid/widget/RemoteViews;)V"),
        &[JValue::Object(&component), JValue::Object(&views)],
    )?;
    Ok(())
}

fn remote_views<'local>(
    env: &mut Env<'local>,
    pkg: &JObject,
    layout: i32,
) -> jni::errors::Result<JObject<'local>> {
    env.new_object(
        jni_str!("android/widget/RemoteViews"),
        jni_sig!("(Ljava/lang/String;I)V"),
        &[JValue::Object(pkg), JValue::Int(layout)],
    )
}

fn set_text(env: &mut Env, views: &JObject, id: i32, text: &str) -> jni::errors::Result<()> {
    let s = env.new_string(text)?;
    env.call_method(
        views,
        jni_str!("setTextViewText"),
        jni_sig!("(ILjava/lang/CharSequence;)V"),
        &[JValue::Int(id), JValue::Object(&s)],
    )?;
    Ok(())
}

fn set_color(env: &mut Env, views: &JObject, id: i32, color: u32) -> jni::errors::Result<()> {
    env.call_method(
        views,
        jni_str!("setTextColor"),
        jni_sig!("(II)V"),
        &[JValue::Int(id), JValue::Int(color as i32)],
    )?;
    Ok(())
}

fn launch<'local>(
    env: &mut Env<'local>,
    context: &JObject,
    pkg: &JObject,
    request: i32,
    flags: i32,
) -> jni::errors::Result<JObject<'local>> {
    let pm = env
        .call_method(
            context,
            jni_str!("getPackageManager"),
            jni_sig!("()Landroid/content/pm/PackageManager;"),
            &[],
        )?
        .l()?;
    let intent = env
        .call_method(
            &pm,
            jni_str!("getLaunchIntentForPackage"),
            jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;"),
            &[JValue::Object(pkg)],
        )?
        .l()?;
    if intent.is_null() {
        return Ok(intent);
    }
    env.call_static_method(
        jni_str!("android/app/PendingIntent"),
        jni_str!("getActivity"),
        jni_sig!(
            "(Landroid/content/Context;ILandroid/content/Intent;I)Landroid/app/PendingIntent;"
        ),
        &[
            JValue::Object(context),
            JValue::Int(request),
            JValue::Object(&intent),
            JValue::Int(flags),
        ],
    )?
    .l()
}

fn res_id(
    env: &mut Env,
    res: &JObject,
    pkg: &JObject,
    name: &str,
    kind: &str,
) -> jni::errors::Result<i32> {
    let name = env.new_string(name)?;
    let kind = env.new_string(kind)?;
    env.call_method(
        res,
        jni_str!("getIdentifier"),
        jni_sig!("(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I"),
        &[
            JValue::Object(&name),
            JValue::Object(&kind),
            JValue::Object(pkg),
        ],
    )?
    .i()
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

fn from_java(env: &mut Env, context: &JObject) -> jni::errors::Result<()> {
    match files_dir(env, context) {
        Ok(dir) => render_or_clear(env, context, &dir),
        Err(_) => {
            env.exception_clear();
            Ok(())
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_promethyxx_oxyshop_ExpiryWidget_refresh<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    context: JObject<'local>,
) {
    env.with_env(|env| from_java(env, &context))
        .resolve::<jni::errors::LogErrorAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_promethyxx_oxyshop_ShoppingWidget_refresh<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    context: JObject<'local>,
) {
    env.with_env(|env| from_java(env, &context))
        .resolve::<jni::errors::LogErrorAndDefault>()
}
