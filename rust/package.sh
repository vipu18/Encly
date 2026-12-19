#!/bin/bash
set -euo pipefail
mkdir AppDir
cp rust/target/release/encly-rust AppDir/AppRun
cp desktopApp/packaging/icons/icon.png AppDir/encly-rust.png
cp LICENSE AppDir/
cp -r licenses/fonts AppDir/font-licenses
cat > AppDir/encly-rust.desktop <<'EOF'
[Desktop Entry]
Name=Encly Rust
Exec=AppRun
Icon=encly-rust
Type=Application
Categories=Office;
EOF
gh api repos/AppImage/type2-runtime/releases/tags/continuous > runtime.json
asset=$(jq -er '.assets[]|select(.name=="runtime-x86_64")|.id' runtime.json)
gh api -H 'Accept: application/octet-stream' "repos/AppImage/type2-runtime/releases/assets/$asset" > runtime
jq -er '.assets[]|select(.name=="runtime-x86_64")|.digest|sub("^sha256:";"") + "  runtime"' runtime.json | sha256sum -c -
mksquashfs AppDir payload -noappend -all-root -comp gzip -no-progress
file=Encly-Rust-x86_64.AppImage
cat runtime payload > "$file"
chmod +x "$file"
sha256sum "$file" > "$file.sha256"
./"$file" --appimage-extract >/dev/null
cmp AppDir/AppRun squashfs-root/AppRun
rc=0
timeout 10s xvfb-run -a ./squashfs-root/AppRun || rc=$?
test "$rc" = 124

