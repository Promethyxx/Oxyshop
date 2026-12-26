# Using Oxyshop

## Screens

| Screen | What it does |
|---|---|
| Menu | Meals of the day, each with a time, a title and a content |
| Stock | Items by category with their quantity and target, search and sorting |
| Shopping | Items below their target; checking one as purchased adds the missing quantity to the stock; it stays listed until the checked items are cleared, so it can be unchecked |
| Wishlist | Wishes with price, shop, style and urgency; a bought item can be added to the stock |
| Config | Profiles, language, synchronization, categories, backups, expiry, notifications, tabs, import/export and reset |

The Menu, Stock, Shopping and Wishlist tabs can each be hidden in Config.

## Stock

- `+` and `−` change the quantity.
- Tap the quantity to type a new one, tap the target to change it.
- Tap an item to manage its expiry dates.
- Long press an item to edit or delete it.
- 🖨 builds a PDF of the whole stock, by category. On Android it opens the print dialog; on desktop it opens in your PDF viewer, to print from there.

## Expiry dates

Dates can be typed as `15.11.2026`, `15.11` or `11.2026` (end of month). On Android, they can also be read with the camera; the image is processed on the device.

A tolerance after the date can be set for all items or for one item. Expired items can be removed from the stock automatically. Where notifications are available, a reminder can be set a number of days before the date.

## Profiles

Each profile has its own data. Profiles can be added, renamed, switched and deleted in Config. Deleting a profile also removes it from the other synchronized devices.

## Data files

Data is stored as JSON.

| Platform | Data folder |
|---|---|
| Windows, Linux | `Documents/oxyshop` |
| macOS | The user's application data folder |
| Android | The private folder of the app |

On Windows, Linux and macOS, another data folder can be set in Config.

The Flatpak can only reach the Documents folder. For a data folder elsewhere, grant it once with `flatpak override --user --filesystem=<folder> io.github.promethyxx.Oxyshop`.

The main profile is stored in `oxyshop.json`, the others in `oxyshop_p_<id>.json`. When local backup is enabled, up to 30 backups per profile are kept in the `backup` folder. With WebDAV backup enabled, the server keeps the 30 most recent too. A backup is made when the app is closed; on Android, at the first start of each day.

## Import and export

- **Export** writes the data of the current profile to a JSON file. On desktop you choose where to save it. On Android it is written to `Download/Oxyshop`.
- **Import** replaces the data of the current profile with a JSON file. On Android it reads `oxyshop-import.json` from the private folder of the app.

## Synchronization

Synchronization is optional. Oxyshop supports Nextcloud, Dropbox, Google Drive, OneDrive and WebDAV, including additional WebDAV servers.

- Nextcloud, Dropbox, Google Drive and OneDrive: sign in through your web browser.
- WebDAV: enter the folder address, user name and password. Plain `http://` is refused, except for a server on the same machine, because the password would not be encrypted.

Changes made on several devices are merged: each one is compared with the data as last synchronized. When the same value was changed on both sides, or one side deleted what the other edited, Oxyshop asks which one to keep. The ⚠️ button at the top reopens the list. Update all your devices together: an older version still replaces the whole file.

Passwords and tokens are kept in the system keystore. If none is available, Oxyshop shows a warning and keeps them unencrypted in its configuration file.

## Reset

Reset erases all the data of the current profile, including in the cloud. A confirmation is asked first.
