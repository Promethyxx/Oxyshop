# Privacy Policy – Oxyshop

Last updated: 2026-12-21

The developer of Oxyshop (Promethyxx) does not collect, receive, sell or share any personal data. Oxyshop has no account, no analytics, no telemetry, no advertising and no server operated by the developer.

Oxyshop is a stock, shopping, meal and expiry date app.

## Data stored on your device

Your products, shopping lists, meals, expiry dates, settings and local backups are stored on your device.

Passwords and access tokens for the sync services below are stored in the system keystore (Windows Credential Manager, the Secret Service on Linux, the Android keystore). If no keystore is available, Oxyshop warns you and keeps them in its local configuration file, unencrypted.

## Network connections

Oxyshop only connects to the network if you set up a sync service. Your data and backups are then sent to the service **you** choose, with the account **you** signed in to. The developer has no access to it, and its own privacy policy applies.

- **WebDAV and Nextcloud**: data is sent to the server whose address you entered. A plain `http://` address is refused, except for a server on the same machine.
- **Dropbox**: Oxyshop reads and writes only its own folder (`Apps/Oxyshop`) in your Dropbox.
- **OneDrive**: Oxyshop uses the `Files.ReadWrite.AppFolder` permission. It can only read and write its own folder (`Apps`) in your OneDrive, and it cannot see any other file.
- **Google Drive**: Oxyshop uses the `drive.appdata` permission. It can only read and write its own hidden application data folder, and it cannot see any other file in your Drive.

Sign-in happens in your web browser. Oxyshop never sees your Dropbox, Google or Microsoft password, only an access token that you can revoke at any time in your account's security settings.

## Google user data

Oxyshop's use of information received from Google APIs adheres to the [Google API Services User Data Policy](https://developers.google.com/terms/api-services-user-data-policy), including the Limited Use requirements. The data Oxyshop stores in your Google Drive is only your own Oxyshop data file. It is used only to synchronise the app between your devices. It is not transferred to anyone, not used for advertising, and not read by any person.

## Permissions

- **Camera** (Android): used only to read an expiry date. Images are processed on your device and are neither saved nor sent anywhere.
- **Notifications**: expiry reminders are created on your device.

## Deleting your data

On Windows and Linux, Oxyshop keeps its data in the `oxyshop` folder of your documents, which stays after uninstalling: delete that folder yourself. If your documents are synchronized (OneDrive for example), a copy goes there. On macOS, remove the app's data folder; on Android, uninstall the app. Files synced to a service must be deleted there: the WebDAV or Nextcloud folder, the `Apps/Oxyshop` folder in Dropbox, or, for Google Drive, the app's data through your Google Account under Security > Third-party access.

## Contact

Questions: https://github.com/Promethyxx/Oxyshop/issues
