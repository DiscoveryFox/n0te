# Cloud and backups (maintainers)

n0te can keep a copy of the library in the user's own Google Drive, OneDrive or a folder (iCloud
Drive on the iPad; on a computer a folder another program syncs, n0te using a folder `n0te`
inside it). It serves two things, set per account: **sync** between devices that never meet
directly, and **backups** to go back to after a lost device or an update that broke something.
n0te still runs no server: the cloud is the user's. Files are always sealed, but **end-to-end
protection is off by default** (the key sits in `vault.json`, so whoever has the account can read
the notes); the user switches it on with consent, see "Protection" below.

The code: `crates/cloud` (n0te-cloud), started by the sync engine (`crates/sync`), driven by the
apps with `cloud …` commands (`crates/desktop/src/cloud_ui.rs`, `android/…/CloudSettings.kt`).

## What you have to set up once

Folders and iCloud Drive need nothing. Google Drive and OneDrive need an app registration each;
until their ids are in a build, the settings show those two greyed out.

### Google Drive

1. [Google Cloud console](https://console.cloud.google.com/) → a new project "n0te".
2. APIs & Services → Library → **Google Drive API** → Enable.
3. OAuth consent screen (Google Auth Platform → Branding / Audience / Data access):
   - User type **External**; app name "n0te", support e-mail, the logo (`packaging/n0te.svg` as
     PNG); app home page `https://discoveryfox.github.io/n0te/`, privacy policy
     `https://discoveryfox.github.io/n0te/privacy.html` (docs/privacy.html).
   - Scopes: `.../auth/drive.file` (non-sensitive: n0te sees only the files it made), `openid`,
     `email`, `profile`.
   - **Publish the app** (Audience → "In production"). In "Testing", refresh tokens die after
     7 days and only listed test users can sign in. With only non-sensitive scopes, publishing
     needs no security assessment; Google may ask to verify the brand (the domain of the home
     page: `discoveryfox.github.io` can be verified in Search Console with an HTML file in docs/).
4. Clients → Create client → **Desktop app**, name "n0te". Note the client id and the client
   secret. The same desktop client serves every platform (all of them sign in through a loopback
   address on 127.0.0.1 with PKCE). For a desktop client the "secret" is not secret by design.

### OneDrive (Microsoft)

1. [Microsoft Entra admin center](https://entra.microsoft.com/) → App registrations → New
   registration (a free Azure account gives you a directory to register in).
   - Name "n0te"; supported account types **"Accounts in any organizational directory and
     personal Microsoft accounts"**.
   - Redirect URI: platform **"Public client/native (mobile & desktop)"**, `http://localhost`
     (any port is accepted for localhost).
2. Authentication → "Allow public client flows": **Yes**.
3. API permissions → Microsoft Graph → Delegated: `Files.ReadWrite.AppFolder`, `User.Read`,
   `offline_access`, `openid`, `email`, `profile`. n0te only sees its own folder `Apps/n0te`.
4. Note the **Application (client) id**. There is no secret (public client).

Personal Microsoft accounts work right away. Work and school accounts (a university's Microsoft
365) may need their admin's consent for an unverified publisher, and Microsoft's documentation
disagrees on whether `Files.ReadWrite.AppFolder` works for them at all: test with one before
promising it. Publisher verification (Microsoft Partner Network id) removes the "unverified"
label.

### Putting the ids into builds

- **Releases**: repository settings → Secrets and variables → Actions: variables
  `N0TE_GOOGLE_CLIENT_ID` and `N0TE_ONEDRIVE_CLIENT_ID`, secret `N0TE_GOOGLE_CLIENT_SECRET`.
  `.github/workflows/release.yml` passes them to every build (they are compiled in with
  `option_env!`, see `crates/cloud/src/oauth.rs`).
- **Local builds**: the same three environment variables when building (`make n0te-apk`,
  `cargo build`), or at run time for the laptop's service: environment variables in the
  `n0te-sync` unit, or `~/.config/n0te/cloud-clients.json`:
  ```json
  { "google": { "id": "….apps.googleusercontent.com", "secret": "GOCSPX-…" },
    "onedrive": { "id": "00000000-0000-0000-0000-000000000000" } }
  ```
  The Android and iPad apps read only what was compiled in.

## How it works

### In the cloud

One app folder per account (`n0te/` in My Drive, `Apps/n0te` in OneDrive, the chosen folder):

```text
vault.json                 plain: format, vault id, key id, the vault key sealed with the
                           recovery code's key (or, unprotected, the key itself)
objects/<id>               sealed: a document (Loro snapshot), a blob (PDF, picture) or a head
                           kept by a backup; id = BLAKE3 keyed with the vault key, of the contents
devices/<device>.head      sealed: one device's library as object ids and Loro versions
backups/<unix>-<device>.bak  sealed: a backup = the heads of all devices at that moment
state/<device>.<id>, .all  sealed: everything else of a device, in pieces, and their list
state/<device>.<unix>.old  sealed: the list of an earlier state
```

- Every file has one writer (a device writes only its own head and backups) or never changes
  (objects): no provider needs locks, and a half-done upload never leaves a head pointing at a
  missing object (objects go up first).
- **Sync**: after a quiet moment (20 s) a device uploads changed documents and its head; every
  2 minutes it merges the other heads (Loro merges are idempotent, so what also came by direct
  sync merges to nothing). A device that merged a document and holds exactly that version names
  the uploaded object in its own head instead of uploading its copy.
- **Backups** freeze all heads (no extra upload). Retention thins this device's automatic
  backups (newest per hour / day / week / month for the chosen spans); manual ones stay. A backup
  is taken before an update changes anything (the first start of a new version).
- **When something was changed** (`DocRef::m`): a document that comes from the cloud keeps the time
  it was written at, as its file's and its notebook folder's time, which is what the libraries show.
  Heads of an n0te before 1.0.0-alpha.4 don't say it: the time of their upload counts then, or, for a
  device that comes back, that in its `changes/`.
- **Restore**: as a copy (a new notebook "Titel (Backup …)"), merged (lost or new device:
  everything comes back), or set back in place (Loro's `revert_to`: new operations, so every
  device follows; the backup after it still has what was undone).
- **Configuration**: the Android app hands its settings over as JSON (`AppConfig.kt`, command
  `config`; never tokens, see `HERE` there). It is kept in
  `cloud/config.json` and goes up inside the device's head (`Head::config`), so every backup has
  it. Not an object of its own: the clean-up of an n0te before 1.0.0-alpha.3 deletes objects it
  doesn't know. A backup taken by such a version leaves the configurations out; the devices'
  heads still have them. Laptop, Windows and iPad don't hand theirs over yet.
- **Everything else of a device** (`repo/whole.rs`; Android only so far): `device.key`, `sync/`
  (pairings, invitations, shared notebooks, friends), `trash/`, `changes/`, blobs no notebook in the
  cloud names, and the folders the app adds with the command `whole` (web marks, covers, downloads,
  the browser's history as `device/prefs.json`). Once an hour and with "Jetzt sichern". Beside
  the newest state up to four older ones stay (the first of the last 24 hours, one a day old, one a
  few days old, one a week or two old) and, for a week, the one that was replaced when a device came
  back; they share the pieces that didn't change. What only they need is at most 500 MB, else the
  oldest go; in a full cloud all of them go first. 1.0.0-alpha.3 reads the newest state as before,
  and on a device it runs on it deletes the older ones. Switched off (`set <id> whole off`) it is deleted from the cloud. **Never the
  writers' ids** (`device`, `device.sync`, `device.cloud`): used again on an older state they would
  give operation numbers out twice and break documents.
- **Taking a device's place** (`setup <id> on <device> [unix]`, with the time: an earlier state;
  the notebooks are always the newest): all notebooks first, then the state is
  fetched to `cloud/incoming/`; status `restart` asks the app to start again, and
  `put_in_place` moves everything to its place before anything opens the library. The key makes it
  the same device to its peers, so the old one must not be in use any more. A notebook in the old
  device's trash that another device still has goes to the trash again.
- **A fresh app** (Android `Welcome.kt`): `connect <kind> setup` signs in and the account waits
  (`Account::setup`: nothing goes up or down). `overview` tells the notebooks and
  configurations there are, `config-get <id> <device> [backup]` fetches one, `setup <id> on|off [device]`
  brings the notebooks (or not) and lets the account work; interrupted, it asks again and goes on
  with what is missing (`setup <id> rest`: on without it).
- **Garbage**: once a day objects that no head and no backup needs and that are older than three
  days are deleted; nothing is deleted while any head or backup can't be read.

### Keys and signing in

- The vault key is 32 random bytes; every file is sealed with XChaCha20-Poly1305 (a fresh nonce
  each). A new vault keeps it in the clear in `vault.json` (readable by every n0te version).
- **Protection** (the user's choice, never the default): a consent step ("Ich habe verstanden:
  Ohne Wiederherstellungscode sind alle meine Cloud-Daten verloren"), then `cloud protect <id>
  prepare` makes a **new** key and recovery code (32 base32 characters, 160 bits) and shows it,
  and `cloud protect <id> on` (the user saved it) seals everything again with the new key in the
  background (`repo::Rekey`): copy every needed object under its new name, keep the new heads and
  backups on the device (`cloud/rekey-<account>.json`), then switch `vault.json` (a new vault id,
  the key wrapped by the code, `rekeyed_from` naming the old vault), then write the new heads and
  backups and delete the old objects. Interrupted anywhere, it goes on with the same key; old
  objects go only after the switch. The old key was in the clear, so the old key must not open
  anything any more; copies in the provider's trash or version history may stay readable a while.
  Own devices get the new key over the paired connection (an offer, taken once `vault.json` names
  it); others (and older versions) ask for the new code. `cloud protect <id> off` (asked first in
  the apps) puts the key back in the clear. Vaults made protected by older versions stay
  protected. What the settings call "protected" is read from `vault.json`, and a recovery code a
  device shows must still open it.
- Signing in: OAuth with PKCE and a loopback redirect (`http://127.0.0.1:<port>/` for Google,
  `http://localhost:<port>/` for Microsoft) on every platform. Phones and the iPad come back with
  `n0te://cloud-done` (Android: CloudDoneActivity; iPad: the ASWebAuthenticationSession closes).
- **Sign in once**: accounts (refresh token, vault id and key) go to paired own devices over the
  existing iroh connection (`Live::Cloud`, never to guests), so the laptop and the iPad get the
  tablet's account. Folder accounts stay on their device (a bookmark is device-bound).
- Tokens and keys live in `<library>/cloud/cloud.json`, readable by the user only (like
  `device.key`).

### Testing

- `cargo test -p n0te-cloud`: the store with real libraries (multi-device sync, random runs with
  faults, lost device, rollback, damage, GC), fake Google Drive / Microsoft Graph / OAuth servers on
  127.0.0.1 (never the network), the manager's schedule. `crates/sync/tests/cloud.rs`: two paired
  engines handing over an account and syncing through the cloud.
- `cargo run --profile fast -p n0te-desktop --example cloud_shots -- <dir>`: a real n0te-sync in
  a scratch home with a folder as the cloud, the settings screens photographed, a restore and the
  test mode's record.
- By hand: `n0te-sync cloud status`, `n0te-sync cloud connect folder ~/CloudTest`,
  `n0te-sync cloud backup-now folder-1`, `n0te-sync cloud backups folder-1`.
