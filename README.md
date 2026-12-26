<img src="web/src/lib/assets/logo.svg" alt="" width="96">

# SuperMorphe

A self-hosted server that patches Android apps with [Morphe](https://github.com/MorpheApp) and delivers them to your phones through F-Droid or Obtainium. It checks for new patches and app versions every few hours and rebuilds what changed.

![The Apps page: eight patched apps, each with the patches it was built with and whether it is up to date](docs/apps.png)

## Install

You need Docker with Compose 2.24 or later, and about 2 GB of free RAM for builds.

```sh
git clone https://github.com/mglsj/super_morphe.git
cd super_morphe
docker compose up -d --build
```

Open `http://<your-server>:8080` and create the admin account, or restore a backup.

Then set `BASE_URL` in `compose.yaml` to the address your phones will use, such as `http://192.168.1.10:8080`, and run `docker compose up -d` again. The F-Droid repo links use it.

To skip building the image, use `ghcr.io/mglsj/super_morphe` (amd64 and arm64).

## Use

| Choose the patches | Get the apps |
| --- | --- |
| ![The patch selector for Proton VPN, with search, filters and a checkbox for each patch](docs/patches.png) | ![The public Downloads page, with each app's version, patches and a download button](docs/downloads.png) |

1. **Add a patch source:** the GitHub repository of a set of patches. [morphe-patches.software](https://morphe-patches.software) lists community ones.
2. **Add an app** and choose its patches and version.
3. **Choose where its APK comes from:**
   - **Google Play:** latest version only. Use a spare Google account, because downloading this way can get it locked.
   - **APKPure:** older versions too, no account needed.
   - **Upload:** the app page links to the right APKMirror page for you to download from.
4. **Build.** If it fails, the app's page says why and which APK to upload, if one is missing.
5. **On your phone,** open `http://<your-server>:8080/downloads` and scan the F-Droid or Obtainium QR code. Rebuilds arrive as normal updates.

**Apps with separate ARM builds, such as Facebook:** each architecture needs its own APK. Turn off the ones your phones don't use under **Version and phones**. If you imported the app into Obtainium long ago, turn off **Pick highest version code** and **Try selecting suggested version code** there.

To get notifications or connect an AI agent, see [Notifications and agent access](docs/activity.md).

## Back up your keys

Android only installs updates signed with the same key. If you lose it, you have to reinstall every app.

- **Settings → Backup** downloads everything except APKs in one encrypted file. Restore it from the setup page of a new server.
- **Settings → Signing keys** downloads the keys, or lets you use your own.
- If you copy the data volume instead, include `secret.key`.

## Update

```sh
git pull
docker compose up -d --build
```

If you installed it as SuperMorph, its old name, run `docker compose down` first. Don't add `-v`, which deletes your data, and don't rename the folder, because the data volume is named after it.

## Fix problems

- **Forgot the password:** set a new one, which also signs out every session.

  ```sh
  docker compose exec -e SUPERMORPHE_NEW_PASSWORD='new-password' supermorphe supermorphe reset-admin
  ```

- **Build runs out of memory:** raise `JAVA_MEMORY`.
- **Builds fail after a Morphe Desktop update:** go back to an earlier version under **Settings → Patcher version**.
- **GitHub rate limit:** set `GITHUB_TOKEN`.

## Configuration

Most settings are in the web UI. Set these in `compose.yaml`, and put secrets in a `.env` file next to it.

| Variable | Default | Purpose |
| --- | --- | --- |
| `BASE_URL` | – | Address your phones use; `https://` turns on secure cookies |
| `SECRET_KEY` | `data/secret.key` | Encrypts stored passwords and tokens |
| `GITHUB_TOKEN` | – | Lifts GitHub's limit of 60 requests an hour |
| `JAVA_MEMORY` | `2g` | Memory for a build |
| `BUILD_TIMEOUT_MINUTES` | `30` | Stops builds that run longer |
| `ADMIN_USERNAME`, `ADMIN_PASSWORD` | `admin`, – | Create the admin on first start (`ADMIN_PASSWORD_FILE` also works) |
| `KEYSTORE_PASSWORD` | random | Password for the signing keystore the first build creates |
| `MORPHE_DESKTOP_JAR` | – | Uses this patcher file and turns off its updates |
| `S3_BUCKET`, `S3_REGION`, `S3_ENDPOINT`, `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY`, `S3_PREFIX` | – | Keep files in S3, MinIO or R2 instead of the data volume |

Behind a reverse proxy on the same machine, change the port mapping to `127.0.0.1:8080:8080`.

## Development

See [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).

## License

[MIT](LICENSE). Not affiliated with Morphe or the apps it patches. Patch only apps you're entitled to use, and follow the terms of the stores you download from.
