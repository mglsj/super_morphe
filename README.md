<img src="web/src/lib/assets/logo.svg" alt="" width="96">

# SuperMorphe

SuperMorphe is a server you run yourself. It patches Android apps with [Morphe](https://github.com/MorpheApp) and delivers them to your phones through F-Droid or Obtainium. By default, it checks for new patches and app versions every 6 hours and rebuilds the apps that changed.

![The Apps page with eight patched apps, the patches each was built with and whether it is up to date](docs/apps.png)

## Features

- **Patch selector.** Search an app's patches, set their options, and save different selections as profiles.
- **Automatic rebuilds.** A new patch release or app version starts a build. You can turn this off.
- **Phone updates.** Your phones get rebuilds from a signed F-Droid repo or through Obtainium. You set up either one with a QR code.
- **APK downloads.** The server gets original APKs from Google Play or APKPure. You can also upload them.
- **Build logs.** You can watch a build live. If an APK is missing, the app's page names the version and architecture to upload.
- **Signature check.** The server refuses an APK whose signing key differs from the app's earlier ones.
- **Encrypted backups.** One zip file holds your settings and signing keys.
- **Notifications.** The server tells you about failed builds, missing APKs and updates.
- **MCP server.** AI agents can check builds, read logs and start rebuilds. It is off by default, and you choose the permissions of each token. See [how to connect a client](docs/activity.md#connect-an-mcp-client).

## Install

You need Docker with Compose 2.24 or later, and about 2 GB of free RAM for builds.

1. Download and start the server.

   ```sh
   git clone https://github.com/mglsj/super_morphe.git
   cd super_morphe
   docker compose up -d --build
   ```

2. Open `http://<your-server>:8080` and create the admin account, or restore a backup.
3. In `compose.yaml`, set `BASE_URL` to the address your phones will use, such as `http://192.168.1.10:8080`. The F-Droid repo links use this address.
4. Run `docker compose up -d` again.

If you don't want to build the image, use `ghcr.io/mglsj/super_morphe`. It runs on amd64 and arm64.

## Use

| Choose the patches | Get the apps |
| --- | --- |
| ![The patch selector for Proton VPN, with search, filters and a checkbox for each patch](docs/patches.png) | ![The public Downloads page, with each app's version, patches and a download button](docs/downloads.png) |

1. Add a patch source, which is a GitHub repository of patches. [morphe-patches.software](https://morphe-patches.software) lists community sources.
2. Add an app, then choose its patches and version.
3. Choose where the app's original APK comes from.
   - Google Play has only the latest version. Use a spare Google account, because Google can lock an account used this way.
   - APKPure also has older versions and needs no account.
   - To upload an APK yourself, follow the APKMirror link on the app's page and download the file there.
4. Press **Build**. If the build fails, the app's page shows the reason.
5. On your phone, open `http://<your-server>:8080/downloads` and scan the F-Droid or Obtainium QR code. Your phone then gets rebuilds as normal updates.

Some apps, such as Facebook, have a separate APK for each ARM architecture. Under **Version and phones**, turn off the architectures your phones don't use. If you added such an app to Obtainium with an older version of SuperMorphe, turn off **Pick highest version code** and **Try selecting suggested version code** in Obtainium.

## Back up your keys

Android installs an update only if it is signed with the same key as the installed app. If you lose the key, you have to reinstall every app.

- **Settings → Backup** downloads an encrypted zip of everything except the APKs. You can restore it on the setup page of a new server.
- **Settings → Signing keys** downloads the keys. You can also upload your own.
- If you copy the data volume instead, include `secret.key`.

## Update

```sh
git pull
docker compose up -d --build
```

The app was called SuperMorph before. If you installed it under that name, run `docker compose down` before you update. Do not add `-v`, because it deletes your data. Do not rename the folder, because Docker names the data volume after it.

## Fix problems

If you forgot the password, set a new one. This also signs out every session.

```sh
docker compose exec -e SUPERMORPHE_NEW_PASSWORD='new-password' supermorphe supermorphe reset-admin
```

If a build runs out of memory, raise the memory under **Settings → Build limits**.

If builds fail after a Morphe Desktop update, choose an earlier version under **Settings → Patcher version**.

If GitHub limits your requests, set `GITHUB_TOKEN`.

## Configuration

You can change most settings in the web UI. Set the variables below in `compose.yaml`. Put secrets in a `.env` file next to it.

| Variable | Default | Purpose |
| --- | --- | --- |
| `BASE_URL` | not set | The address your phones use. An `https://` address turns on secure cookies. |
| `SECRET_KEY` | `data/secret.key` | Encrypts stored passwords and tokens. |
| `GITHUB_TOKEN` | not set | Raises GitHub's limit of 60 requests an hour. |
| `JAVA_MEMORY` | `2g` | Sets the memory for a build. |
| `BUILD_TIMEOUT_MINUTES` | `30` | Stops builds that run longer. |
| `ADMIN_USERNAME` | `admin` | Names the admin account created on first start. |
| `ADMIN_PASSWORD` | not set | Creates the admin account on first start. `ADMIN_PASSWORD_FILE` reads it from a file. |
| `KEYSTORE_PASSWORD` | random | Protects the signing keystore that the first build creates. |
| `MORPHE_DESKTOP_JAR` | not set | Uses this patcher file and turns off patcher updates. |
| `S3_BUCKET`, `S3_REGION`, `S3_ENDPOINT`, `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY`, `S3_PREFIX` | not set | Store files in S3, MinIO or R2 instead of the data volume. |

If you use a reverse proxy on the same machine, change the port mapping to `127.0.0.1:8080:8080`.

## Development

See [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).

## License

SuperMorphe uses the [MIT license](LICENSE). It is not affiliated with Morphe or the apps it patches. Patch only apps you are entitled to use, and follow the terms of the stores you download from.
