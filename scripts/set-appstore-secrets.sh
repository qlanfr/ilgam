#!/usr/bin/env bash
# 맥 앱스토어 빌드에 필요한 저장소 비밀값을 등록한다. 값은 화면에 찍지 않는다.
# 사용법: bash scripts/set-appstore-secrets.sh [인증서 폴더] [owner/repo]
# 폴더에 있어야 하는 파일:
#   mas.key                          인증서 요청(CSR)을 만들 때 쓴 개인 키
#   apple_distribution.cer           Apple Distribution 인증서
#   mac_installer_distribution.cer   Mac Installer Distribution 인증서
#   ilgam_mas.provisionprofile       Mac App Store Connect 프로비저닝 프로파일
set -euo pipefail

DIR="${1:-$HOME/.ilgam-apple}"
REPO="${2:-qlanfr/ilgam}"
cd "$DIR"
for f in mas.key apple_distribution.cer mac_installer_distribution.cer ilgam_mas.provisionprofile; do
  [ -s "$f" ] || { echo "파일이 없습니다: $DIR/$f" >&2; exit 1; }
done

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
PW="$(openssl rand -hex 16)"

# 맥의 security 명령이 읽을 수 있는 암호화 방식으로 .p12를 만든다.
p12() {
  openssl x509 -inform DER -in "$1" -out "$TMP/cert.pem"
  openssl pkcs12 -export -inkey mas.key -in "$TMP/cert.pem" -out "$TMP/$2" \
    -keypbe PBE-SHA1-3DES -certpbe PBE-SHA1-3DES -macalg sha1 -passout "pass:$PW"
}
p12 apple_distribution.cer app.p12
p12 mac_installer_distribution.cer installer.p12

TEAM="$(openssl x509 -inform DER -in apple_distribution.cer -noout -subject -nameopt multiline | sed -n 's/^ *organizationalUnitName *= *//p')"
[ -n "$TEAM" ] || { echo "인증서에서 팀 ID를 읽지 못했습니다." >&2; exit 1; }

set_secret() { gh secret set "$1" --repo "$REPO" >/dev/null && echo "등록: $1"; }
base64 -w0 "$TMP/app.p12" | set_secret MAS_APP_CERT_P12
base64 -w0 "$TMP/installer.p12" | set_secret MAS_INSTALLER_CERT_P12
base64 -w0 ilgam_mas.provisionprofile | set_secret MAS_PROVISION_PROFILE
printf '%s' "$PW" | set_secret MAS_CERT_PASSWORD
printf '%s' "$TEAM" | set_secret APPLE_TEAM_ID
echo "끝. 저장소: $REPO"
