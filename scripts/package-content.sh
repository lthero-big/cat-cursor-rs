#!/usr/bin/env bash
# 输入目录、内容版本、最低程序版本、仓库外的私钥、输出目录
set -euo pipefail
[[ $# == 5 ]] || { echo "用法：$0 DIR VERSION MINIMUM KEY OUT" >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cargo run -j4 --locked -p cat-cursor --example package_content -- "$1" "$2" "$3" "$work/content.paw" "$work/items"
scripts/package-update.sh --app deskpaw-content --version "$2" --minimum "$3" --inventory "$work/items" --exe "$work/content.paw" --key "$4" --out "$5"
