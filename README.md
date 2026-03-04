# Limen

Limen は、**ローカル/VM環境で動く最小構成の Agent + Gateway 基盤**です。  
主に次の2つを提供します。

- `gateway`: セグメント条件を評価して `is_match` を返す HTTP API
- `limen` (agent CLI): one-shot / interactive で LLM とツール実行ループを試せる CLI


## Background

近年、LLM を利用した Agent システムはクラウド中心に設計されることが多い。ユーザー端末や VM 環境で安全に実行するための最小構成の基盤はまだ十分に整備されていない。

特に次のような課題がある。

- Agent がユーザーデータにアクセスする場合の安全な実行環境
- 外部クライアントからのジョブ実行とユーザーデータの分離
- ローカル LLM を用いた Agent ループの検証環境
- VM 環境でも再現可能なシンプルな構成

Limen はこれらを検証するための **最小構成の Agent 実行基盤 (minimal agent runtime environment)** として設計された。

## What Limen Provides

Limen は次の目的のための最小アーキテクチャを提供する。

- ローカル LLM を用いた Agent 実行ループ
- 外部ジョブを安全に評価する Gateway
- raw data と feature abstraction の分離
- VM 上でも再現可能なシンプルな構成

このプロジェクトはフルスタックの Agent フレームワークではなく、  
**Agent 実行基盤のリファレンス実装**という位置付け。

## Architecture Overview

Limen は次のコンポーネントで構成される。

- Agent CLI: ユーザーが操作するコマンドラインツール。LLM とツールの実行ループを提供。
- Gateway: セグメント評価などの外部 HTTP API。FeatureProvider を通じて安全にユーザーデータを扱う。
- FeatureProvider: 生データから抽象化された特徴量を提供し、Gateway と Agent にデータを分離する。
- Raw Data: ユーザーデータや設定ファイルなどの生データ。

この構造により、  
- 生データと API を分離し、シンプルな trust boundary を形成する。  
- Agent と Gateway の責務を明確に分ける。  
- ローカル環境や VM 上で安全に動作可能。

## Design Principles

Limen は次の設計原則に基づく。

### Minimal

システムは可能な限り小さく保つ。  
これによりアーキテクチャ理解と実験が容易になる。

### Local-first

LLM 推論と Agent 実行はローカルまたは VM 環境で完結する。  
クラウド API への依存は必須ではない。

### Explicit Boundaries

コンポーネントごとに信頼境界を明確に分離する。  
Gateway は raw data へ直接アクセスせず、FeatureProvider を通じた抽象化された情報のみを扱う。

### Replaceable Components

主要コンポーネントは独立して置き換え可能。  
これによりシステム全体を変更せずに個別コンポーネントを拡張できる。

## Intended Use Cases

主な想定用途は次の通り。

- ローカルや VM 環境での Agent 実行ループ検証
- 独自 FeatureProvider を用いたセグメント評価の試験
- systemd でのサービス運用を想定した最小構成の基盤構築

Limen は production-ready なフレームワークではなく、  
**Agent 基盤設計を検証するための実験的ミニマル実装**。

## 主要機能

- **Segment 評価 API**
  - `POST /segment/evaluate` に `segment_id` を渡すと `is_match` を返す
  - `config/segments.json` と `sample_data/user_profile.json` を使って最小検証が可能
- **Agent CLI (`limen`)**
  - `--mode one-shot` と `--mode interactive` を提供
  - LLM provider は `mock` / `http` を切り替え可能
- **VM運用前提の起動スクリプト/ユニット**
  - `scripts/start-inference.sh` で推論サーバーを起動
  - `deploy/systemd/*.service` と `scripts/vm-up.sh` で systemd 起動を自動化

## リポジトリ構成

```text
limen/
├── Cargo.toml
├── crates/
│   ├── common/    # 共通型
│   ├── feature/   # FeatureProvider と評価ロジック
│   ├── gateway/   # HTTP API (:3000)
│   └── agent/     # limen CLI
├── config/
│   ├── segments.json
│   └── agent.toml
├── sample_data/
│   └── user_profile.json
├── scripts/
│   ├── start-inference.sh
│   └── vm-up.sh
└── deploy/systemd/
    ├── limen-inference.service
    └── limen-gateway.service
```

## 動作要件

- Rust (Cargo が使えること)
- `curl`
- (VM運用時) Linux + systemd

## クイックスタート（ローカル）

### 1) Gateway を起動

```bash
cargo run -p gateway
```

別ターミナルで確認:

