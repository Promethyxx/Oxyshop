use crate::expiry::today;
use crate::reminder::{Message, Snapshot};
use crate::state::App;
use jiff::Span;
use windows::core::HSTRING;
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::DateTime;
use windows::UI::Notifications::{
    ScheduledToastNotification, ToastNotification, ToastNotificationManager, ToastNotifier,
};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;

const APP_ID: &str = "io.github.promethyxx.Oxyshop";
const HORIZON_DAYS: i64 = 30;
const FILETIME_EPOCH_OFFSET_SECS: i64 = 11_644_473_600;
const TICKS_PER_SEC: i64 = 10_000_000;

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

pub fn apply(app: &App) {
    if let Err(e) = reschedule(app) {
        eprintln!("notifications: {e}");
    }
}

pub fn write_snapshot(app: &App) {
    apply(app);
}

pub fn settings_changed(app: &App) {
    apply(app);
}

pub fn test(app: &App) {
    let message = snapshot(app).test_message(today());
    if let Err(e) = show(&message) {
        eprintln!("notifications: {e}");
    }
}

fn snapshot(app: &App) -> Snapshot {
    Snapshot::new(
        &app.state,
        app.config.notify_enabled,
        app.config.notify_days,
        app.config.notify_hour,
        app.lang_en,
    )
}

fn notifier() -> Outcome<ToastNotifier> {
    let key = windows_registry::CURRENT_USER
        .create(format!(r"Software\Classes\AppUserModelId\{APP_ID}"))?;
    key.set_string("DisplayName", "Oxyshop")?;
    unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(APP_ID))? };
    Ok(ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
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

fn show(message: &Message) -> Outcome<()> {
    let toast = ToastNotification::CreateToastNotification(&toast_xml(message)?)?;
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
        let Some(message) = snapshot.message(date) else { continue };
        let at = date
            .at(i8::try_from(snapshot.hour)?, 0, 0, 0)
            .to_zoned_datetime(now.time_zone().clone())?
            .timestamp()
            .as_second();
        let delivery = DateTime {
            universal_time: (at + FILETIME_EPOCH_OFFSET_SECS) * TICKS_PER_SEC,
        };
        let toast = ScheduledToastNotification::CreateScheduledToastNotification(&toast_xml(&message)?, delivery)?;
        notifier.AddToSchedule(&toast)?;
    }
    Ok(())
}
