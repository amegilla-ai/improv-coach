#!/usr/bin/env bash
# Start/stop the voice services improv-coach needs.
#   scripts/services.sh up       # whisper-server + llama-server Gemma + Kokoro + Qwen3-TTS
#   scripts/services.sh down     # stop everything this script starts
#   scripts/services.sh status
set -euo pipefail
cd "$(dirname "$0")/.."

APPDATA="$HOME/AI/AppData/improv-coach"
LOGS="$APPDATA/logs"
WHISPER_BIN="$HOME/AI/Apps/whisper.cpp/build/bin/whisper-server"
WHISPER_MODEL="$HOME/AI/Models/Whisper/ggml-large-v3-turbo.bin"
LLAMA_BIN="$HOME/AI/Apps/llama.cpp/build/bin/llama-server"
LLAMA_MODEL="$HOME/AI/Models/GGUF/gemma-4-26B-A4B-it/gemma-4-26B-A4B-it-UD-Q4_K_XL.gguf"
mkdir -p "$LOGS"

healthy() { curl -sf --max-time 2 "$1" >/dev/null 2>&1; }

wait_for() {   # wait_for <name> <url> <timeout-seconds>
  local name=$1 url=$2 timeout=$3 waited=0
  until healthy "$url"; do
    if (( waited >= timeout )); then echo "$name not ready after ${timeout}s" >&2; return 1; fi
    sleep 3; waited=$((waited + 3))
  done
  echo "$name ready (${waited}s)"
}

native_up() {   # native_up <name> <health-url> <command...>; pid file lets `down` stop exactly it
  local name=$1 url=$2; shift 2
  if healthy "$url"; then echo "$name already running"; return; fi
  nohup "$@" > "$LOGS/$name.log" 2>&1 &
  echo $! > "$APPDATA/$name.pid"
}

native_down() {
  local pid="$APPDATA/$1.pid"
  if [[ -f "$pid" ]]; then
    kill "$(cat "$pid")" 2>/dev/null || true
    rm -f "$pid"
  fi
}

case "${1:-}" in
  up)
    native_up whisper-server http://127.0.0.1:8771/ \
      "$WHISPER_BIN" -m "$WHISPER_MODEL" --host 127.0.0.1 --port 8771 -l en -nt
    # Text only (no mmproj); one slot: a scene sends one request at a time. Thinking is turned off
    # per request. llama.cpp over vLLM: see docs/benchmarks.md (LLM server section).
    native_up llama-server http://127.0.0.1:8772/health \
      "$LLAMA_BIN" -m "$LLAMA_MODEL" --host 127.0.0.1 --port 8772 \
      -c 16384 -np 1 -ngl 99 --jinja -fa on --load-mode none
    (cd docker && docker compose up -d)
    wait_for whisper-server http://127.0.0.1:8771/ 60
    wait_for llama-server http://127.0.0.1:8772/health 300
    wait_for kokoro http://127.0.0.1:8880/health 120
    wait_for qwen3-tts http://127.0.0.1:8023/health 600
    ;;
  down)
    (cd docker && docker compose down)
    native_down llama-server
    native_down whisper-server
    ;;
  status)
    for svc in "whisper-server http://127.0.0.1:8771/" "llama-server http://127.0.0.1:8772/health" \
               "kokoro http://127.0.0.1:8880/health" "qwen3-tts http://127.0.0.1:8023/health"; do
      set -- $svc
      if healthy "$2"; then echo "up    $1"; else echo "down  $1"; fi
    done
    ;;
  *) echo "usage: $0 up | down | status" >&2; exit 2 ;;
esac
