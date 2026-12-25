#!/usr/bin/env bash
set -Eeuo pipefail

# Build d-tok.app, install it into /Applications/d-tok.app, and clean up src-tauri/target/release.
# Usage:
#   ./scripts/install_macos.sh [--open] [--keep-release] [--no-notify]

OPEN_AFTER=false
KEEP_RELEASE=false
ENABLE_NOTIFY=true

for arg in "$@"; do
  case "$arg" in
    --open)
      OPEN_AFTER=true
      ;;
    --keep-release)
      KEEP_RELEASE=true
      ;;
    --no-notify)
      ENABLE_NOTIFY=false
      ;;
    -h|--help)
      echo "Usage: $0 [--open] [--keep-release] [--no-notify]"
      echo "  --open          설치 후 /Applications/d-tok.app 바로 실행"
      echo "  --keep-release  설치 후 src-tauri/target/release 정리 생략"
      echo "  --no-notify     macOS 알림 센터 팝업 비활성화"
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      exit 1
      ;;
  esac
done

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "이 스크립트는 macOS 전용입니다." >&2
  exit 1
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
TAURI_DIR="$ROOT_DIR/src-tauri"
RELEASE_DIR="$TAURI_DIR/target/release"
APP_BUNDLE="$RELEASE_DIR/bundle/macos/d-tok.app"
DEST_APP="/Applications/d-tok.app"
STAGING_APP="/Applications/d-tok.app.new"

CURRENT_STEP="초기화"
INSTALLED=false

notify() {
  local title="$1"
  local body="$2"
  local sound="${3:-}"
  if [[ "$ENABLE_NOTIFY" != "true" ]]; then
    return 0
  fi
  if [[ -n "$sound" ]]; then
    osascript - "$title" "$body" "$sound" >/dev/null 2>&1 <<'EOF' || true
on run argv
  display notification (item 2 of argv) with title (item 1 of argv) sound name (item 3 of argv)
end run
EOF
  else
    osascript - "$title" "$body" >/dev/null 2>&1 <<'EOF' || true
on run argv
  display notification (item 2 of argv) with title (item 1 of argv)
end run
EOF
  fi
}

on_error() {
  local exit_code="$1"
  local line_no="$2"
  local failed_cmd="$3"

  if [[ -d "$STAGING_APP" ]]; then
    rm -rf "$STAGING_APP" >/dev/null 2>&1 || true
  fi

  echo "" >&2
  echo "❌ [오류] $CURRENT_STEP 실패 (라인 $line_no, 종료 코드 $exit_code)" >&2
  echo "   실패 명령: $failed_cmd" >&2
  if [[ "$INSTALLED" == "true" ]]; then
    echo "   참고: $DEST_APP 설치는 완료되었으나, 임시 파일 정리에 실패했습니다." >&2
    echo "   남은 경로: $RELEASE_DIR" >&2
    notify "d-tok 임시 파일 정리 실패" "$DEST_APP 설치는 완료됐지만 target/release 정리 중 오류(코드 $exit_code)" "Basso"
  else
    if [[ -d "$RELEASE_DIR" ]]; then
      echo "   참고: 원인 확인을 위해 $RELEASE_DIR 는 삭제하지 않고 유지했습니다." >&2
    fi
    notify "d-tok 빌드/설치 실패" "$CURRENT_STEP 단계 오류 (라인 $line_no, 코드 $exit_code)" "Basso"
  fi
  exit "$exit_code"
}

trap 'on_error "$?" "$LINENO" "$BASH_COMMAND"' ERR

CURRENT_STEP="[1/3] 릴리스 빌드"
echo "$CURRENT_STEP: d-tok.app 빌드 중..."
(
  cd "$TAURI_DIR"
  cargo tauri build --bundles app
)

if [[ ! -d "$APP_BUNDLE" ]]; then
  echo "❌ [오류] 빌드 산출물을 찾을 수 없습니다: $APP_BUNDLE" >&2
  notify "d-tok 빌드 실패" "d-tok.app 산출물을 찾을 수 없습니다." "Basso"
  exit 1
fi

CURRENT_STEP="[2/3] 앱 등록"
echo "$CURRENT_STEP: $DEST_APP 교체 중..."
if pgrep -x "d-tok" >/dev/null 2>&1; then
  echo "  - 실행 중인 d-tok 종료 중..."
  osascript -e 'tell application "d-tok" to quit' >/dev/null 2>&1 || true
  sleep 1
  if pgrep -x "d-tok" >/dev/null 2>&1; then
    pkill -x "d-tok" || true
    sleep 1
  fi
fi

rm -rf "$STAGING_APP"
cp -R "$APP_BUNDLE" "$STAGING_APP"
rm -rf "$DEST_APP"
mv "$STAGING_APP" "$DEST_APP"

if ! xattr -cr "$DEST_APP" 2>&1; then
  echo "⚠️  [경고] xattr 정리 실패 (권한 문제일 수 있음): $DEST_APP" >&2
fi
INSTALLED=true

CURRENT_STEP="[3/3] 릴리스 임시 파일 정리"
if [[ "$KEEP_RELEASE" == "false" ]]; then
  echo "$CURRENT_STEP: $RELEASE_DIR 삭제 중..."
  rm -rf "$RELEASE_DIR"
  if [[ -d "$RELEASE_DIR" ]]; then
    echo "❌ [오류] $RELEASE_DIR 가 완전히 삭제되지 않았습니다." >&2
    notify "d-tok 임시 파일 정리 실패" "target/release 폴더가 남아 있습니다." "Basso"
    exit 1
  fi
  echo "✅ 완료: $DEST_APP 설치 및 릴리스 임시 파일 정리 완료"
  notify "d-tok 설치 완료" "/Applications/d-tok.app 등록 및 release 임시 파일 정리 완료" "Glass"
else
  echo "$CURRENT_STEP: --keep-release 옵션으로 $RELEASE_DIR 유지"
  echo "✅ 완료: $DEST_APP 설치 완료 (release 폴더 유지)"
  notify "d-tok 설치 완료" "/Applications/d-tok.app 등록 완료 (release 유지)" "Glass"
fi

if [[ "$OPEN_AFTER" == "true" ]]; then
  open "$DEST_APP"
fi