```bash
curl -sS http://127.0.0.1:3000/health
curl -sS http://127.0.0.1:3000/segment/list
curl -sS -X POST http://127.0.0.1:3000/segment/evaluate \
  -H "Content-Type: application/json" \
  -d '{"segment_id":"tech_adult"}'
```

期待結果:

- `/health` が `{"status":"ok"}` を返す
- `/segment/list` が `tech_adult`, `active_user` を含む
- `/segment/evaluate` が `{"is_match":true}` を返す（初期サンプルデータの場合）

### 2) Agent CLI を mock で確認

```bash
cargo run -p agent --bin limen -- --provider mock "hello"
```

interactive:

```bash
cargo run -p agent --bin limen -- --mode interactive --provider mock
```

### 3) Agent CLI を http provider で確認（任意）

`config/agent.toml` の既定値は `http://127.0.0.1:11434/v1/chat/completions` です。  
このエンドポイントが起動済みなら、次で確認できます。

```bash
cargo run -p agent --bin limen -- --provider http "hello"
```

## VM 上での最小起動手順

目標: VM 上で `limen-inference` と `limen-gateway` が systemd で起動し、ヘルスチェックが通ること。

### 1) 配置先作成

```bash
sudo mkdir -p /opt/limen/bin
sudo mkdir -p /opt/limen/models
sudo mkdir -p /opt/limen/scripts
sudo mkdir -p /opt/limen/config
sudo mkdir -p /opt/limen/sample_data
```

### 2) 必要ファイルを配置

最低限:

- `/opt/limen/bin/gateway`
- `/opt/limen/scripts/bootstrap-inference-assets.sh`
- `/opt/limen/scripts/start-inference.sh`
- `/opt/limen/config/segments.json`
- `/opt/limen/sample_data/user_profile.json`
- `/opt/limen/deploy/systemd/limen-inference.service`
- `/opt/limen/deploy/systemd/limen-gateway.service`

権限付与:

```bash
sudo chmod +x /opt/limen/bin/gateway
sudo chmod +x /opt/limen/scripts/bootstrap-inference-assets.sh
sudo chmod +x /opt/limen/scripts/start-inference.sh
```

### 3) 推論アセットを取得（初回のみ）

`vm-up.sh` は不足時に自動で `bootstrap-inference-assets.sh` を呼びます。  
事前にダウンロード元を環境変数で指定してください。

```bash
export LIMEN_INFERENCE_BIN_URL="<llama-server binary url>"
export LIMEN_INFERENCE_MODEL_URL="<model gguf url>"

# 任意（推奨）: 整合性チェック
export LIMEN_INFERENCE_BIN_SHA256="<binary sha256>"
export LIMEN_INFERENCE_MODEL_SHA256="<model sha256>"
```

### 4) systemd 起動

```bash
sudo /opt/limen/scripts/vm-up.sh
```

`vm-up.sh` は以下を実行します。

- service ファイルを `/etc/systemd/system` へコピー
- `systemctl daemon-reload`
- `limen-gateway.service` を `enable --now`
- `127.0.0.1:11434/v1/models` と `127.0.0.1:3000/health` を確認

### 5) 確認コマンド

```bash
systemctl status limen-inference.service --no-pager --lines=20
systemctl status limen-gateway.service --no-pager --lines=20
curl -sS http://127.0.0.1:11434/v1/models
curl -sS http://127.0.0.1:3000/health
```

期待結果:

- 両サービスが `active (running)`
- 両 curl が成功

## API 仕様（最小）

- `GET /health`
  - response: `{"status":"ok"}`
- `GET /segment/list`
  - response: `{"segments":["tech_adult","active_user", ...]}`
- `POST /segment/evaluate`
  - request: `{"segment_id":"tech_adult"}`
  - response: `{"is_match":true}`
  - 失敗時（例: 不正ID）: `400 {"error":"unknown segment_id"}`

## CLI 仕様（最小）

```bash
# one-shot
limen "hello"

# provider 指定
limen --provider mock "hello"
limen --provider http --endpoint http://127.0.0.1:11434/v1/chat/completions --model <model> "hello"

# interactive
limen --mode interactive --provider mock
```

interactive の組み込みコマンド:

- `/help`
- `/reset`
- `exit` / `quit`

## トラブルシュート

- 推論サービスの状態確認:
  - `journalctl -u limen-inference.service -n 200 --no-pager`
  - `/tmp/limen-inference.log`
- Gateway の状態確認:
  - `journalctl -u limen-gateway.service -n 200 --no-pager`
- よくある失敗:
  - `llama-server` 実行権限不足
  - モデルファイルパス不一致
  - endpoint の設定ミス（`config/agent.toml` / CLI 引数）
