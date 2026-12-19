#!/usr/bin/env bash
# Explicitly opt-in helper for GitHub Actions builds. The editor never runs this.
set -euo pipefail
umask 077
repo=vipu18/Encly
target="$HOME/.local/bin"
units="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
case "${1:-check}" in
  enable)
    mkdir -p "$target" "$units"
    install -m 700 "$0" "$target/encly-preview-update"
    cat > "$units/encly-preview.service" <<'UNIT'
[Unit]
Description=Fetch a tested Encly Rust preview
[Service]
Type=oneshot
ExecStart=%h/.local/bin/encly-preview-update install
UNIT
    cat > "$units/encly-preview.timer" <<'UNIT'
[Unit]
Description=Check for Encly preview updates daily
[Timer]
OnCalendar=daily
RandomizedDelaySec=1h
Persistent=true
[Install]
WantedBy=timers.target
UNIT
    systemctl --user daemon-reload
    systemctl --user enable --now encly-preview.timer
    exit 0;;
  disable) systemctl --user disable --now encly-preview.timer; exit 0;;
  check|install) ;;
  *) echo 'Usage: bash update.sh [check|install|enable|disable]' >&2; exit 2;;
esac
run=$(gh api "repos/$repo/actions/runs?branch=rust-egui&event=push&status=success&per_page=30" --jq '.workflow_runs | map(select(.path==".github/workflows/rust-linux.yml")) | .[0].id')
[[ "$run" =~ ^[0-9]+$ ]]
file=Encly-Rust-x86_64.AppImage
echo "Latest successful build https://github.com/$repo/actions/runs/$run"
[[ "${1:-check}" == install ]] || exit 0
mkdir -p "$target"
if [[ -f "$target/$file" && -f "$target/.$file.run" && $(cat "$target/.$file.run") == "$run" ]]; then exit 0; fi
tmp=$(mktemp -d "$target/.encly-XXXXXX")
trap 'rm -rf "$tmp"' EXIT
cd "$tmp"
artifact=$(gh api "repos/$repo/actions/runs/$run/artifacts" --jq '.artifacts[]|select(.name=="Encly-Rust-Linux" and .expired==false)|[.id,.digest]|@tsv')
read -r id digest <<< "$artifact"
[[ $id =~ ^[0-9]+$ && $digest =~ ^sha256:[a-f0-9]{64}$ ]]
gh api "repos/$repo/actions/artifacts/$id/zip" > bundle.zip
echo "${digest#sha256:}  bundle.zip" | sha256sum -c -
unzip -p bundle.zip "$file" > "$file"
sum=$(unzip -p bundle.zip "$file.sha256" | awk 'NR==1{print $1}')
[[ $sum =~ ^[0-9a-f]{64}$ ]]
echo "$sum  $file" | sha256sum -c -
chmod 700 "$file"
mv -T "$file" "$target/$file"
echo "$run" > "$target/.$file.run"

