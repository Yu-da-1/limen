#!/usr/bin/env bash
set -euo pipefail

BIN_PATH="${LIMEN_INFERENCE_BIN:-/opt/limen/bin/llama-server}"
MODEL_PATH="${LIMEN_INFERENCE_MODEL_PATH:-/opt/limen/models/qwen3.5-4b-instruct-q4_k_m.gguf}"

BIN_URL="${LIMEN_INFERENCE_BIN_URL:-}"
MODEL_URL="${LIMEN_INFERENCE_MODEL_URL:-}"

BIN_SHA256="${LIMEN_INFERENCE_BIN_SHA256:-}"
MODEL_SHA256="${LIMEN_INFERENCE_MODEL_SHA256:-}"

ensure_cmd() {
  local cmd="$1"
  if ! command -v "${cmd}" >/dev/null 2>&1; then
    echo "[bootstrap] failed: required command not found: ${cmd}" >&2
    exit 1
  fi
}

calc_sha256() {
  local target="$1"
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "${target}" | awk '{print $1}'
    return 0
  fi

  if command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "${target}" | awk '{print $1}'
    return 0
  fi

  echo "[bootstrap] failed: sha256 tool not found (sha256sum or shasum required)" >&2
  exit 1
}

download_file() {
  local url="$1"
  local dst="$2"
  local expected_sha="$3"
  local kind="$4"

  if [[ -f "${dst}" ]]; then
    echo "[bootstrap] ${kind} already exists: ${dst}"
    return 0
  fi

  if [[ -z "${url}" ]]; then
    echo "[bootstrap] failed: ${kind} is missing and URL is not set" >&2
    exit 1
  fi

  mkdir -p "$(dirname "${dst}")"
  local tmp_path="${dst}.tmp"

  echo "[bootstrap] downloading ${kind}..."
  curl -fL --retry 3 --retry-delay 2 --connect-timeout 10 -o "${tmp_path}" "${url}"

  if [[ -n "${expected_sha}" ]]; then
    local actual_sha
    actual_sha="$(calc_sha256 "${tmp_path}")"
    if [[ "${actual_sha}" != "${expected_sha}" ]]; then
      rm -f "${tmp_path}"
      echo "[bootstrap] failed: ${kind} sha256 mismatch" >&2
      echo "[bootstrap] expected=${expected_sha}" >&2
      echo "[bootstrap] actual=${actual_sha}" >&2
      exit 1
    fi
  else
    echo "[bootstrap] warning: ${kind} sha256 is not set; integrity check skipped"
  fi

  mv "${tmp_path}" "${dst}"
  echo "[bootstrap] ${kind} is ready: ${dst}"
}

ensure_cmd curl

download_file "${BIN_URL}" "${BIN_PATH}" "${BIN_SHA256}" "inference binary"
chmod +x "${BIN_PATH}"
download_file "${MODEL_URL}" "${MODEL_PATH}" "${MODEL_SHA256}" "model file"

echo "[bootstrap] completed"
