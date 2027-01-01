use crate::app::state::App;
use crate::domain::expiry::{to_iso, today};
use crate::domain::reminder::{self, Message, Snapshot};
use jiff::Span;
use std::path::PathBuf;
use windows::ApplicationModel::Package;
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::DateTime;
use windows::UI::Notifications::{
    ScheduledToastNotification, ToastNotification, ToastNotificationManager, ToastNotifier,
};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::core::HSTRING;

const APP_ID: &str = "io.github.promethyxx.Oxyshop";
const HORIZON_DAYS: i64 = 30;
const FILETIME_EPOCH_OFFSET_SECS: i64 = 11_644_473_600;
const TICKS_PER_SEC: i64 = 10_000_000;

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

pub fn apply(app: &App) {
    report(catch_up(app));
    report(reschedule(app));
}

pub fn write_snapshot(app: &App) {
    report(reschedule(app));
}

pub fn settings_changed(app: &App) {
    report(reschedule(app));
}

pub fn test(app: &App) {
    let message = snapshot(app).test_message(today());
    report(show(&message, None));
}

fn report(outcome: Outcome<()>) {
    if let Err(e) = outcome {
        eprintln!("notifications: {e}");
    }
}

fn catch_up(app: &App) -> Outcome<()> {
    let snapshot = snapshot(app);
    let now = jiff::ZonedDateTime::now();
    let date = now.date();
    let dir = PathBuf::from(app.config.data_dir_display());
    if !snapshot.enabled || i32::from(now.hour()) < snapshot.hour || reminder::is_done(&dir, date) {
        return Ok(());
    }
    let Some(message) = snapshot.message(date) else {
        return Ok(());
    };
    let tag = to_iso(date);
    if !in_action_center(&tag).unwrap_or(false) {
        show(&message, Some(&tag))?;
    }
    reminder::mark_done(&dir, date);
    Ok(())
}

fn in_action_center(tag: &str) -> Outcome<bool> {
    let history = ToastNotificationManager::History()?;
    let toasts = if is_packaged() {
        history.GetHistory()?
    } else {
        history.GetHistoryWithId(&HSTRING::from(APP_ID))?
    };
    for index in 0..toasts.Size()? {
        if toasts.GetAt(index)?.Tag()? == tag {
            return Ok(true);
        }
    }
    Ok(false)
}

fn snapshot(app: &App) -> Snapshot {
    Snapshot::new(
        &app.state,
        app.config.prefs.notify_enabled,
        app.config.prefs.notify_days,
        app.config.prefs.notify_hour,
        crate::i18n::locale(),
    )
}

fn is_packaged() -> bool {
    Package::Current().is_ok()
}

fn notifier() -> Outcome<ToastNotifier> {
    if is_packaged() {
        return Ok(ToastNotificationManager::CreateToastNotifier()?);
    }
    let key = windows_registry::CURRENT_USER
        .create(format!(r"Software\Classes\AppUserModelId\{APP_ID}"))?;
    key.set_string("DisplayName", "Oxyshop")?;
    unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(APP_ID))? };
    Ok(ToastNotificationManager::CreateToastNotifierWithId(
        &HSTRING::from(APP_ID),
    )?)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn toast_xml(message: &Message) -> Outcome<XmlDocument> {
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(format!(
        r#"<toast><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text></binding></visual></toast>"#,
        escape(&message.title),
        escape(&message.body)
    )))?;
    Ok(xml)
}

fn show(message: &Message, tag: Option<&str>) -> Outcome<()> {
    let toast = ToastNotification::CreateToastNotification(&toast_xml(message)?)?;
    if let Some(tag) = tag {
        toast.SetTag(&HSTRING::from(tag))?;
    }
    notifier()?.Show(&toast)?;
    Ok(())
}

fn reschedule(app: &App) -> Outcome<()> {
    let notifier = notifier()?;
    let pending = notifier.GetScheduledToastNotifications()?;
    for index in 0..pending.Size()? {
        notifier.RemoveFromSchedule(&pending.GetAt(index)?)?;
    }
    let snapshot = snapshot(app);
    if !snapshot.enabled {
        return Ok(());
    }
    let now = jiff::ZonedDateTime::now();
    for offset in 0..HORIZON_DAYS {
        let date = now.date().checked_add(Span::new().days(offset))?;
        if offset == 0 && i32::from(now.hour()) >= snapshot.hour {
            continue;
        }
        let Some(message) = snapshot.message(date) else {
            continue;
        };
        let at = date
            .at(i8::try_from(snapshot.hour)?, 0, 0, 0)
            .to_zoned_datetime(now.time_zone().clone())?
            .timestamp()
            .as_second();
        let delivery = DateTime {
            universal_time: (at + FILETIME_EPOCH_OFFSET_SECS) * TICKS_PER_SEC,
        };
        let toast = ScheduledToastNotification::CreateScheduledToastNotification(
            &toast_xml(&message)?,
            delivery,
        )?;
        toast.SetTag(&HSTRING::from(to_iso(date)))?;
        notifier.AddToSchedule(&toast)?;
    }
    Ok(())
}
