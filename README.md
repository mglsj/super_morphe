<img src="web/src/lib/assets/logo.svg" alt="" width="96">

# SuperMorphe

Your own server for patched Android apps. It downloads an app's APK, patches it with [Morphe](https://github.com/MorpheApp), and hands the result to your phones as normal app updates. New patch release or new app version? It rebuilds on its own.

![The Apps page: eight patched apps, each with the patches it was built with and whether it is up to date](docs/apps.png)

- **Pick patches your way.** A full patch selector with options, per-app build profiles and live build logs.
- **Updates on your phone.** A signed F-Droid repo (F-Droid, Droid-ify, Neo Store) and Obtainium support, both with QR codes.
- **Stays current.** Checks for new patches and app versions every few hours and rebuilds what changed.
- **Says what it needs.** A failed build shows on the Apps page and on the app's own page. When no store has the right APK, it names the exact version, version code and architecture to upload.
- **[Notifications and MCP](docs/activity.md).** Follow build failures, missing APKs and updates. Optionally grant agents scoped access to diagnostics and build actions.
- **Yours to keep.** One admin account, encrypted secrets, exportable signing keys, one-file backup and restore.

## Quick start

You need Docker with Compose 2.24 or later and about 2 GB of free RAM for builds.

```sh
git clone https://github.com/mglsj/super_morphe.git
cd super_morphe
docker compose up -d --build
```

Open `http://<your-server>:8080`, create the admin account (or restore a backup), and you're in. Compose builds the image itself; images for amd64 and arm64 are also published to `ghcr.io/mglsj/super_morphe`, if you'd rather pull one.

Everything lives in the `data` volume: database, signing keys, APKs and builds.

### Make it reachable from your phone

Set `BASE_URL` to the address your phones will use (for example `http://192.168.1.10:8080` or `https://morph.example.com`) in `compose.yaml`. It ends up in the F-Droid repo links, and `https://` turns on secure cookies. Behind a reverse proxy, change the port mapping to `127.0.0.1:8080:8080` and proxy to it.

### Settings in `.env`

Put secrets in a `.env` file next to `compose.yaml` (it is git-ignored):

```sh
SECRET_KEY=a-long-random-string   # encrypts stored passwords and tokens
GITHUB_TOKEN=ghp_...              # lifts GitHub's 60 requests/hour limit
```

Without `SECRET_KEY` a key file is created in the data volume; keep it with the data.

## Using it

