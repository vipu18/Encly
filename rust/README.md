# Encly Rust preview

This Linux x86-64 client uses egui and wgpu. It runs without Java. The original Kotlin app and its vault are separate. Use test data until you have checked recovery on your devices.

## Run

Download the Encly-Rust-Linux artifact from a successful Rust Linux run on the rust-egui branch. Extract the ZIP, then run

```sh
sha256sum -c Encly-Rust-x86_64.AppImage.sha256
chmod +x Encly-Rust-x86_64.AppImage
./Encly-Rust-x86_64.AppImage
```

On CachyOS install libsecret, libxkbcommon-x11, fuse2 and a working Vulkan driver such as vulkan-radeon for AMD. Enable a Secret Service provider such as KWallet in your desktop session. The client calls /usr/bin/secret-tool. Without FUSE, try the AppImage argument --appimage-extract-and-run.

The default WGPU_POWER_PREF is low. This is an adapter preference. The driver chooses the GPU. Set WGPU_POWER_PREF=high to override it.

## Data and recovery

The client saves an encrypted JSON snapshot at $XDG_DATA_HOME/encly-rust/vault.bin (normally ~/.local/share/encly-rust/vault.bin). Saves rewrite the entire snapshot by atomic rename. Maximum file size is 64 MiB. Each vault uses a random salt and a separate keyring secret. Argon2id derives an AES-256-GCM key from the passphrase and keyring secret using 64 MiB, three passes and one lane. A fresh random nonce protects each save. Keep the keyring available. Both the passphrase and keyring entry are required to open this file.

Under Backups, generate and record a 12-word phrase, choose a new absolute .enclybak path and export. Keep the words separate. They restore that backup only. Test restoration in an empty Rust vault before relying on it. Backups are manual. Markdown exports are readable by anyone with access to the file.

Schema 6 interchange is experimental. Tests cover a synthetic Python-generated file, not an Android device round trip. Older schemas are unsupported. Tags, subtasks and settings are carried in the encrypted JSON but have no dedicated controls. The Markdown export is a readable summary and cannot restore the vault.

The app restarts on manual lock or after five minutes without keyboard, click or scroll input. Failed writes pause locking to avoid discarding edits. Desktop session lock events, capture protection, duress modes, secure clipboard handling and complete memory wiping are outside this preview. The implementation has not been independently audited.

## Development

```sh
cd rust
cargo test --locked --release
cargo run --locked --release
```

The workflow runs the extra keyring test in an isolated D-Bus session and checks startup under Xvfb. Run bash rust/package.sh from the repository root after a release build in a clean workspace with squashfs-tools, curl, jq and Xvfb. The packaging step downloads the AppImage runtime and checks its published digest.
