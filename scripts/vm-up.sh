#!/usr/bin/env bash
set -euo pipefail

SERVICE_DIR="${LIMEN_SERVICE_DIR:-/etc/systemd/system}"
SYSTEMD_SOURCE_DIR="${LIMEN_SYSTEMD_SOURCE_DIR:-/opt/limen/deploy/systemd}"
INFERENCE_SERVICE="${LIMEN_INFERENCE_SERVICE:-limen-inference.service}"
GATEWAY_SERVICE="${LIMEN_GATEWAY_SERVICE:-limen-gateway.service}"
INFERENCE_MODELS_URL="${LIMEN_INFERENCE_MODELS_URL:-http://127.0.0.1:11434/v1/models}"
GATEWAY_HEALTH_URL="${LIMEN_GATEWAY_HEALTH_URL:-http://127.0.0.1:3000/health}"
AUTO_FETCH_INFERENCE_ASSETS="${LIMEN_AUTO_FETCH_INFERENCE_ASSETS:-1}"
BOOTSTRAP_SCRIPT="${LIMEN_BOOTSTRAP_SCRIPT:-/opt/limen/scripts/bootstrap-inference-assets.sh}"
INFERENCE_BIN_PATH="${LIMEN_INFERENCE_BIN:-/opt/limen/bin/llama-server}"
MODEL_PATH="${LIMEN_INFERENCE_MODEL_PATH:-/opt/limen/models/qwen3.5-4b-instruct-q4_k_m.gguf}"

if ! command -v systemctl >/dev/null 2>&1; then
  echo "[vm-up] failed: systemctl not found. Run this script on Linux VM with systemd." >&2
  exit 1
fi

if [[ ! -d "${SYSTEMD_SOURCE_DIR}" ]]; then
  echo "[vm-up] failed: systemd source dir not found: ${SYSTEMD_SOURCE_DIR}" >&2
  exit 1
fi

if [[ ! -f "${SYSTEMD_SOURCE_DIR}/${INFERENCE_SERVICE}" ]]; then
  echo "[vm-up] failed: missing service file: ${SYSTEMD_SOURCE_DIR}/${INFERENCE_SERVICE}" >&2
  exit 1
fi

if [[ ! -f "${SYSTEMD_SOURCE_DIR}/${GATEWAY_SERVICE}" ]]; then
  echo "[vm-up] failed: missing service file: ${SYSTEMD_SOURCE_DIR}/${GATEWAY_SERVICE}" >&2
  exit 1
fi

if [[ ! -x "${INFERENCE_BIN_PATH}" || ! -f "${MODEL_PATH}" ]]; then
  if [[ "${AUTO_FETCH_INFERENCE_ASSETS}" == "1" ]]; then
    if [[ ! -x "${BOOTSTRAP_SCRIPT}" ]]; then
      echo "[vm-up] failed: bootstrap script is not executable: ${BOOTSTRAP_SCRIPT}" >&2
      exit 1
    fi

    echo "[vm-up] inference assets missing. running bootstrap script..."
    sudo "${BOOTSTRAP_SCRIPT}"
  else
    echo "[vm-up] failed: inference assets are missing and auto-fetch is disabled" >&2
    echo "[vm-up] required binary: ${INFERENCE_BIN_PATH}" >&2
    echo "[vm-up] required model: ${MODEL_PATH}" >&2
    exit 1
  fi
fi

if [[ ! -x "${INFERENCE_BIN_PATH}" ]]; then
  echo "[vm-up] failed: inference binary is not executable after bootstrap: ${INFERENCE_BIN_PATH}" >&2
  exit 1
fi

if [[ ! -f "${MODEL_PATH}" ]]; then
  echo "[vm-up] failed: model file not found after bootstrap: ${MODEL_PATH}" >&2
  exit 1
fi

echo "[vm-up] installing service files to ${SERVICE_DIR}"
sudo cp "${SYSTEMD_SOURCE_DIR}/${INFERENCE_SERVICE}" "${SERVICE_DIR}/"
sudo cp "${SYSTEMD_SOURCE_DIR}/${GATEWAY_SERVICE}" "${SERVICE_DIR}/"

echo "[vm-up] reloading systemd daemon"
sudo systemctl daemon-reload

echo "[vm-up] enabling and starting ${GATEWAY_SERVICE} (inference starts via dependency)"
sudo systemctl enable --now "${GATEWAY_SERVICE}"

echo "[vm-up] checking service status"
systemctl status "${INFERENCE_SERVICE}" --no-pager --lines=10 || true
systemctl status "${GATEWAY_SERVICE}" --no-pager --lines=10 || true

echo "[vm-up] checking endpoints"
curl -fsS "${INFERENCE_MODELS_URL}" >/dev/null
curl -fsS "${GATEWAY_HEALTH_URL}" >/dev/null

echo "[vm-up] success: services are up and endpoints are healthy"
