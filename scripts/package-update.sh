#!/usr/bin/env bash
# 给已编译好的程序生成签名的更新文件。只需要 bash 和 OpenSSL 3。
#
#   openssl genpkey -algorithm ed25519 -out <仓库外的路径>/update.pem    生成私钥（只做一次）
#   scripts/package-update.sh --key <私钥> --public-key                 输出公钥，填进程序
#   scripts/package-update.sh --key <私钥> --app <标识> --version <x.y.z> --exe <文件> --out <目录>
#
# 把输出目录里的两个文件都传到同一个 Release。脚本不联网，不发布。
set -euo pipefail

die() { echo "错误：$*" >&2; exit 1; }

inventory= key= app= version= exe= out= minimum= show_public=
while (($#)); do
  case $1 in
    --public-key) show_public=1; shift ;;
    --inventory|--key|--app|--version|--exe|--out|--minimum) (($# >= 2)) || die "$1 缺少参数"; declare "${1#--}=$2"; shift 2 ;;
    *) die "未知参数 $1" ;;
  esac
done

[[ -f $key ]] || die "找不到私钥，用 --key 指定"
key=$(realpath -- "$key")
if git -C "$(dirname -- "$key")" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  die "私钥不能放在 git 仓库里"
fi
# Windows 的 Git Bash 读不出真实权限，跳过
[[ $(uname -s) == MINGW* || $(stat -c %a -- "$key") == ?00 ]] || die "私钥只能由本人读取，请先 chmod 600"

hex() { od -An -v -tx1 | tr -d ' \n'; }

public=$(openssl pkey -in "$key" -pubout -outform DER | tail -c 32 | hex)
[[ $(openssl pkey -in "$key" -noout -text) == ED25519* ]] || die "私钥不是 Ed25519"
if [[ $show_public ]]; then echo "$public"; exit; fi

[[ $app =~ ^[A-Za-z0-9][A-Za-z0-9_-]*$ ]] || die "--app 只能包含字母、数字、- 和 _"
[[ $version =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] || die "--version 应为 x.y.z"
[[ -s $exe ]] || die "找不到程序文件，用 --exe 指定"
[[ $out ]] || die "用 --out 指定输出目录"

mkdir -p -- "$out"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

file=$app-$version.exe
manifest=update.manifest
extra=
if [[ $minimum ]]; then
  [[ $app == deskpaw-content && $minimum =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] || die "内容包需要有效的最低程序版本"
  file=$app-$version.paw
  manifest=content.manifest
  extra=',"minimum":"'$minimum'"'
  if [[ $inventory ]]; then
    extra+=',"inventory":'$(cat "$inventory")
  fi
fi
cp -- "$exe" "$out/$file"
size=$(stat -c %s -- "$out/$file")
sha256=$(sha256sum <"$out/$file" | cut -d' ' -f1)
printf '{"app":"%s","version":"%s","file":"%s","size":%s,"sha256":"%s"%s}\n' \
  "$app" "$version" "$file" "$size" "$sha256" "$extra" >"$work/payload"
(( $(stat -c %s "$work/payload") + 129 <= 16384 )) || die "清单过大"
openssl pkeyutl -sign -rawin -inkey "$key" -in "$work/payload" -out "$work/signature"
{ hex <"$work/signature"; echo; cat "$work/payload"; } >"$out/$manifest"

echo "已生成 $out/$file 和 $out/$manifest"
echo "公钥 $public"
