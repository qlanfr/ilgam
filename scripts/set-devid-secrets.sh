#!/usr/bin/env bash
# 맥 GitHub판(Developer ID 서명 + 공증)에 필요한 저장소 비밀값을 등록한다. 값은 화면에 찍지 않는다.
# 사용법: bash scripts/set-devid-secrets.sh <Developer ID Application .cer 경로> [개인 키 경로] [owner/repo]
#   개인 키를 생략하면 앱스토어 인증서와 같은 키를 쓴다: ~/.ilgam-apple/mas.key
#   (이 인증서의 요청(CSR)을 다른 키로 만들었다면 그 키의 경로를 둘째 인자로 준다.)
# 등록하는 비밀값:
#   DEVID_APP_CERT_P12     Developer ID Application 인증서 .p12를 base64로 바꾼 값
#   DEVID_CERT_PASSWORD    위 .p12의 비밀번호 (실행할 때마다 새로 만든다)
# 공증에는 이미 등록해 둔 APPLE_API_KEY_ID, APPLE_API_ISSUER, APPLE_API_KEY_P8을 그대로 쓴다.
set -euo pipefail

USAGE="사용법: bash scripts/set-devid-secrets.sh <Developer ID Application .cer 경로> [개인 키 경로] [owner/repo]"
CER="${1:?$USAGE}"
KEY="${2:-$HOME/.ilgam-apple/mas.key}"
REPO="${3:-qlanfr/ilgam}"
for f in "$CER" "$KEY"; do
  [ -s "$f" ] || { echo "파일이 없습니다: $f" >&2; exit 1; }
done

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
PW="$(openssl rand -hex 16)"

# Apple이 내려 주는 .cer는 DER 형식이다. PEM으로 바꿔 둔 파일도 받는다.
openssl x509 -inform DER -in "$CER" -out "$TMP/cert.pem" 2>/dev/null \
  || openssl x509 -inform PEM -in "$CER" -out "$TMP/cert.pem" 2>/dev/null \
  || { echo "인증서 파일을 읽지 못했습니다: $CER" >&2; exit 1; }

# 인증서의 주체(subject)나 발급자(issuer)에서 항목 하나를 읽는다.
field() { openssl x509 -in "$TMP/cert.pem" -noout "-$1" -nameopt multiline | sed -n "s/^ *$2 *= *//p"; }

# 앱스토어용 인증서(Apple Distribution 등)로는 공증을 받을 수 없으니 종류를 확인한다.
case "$(field subject commonName)" in
  "Developer ID Application:"*) ;;
  *) echo "Developer ID Application 인증서가 아닙니다. 다른 인증서 파일을 넣지 않았는지 확인해 주세요." >&2; exit 1 ;;
esac
# 예전 발급 기관에서 나온 인증서는 2027-02-01부터 서명에 쓸 수 없다(Apple 안내).
if [ "$(field issuer organizationalUnitName)" = "Apple Certification Authority" ]; then
  echo "예전 발급 기관에서 나온 인증서입니다. 발급 화면에서 'G2 Sub-CA'를 골라 다시 받아 주세요." >&2
  exit 1
fi
openssl x509 -in "$TMP/cert.pem" -noout -checkend 0 >/dev/null \
  || { echo "인증서가 만료되었습니다." >&2; exit 1; }

# 맥의 security 명령이 읽을 수 있는 암호화 방식으로 .p12를 만든다.
openssl pkcs12 -export -inkey "$KEY" -in "$TMP/cert.pem" -out "$TMP/devid.p12" \
  -keypbe PBE-SHA1-3DES -certpbe PBE-SHA1-3DES -macalg sha1 -passout "pass:$PW" \
  || { echo ".p12를 만들지 못했습니다. 이 인증서의 요청(CSR)을 만들 때 쓴 개인 키가 맞는지 확인해 주세요: $KEY" >&2; exit 1; }

set_secret() { gh secret set "$1" --repo "$REPO" >/dev/null && echo "등록: $1"; }
base64 -w0 "$TMP/devid.p12" | set_secret DEVID_APP_CERT_P12
printf '%s' "$PW" | set_secret DEVID_CERT_PASSWORD
echo "인증서 만료일: $(openssl x509 -in "$TMP/cert.pem" -noout -enddate | cut -d= -f2) (그 전에 새로 발급받아 이 스크립트를 다시 실행)"
echo "끝. 저장소: $REPO"
