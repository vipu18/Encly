# Encly Rust 0.2 • Linux preview

This branch contains a native egui and wgpu client. The Kotlin app and its data stay separate. Use test data until you have verified backups on your own devices. This preview has not been independently audited.

## Run on CachyOS

Download the **Encly-Rust-Linux** artifact from a successful [Rust Linux build](https://github.com/vipu18/Encly/actions?query=branch%3Arust-egui). Extract the ZIP and run the following commands in the extracted directory.

```bash
sudo pacman -S --needed libsecret libxkbcommon-x11 fuse2
sha256sum -c Encly-Rust-x86_64.AppImage.sha256
chmod +x Encly-Rust-x86_64.AppImage
./Encly-Rust-x86_64.AppImage
```

Use an unlocked Secret Service provider such as KWallet or GNOME Keyring. The app calls /usr/bin/secret-tool. It needs a Vulkan or compatible graphics driver, OpenSSL 3 and a recent glibc. If FUSE is unavailable, try --appimage-extract-and-run. The default WGPU_POWER_PREF is low. Driver selection determines which GPU actually runs.

## Protect your data

* Back up a 0.1 Rust vault **before** approving one-way conversion. The older app cannot open converted files. The new client verifies the SQLCipher copy before switching metadata. Keep the entire encly-rust directory together. By default it lives under ~/.local/share, or XDG_DATA_HOME if set.
* Each database has a random 256-bit key. The key is wrapped with AES-256-GCM using an Argon2id key derived from the passphrase and a device secret stored through Secret Service. Parameters are 64 MiB, three passes, one lane. The encrypted SQLCipher database holds a JSON snapshot. An edit rewrites the snapshot. Vault and encrypted backup sizes are limited to 64 MiB.
* Losing the keyring or passphrase can lock you out. Enrol a local **Recovery** phrase in Settings and store it separately. This phrase can reset local access even if the keyring is replaced. Recovery resets emergency credentials and disconnects any decoy. Export the decoy first if you need its contents.
* Export encrypted copies regularly. Backup words open only the corresponding files unless the same words were separately enrolled for local recovery. Keep a copy of the words offline and verify the backup by restoring into an empty vault. Export credentials and application settings do not replace local access configuration.
* A **decoy** opens an independent database. Local inspection can reveal its existence. Disabling its credential makes the decoy inaccessible. Change its password while signed into it.
* **Emergency wipe is disabled by default.** Once configured, entering that passphrase at login immediately deletes both local vaults without another prompt. It leaves exported backups, filesystem snapshots, other apps and any remaining copies outside this directory untouched. Deletion cannot guarantee physical erasure.
* A short retry delay slows repeated wrong logins. The delay file is local and removable. Idle locking and focus loss locking are configurable. The app also watches D-Bus lock and sleep signals where available. Save errors pause locking, so resolve them before leaving your computer. Privacy mode masks an unfocused window. KDE and X11 may still capture a foreground window. Clipboard clearing checks that copied text is unchanged after 60 seconds, on lock and on exit. Clipboard histories, other clients, swap and process memory can retain copies.

## Editor and interchange

Use the left sidebar for notes, tasks, tags, archive, trash, backups and settings. Notes moved to trash in this build expire after 28 days on next unlock. Existing trash entries without a timestamp are retained. Task deletion is permanent after confirmation.

The Markdown editor has insertion shortcuts, search highlighting, preview, colour, size and spacing controls. Tags support multi-tag notes and single-category tasks. Tasks support priorities and subtasks. Settings include five palettes, three fonts and translated navigation. Some controls remain in English. Arabic shaping and right-to-left layout are incomplete.

The encrypted interchange format targets schema 6. Unchanged imported block records are preserved. Edited content maps headings, checklist entries, quotes and separators to blocks. Other Markdown may appear as plain text on Android. This is a Markdown editor, not an exact replica of the Compose block editor. Verify complex notes before migrating.

Under Backup, use absolute paths. Decrypted imports support Markdown, plain text, Keep JSON, simple Standard Notes JSON and Markdown exports from Joplin and Notesnook, including ZIP. This is text import only. Attachments, JEX archives, encrypted third-party exports, folder structures and rich metadata are unsupported. Imports add new notes and may duplicate existing entries. Maximum import is 16 MiB, 2,000 archive entries and 5,000 notes. Plaintext .md and .zip exports require reauthentication. ZIP exports separate note files. Markdown exports summarize notes and tasks. Neither is an encrypted recovery file.

## Optional updates

The editor does not contact a server. The separate Linux helper uses an authenticated GitHub CLI, systemd user timers, unzip and sha256sum. Opting in trusts successful push builds of vipu18/Encly on rust-egui. These are unsigned preview artifacts. Checksums verify the download against GitHub's digest. Review update.sh before enabling it.

From the rust directory, use the following commands individually.

| Command | Effect |
| --- | --- |
| `bash update.sh check` | Look up the most recent successful build |
| `bash update.sh install` | Fetch it into ~/.local/bin/Encly-Rust-x86_64.AppImage |
| `bash update.sh enable` | Install a daily user timer for that copy |
| `bash update.sh disable` | Stop and disable the timer |

## Develop and verify

Run cargo test --locked --release and cargo run --locked --release in rust/. Build from the full repository because the fonts are shared. CI runs the extra tests with a disposable Secret Service and a synthetic backup exchanged through the Kotlin codec. The workflow also starts the extracted package under Xvfb. No live user data is needed. The workflow installs the packaging tools and uses gh to fetch the AppImage runtime.