| Choose the patches | Get the apps |
| --- | --- |
| ![The patch selector for Proton VPN, with search, filters and a checkbox for each patch](docs/patches.png) | ![The public Downloads page, with each app's version, patches and a download button](docs/downloads.png) |

1. **Patch sources:** add the GitHub repository of a set of patches. [morphe-patches.software](https://morphe-patches.software) lists community ones. After adding one you see what it is and which apps it covers, and tick the apps to use it for (later: **Choose apps**). Sources that were archived, deleted or not updated for 30 days get a warning.
2. **Apps:** add an app and choose a profile (which patches, which version).
3. **APK source:** upload the APK yourself, or let the server fetch it from Google Play (latest version only, needs a spare Google account) or APKPure (older versions too). APKMirror isn't fetched automatically; the app page links to the exact build's page, so you can download it there and upload it here. The server gets that page from the link service the Morphe app uses (`api.morphe.software`), which sees the package, version and architecture you open; builds it doesn't know open APKMirror's search instead. App icons come from Google Play's public pages, or from APKPure for apps that aren't there, whichever source you use, and need no account.
4. **Build.** Watch the log live. Finished builds appear on the public **Downloads** page (`/downloads`), with the patches and repositories each was made from.
5. **On your phone:** open `/downloads`, scan a QR code, and add the F-Droid repo or the Obtainium import. Rebuilds show up as ordinary updates.

The first APK of an app records its signing certificate; later APKs signed with a different key are refused, so a tampered mirror download can't slip in.

### Morphe Desktop updates

Scheduled checks, **Check now**, and opening **Settings** download and activate new stable Morphe Desktop releases. If a download fails, builds keep using the current JAR and the next check retries. Use **Settings → Patcher version → Use this** to roll back until a newer release arrives. Set `MORPHE_DESKTOP_JAR` to a fixed JAR path to disable automatic updates.

### Facebook and other apps with separate ARM builds

When the selected patches specify distinct ARM64 and ARMv7 version codes, **Build** queues one job per enabled ARM architecture. Use the profile's Build button without choosing a specific APK. Each job checks stored files and then the configured stores for its exact code. If a store lacks one build, the other can still publish. The app's page then says which one is missing: upload it from APKMirror and press **Try again**, or let the next automatic check retry it. If none of your phones need that architecture, turn it off under **Version and phones**.

Automatic checks queue a build only when its exact APK is stored or offered by a store; otherwise a notification names the version code that is missing. A stored APK of the right version but the wrong code is never used for patches that need a specific one.

Both signed APKs appear under one package in the F-Droid repo. For an existing Obtainium import, turn off **Pick highest version code** and **Try selecting suggested version code** so Obtainium can compare architectures within the latest version name. New imports already use those settings.

## Back up your keys

Android only installs an update signed with the same key as the installed app, so lose the key and every app must be reinstalled.

- **Settings → Backup** downloads a zip encrypted with a passphrase: database, keystores, patch bundles and options. APKs aren't included; they are downloaded and built again. Restore it from the setup page of a new server.
- **Settings → Signing keys** lets you download each keystore, or bring your own (PKCS12, JKS or BKS).
- If you copy the data directory instead of using backups, include `secret.key` unless you set `SECRET_KEY`.

## Configuration

Most things are set in the web UI. These environment variables are for bootstrapping:

| Variable | Default | Purpose |
|---|---|---|
| `BASE_URL` | – | Public URL used in repo links; `https://` turns on secure cookies |
| `SECRET_KEY` | `data/secret.key` | Encrypts passwords and tokens in the database |
| `GITHUB_TOKEN` | – | Avoids GitHub's anonymous rate limit |
| `JAVA_MEMORY` | `2g` | Java heap for a build; raise it for big apps |
| `BUILD_TIMEOUT_MINUTES` | `30` | Stops builds that run longer |
| `ADMIN_USERNAME` / `ADMIN_PASSWORD` | `admin` / – | Create the admin on first start, skipping the setup page (`ADMIN_PASSWORD_FILE` also works) |
| `KEYSTORE_PASSWORD` | random | Password for the signing keystore the first build creates |
| `S3_BUCKET`, `S3_REGION`, `S3_ENDPOINT`, `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY`, `S3_PREFIX` | – | Keep files in S3, MinIO or R2 instead of the data volume |
| `DATA_DIR`, `BIND` | `/data`, `0.0.0.0:8080` | Already set in the image |

Old builds are pruned automatically (Settings → Build limits; default is the last 5 per profile).

## Maintenance

**Update:**

```sh
git pull
docker compose up -d --build
```

**Coming from SuperMorph?** That was this app's name before. Your data, signing keys, tokens and backups keep working. Stop the old container first, because the service is now called `supermorphe`:

```sh
docker compose down   # without -v, which would delete your data
git pull
docker compose up -d --build
```

Keep the folder you cloned into: Compose names the data volume after it. If you pull the image instead, change it to `ghcr.io/mglsj/super_morphe`.

**Locked out?** Set a new admin password (this also ends all sessions):

```sh
docker compose exec -e SUPERMORPHE_NEW_PASSWORD='new-password' supermorphe supermorphe reset-admin
```

**Build failed?** The app's page shows the reason at the top, with a button to try again; the log on the build page has the details. The usual causes are no APK for the target version (upload one), too little memory (`JAVA_MEMORY`), or a patch bundle that doesn't support that app version yet.

## Development

See [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) and the design notes in [docs/PLAN.md](docs/PLAN.md).

## License

[MIT](LICENSE)

## Disclaimer

SuperMorphe is not affiliated with Morphe or any app it patches. Patch only apps you're entitled to use, and follow the terms of the stores and services you fetch from. Using a Google account for downloads can get that account locked.
