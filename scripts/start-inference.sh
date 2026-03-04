#!/usr/bin/env bash
set -euo pipefail

BIN_PATH="${LIMEN_INFERENCE_BIN:-/opt/limen/bin/llama-server}"
MODEL_PATH="${LIMEN_INFERENCE_MODEL_PATH:-/opt/limen/models/qwen3.5-4b-instruct-q4_k_m.gguf}"
HOST="${LIMEN_INFERENCE_HOST:-127.0.0.1}"
PORT="${LIMEN_INFERENCE_PORT:-11434}"
CTX_SIZE="${LIMEN_INFERENCE_CTX_SIZE:-1024}"
TEMP="${LIMEN_INFERENCE_TEMP:-0.2}"
STARTUP_TIMEOUT_SECS="${LIMEN_INFERENCE_STARTUP_TIMEOUT_SECS:-30}"
SLEEP_SECS="${LIMEN_INFERENCE_POLL_SECS:-0.25}"
LOG_PATH="${LIMEN_INFERENCE_LOG_PATH:-/tmp/limen-inference.log}"
WAIT_CHILD="${LIMEN_INFERENCE_WAIT_CHILD:-0}"

BASE_URL="http://${HOST}:${PORT}"
HEALTH_URL="${BASE_URL}/health"
MODELS_URL="${BASE_URL}/v1/models"

is_ready() {
  curl -fsS --max-time 1 "${HEALTH_URL}" >/dev/null 2>&1 && return 0
  curl -fsS --max-time 1 "${MODELS_URL}" >/dev/null 2>&1
}

if is_ready; then
  echo "[start-inference] already ready: ${BASE_URL}"
  if [[ "${WAIT_CHILD}" == "1" ]]; then
    while is_ready; do
      sleep 1
    done
    echo "[start-inference] ready endpoint became unavailable: ${BASE_URL}" >&2
    exit 1
  fi
  exit 0
fi

if [[ ! -x "${BIN_PATH}" ]]; then
  echo "[start-inference] failed: llama-server binary is not executable: ${BIN_PATH}" >&2
  exit 1
fi

if [[ ! -f "${MODEL_PATH}" ]]; then
  echo "[start-inference] failed: model file not found: ${MODEL_PATH}" >&2
  exit 1
fi

echo "[start-inference] starting inference server..."
"${BIN_PATH}" \
  --host "${HOST}" \
  --port "${PORT}" \
  --model "${MODEL_PATH}" \
  --ctx-size "${CTX_SIZE}" \
  --temp "${TEMP}" \
  >"${LOG_PATH}" 2>&1 &
SERVER_PID=$!

echo "[start-inference] pid=${SERVER_PID}, waiting for readiness (${STARTUP_TIMEOUT_SECS}s)"
START_AT="$(date +%s)"

while true; do
  if is_ready; then
    echo "[start-inference] ready: ${BASE_URL}"
    if [[ "${WAIT_CHILD}" == "1" ]]; then
      wait "${SERVER_PID}"
      exit $?
    fi
    exit 0
  fi

  if ! kill -0 "${SERVER_PID}" >/dev/null 2>&1; then
    echo "[start-inference] failed: process exited before readiness. log=${LOG_PATH}" >&2
    exit 1
  fi

  NOW="$(date +%s)"
  ELAPSED="$((NOW - START_AT))"
  if (( ELAPSED >= STARTUP_TIMEOUT_SECS )); then
    echo "[start-inference] failed: readiness timeout (${STARTUP_TIMEOUT_SECS}s). log=${LOG_PATH}" >&2
    kill "${SERVER_PID}" >/dev/null 2>&1 || true
    exit 1
  fi

  sleep "${SLEEP_SECS}"
done
