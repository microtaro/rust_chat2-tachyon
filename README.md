# rust_chat2 for Tachyon Mobile

Qwen4-35B-A3B-Tachyon-Mobile を Windows PC の CPU で動かす日本語チャットです。
Windows 用の実行ファイルと画面を同梱しています。追加で必要なデータは変換済みの `mobile.tmg` だけです。

## Git でインストールする

Windows の PowerShell で、書き込み可能なフォルダから次のコマンドを実行します。
この非公開リポジトリを読める GitHub アカウントで Git にログインしてください。

```powershell
git clone https://github.com/microtaro/rust_chat2-tachyon.git
cd rust_chat2-tachyon
.\Setup.cmd
```

これで準備は完了です。ZIP の取得、コンパイル、Git LFS、GitHub CLI は不要です。
重みを置く前でもセットアップできます。すでにクローン済みの場合はアプリを終了して
`git pull --ff-only` を実行し、`.\Setup.cmd` を再実行してください。

## モデルを配置して起動する

`models` フォルダに **変換済みの `mobile.tmg`** をコピーし、次を実行します。

```powershell
.\Start.cmd
```

`Start.cmd` のダブルクリックでも起動します。読込後にブラウザが開きます。
開かなければ、起動時のコンソールに表示された URL を同じ PC のブラウザで開いてください。

Git がない PC では [Releases](https://github.com/microtaro/rust_chat2-tachyon/releases/latest) の
`rust_chat2-Tachyon-win64.zip` を展開し、展開先で同じ `Setup.cmd` と `Start.cmd` を使えます。

主なファイルの配置は次のとおりです。

```text
設置フォルダ/
├── Setup.cmd
├── Start.cmd
├── rust-chat2.exe
├── bin/
│   └── llama-server.exe
├── models/
│   └── mobile.tmg        ← ここに配置
├── README.txt
├── README-CP932.txt
└── THIRD_PARTY.txt
```

終了するには起動時のコンソールで Ctrl+C を押します。終了後はフォルダ全体を別のドライブへ移動できます。
実行ファイルのある場所からサーバーとモデルを探すため、環境変数やパスの書き換えは不要です。
ブラウザに保存された設定などはフォルダに含まれません。

## 説明書が文字化けするとき

このページはブラウザで読めます。`README.txt` は UTF-8（BOM 付き）です。
日本語 Windows で文字化けする場合は、同じ内容の **`README-CP932.txt`** を使ってください。
エディタで文字コードを選ぶ場合は Shift_JIS（Windows-31J）を指定します。

## 必要な環境

- Windows 10/11 x64 とブラウザ。CPU は AVX2、FMA、F16C、BMI2 に対応している必要があります。
- モデルは約 19.86 GB です。メモリや空き容量には、OS、アプリ、推論中の作業領域の分も見込んでください。
- 配布版の利用に管理者権限、Rust、Node.js、Python、GPU は不要です。
- この版はテキスト専用です。初期設定はコンテキスト 8,192、物理コア数に基づくスレッド数です。MTP と Vision は使いません。
- 接続先は PC 内の `127.0.0.1` です。画面のポートは通常 5109 で、使用中なら空きポートを選びます。

## 重みとファイルの確認

リポジトリにも配布 ZIP にも重みは含まれません。自動ダウンロードも行いません。
元の `.tm` を改名しても使えません。通常の GGUF や標準の llama-server にも置き換えられません。

`Setup.cmd` は CPU、同梱サーバー、配置済みモデルのサイズとヘッダーを確認します。
コピー後に全体を照合する場合は PowerShell で次を実行します。

```powershell
Get-FileHash .\models\mobile.tmg -Algorithm SHA256
```

| ファイル | バイト数 | SHA-256 |
|---|---:|---|
| `mobile.tmg` | 19,857,521,024 | `b4ef441272f104ac3324a2df3385a03f7380aaa87c49948bfae241a6f4ecb575` |

ZIP 版は配布ページの `.zip.sha256` と、ダウンロードした ZIP に対する `Get-FileHash` の値で照合できます。
ZIP 版の更新時は新しいフォルダに展開し、停止後に既存の `models` を移してください。

## 開発者向け

`microtaro/rust_chat2` の `eda20fd` を基にした Windows 配布用の独立版です。
React 画面を Rust バイナリに埋め込み、[llama.cpp の固定版](https://github.com/ggml-org/llama.cpp/commit/26c4f74c721af944961d61e71f27a9ad41021027)
に [Tachyon 用パッチ](scripts/llama-tachyon-26c4f74.patch) を適用して CPU 用サーバーをビルドします。

Linux x86_64 で Git、MinGW-w64（x86_64 POSIX）、CMake、Ninja、Rust stable、
Node.js 22.12 以上、npm、Python 3.11 以上を用意し、リポジトリ直下で実行します。
依存関係の初回取得にはネットワークが必要です。ビルドに重みは不要です。

```bash
rustup target add x86_64-pc-windows-gnu
bash scripts/portable/build-win64.sh
```

生成先は `release/rust_chat2-Tachyon-win64.zip` と同名の `.sha256` です。
ビルド時に Git 管理下の実行ファイルは上書きしません。配布物を更新するときは動作確認した ZIP から
`rust-chat2.exe`、`bin/llama-server.exe`、`THIRD_PARTY.txt`、`README-CP932.txt` を取り込みます。
`npm ci` の後、`npm test` でフロントエンドと Rust のテストを実行できます。

配布版は Linux 上の Wine で動作確認しています。Windows 実機での初回確認では、
ブラウザの自動起動、複数ターンの会話、Ctrl+C での終了を確認してください。
