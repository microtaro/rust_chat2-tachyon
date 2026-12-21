# rust_chat2 for Tachyon Mobile

**日本語** · [English](./README.en.md)

Qwen4-35B-A3B-Tachyon-Mobile を Windows PC の CPU で動かす日本語チャットです。
Windows 用の実行ファイルと画面を同梱しています。**必要な重みは `mobile.tmg` のみ**です。v0.2.0 から外付け MTP で 1 トークン先を予測する機能も使えます。

**v0.3.0** では CPU 用の推論サーバーを高速化しました。v0.2.0 の本体と MTP はそのまま使えます。

## CPU での実測例

### 重みをすべてメモリに載せた場合（Windows 版）

Intel Core i9-10900K（10 スレッド、GPU 不使用）、RAM 約 121 GiB の PC で、
[v0.3.0](https://github.com/microtaro/rust_chat2-tachyon/releases/tag/v0.3.0) の Windows 版推論サーバーを Linux 上の Wine で動かしました。

| 設定 | メモリに載せた重み | 生成速度 | 回答完了までの中央値 |
|---|---:|---:|---:|
| 本体のみ（MTP なし） | 19.86 GB | 13.93 トークン/秒 | 8.68 秒 |
| 本体＋混合 MTP（1 トークン先読み） | 21.36 GB | 17.08 トークン/秒 | 7.60 秒 |

モデルの読み込みとウォームアップ後に、SQL 4 問と日本語の質問 4 問で計測しました。
生成速度は 2 トークン目から測り、回答完了までの時間には入力処理も含めました。
表のメモリ量は重みの合計です。OS やアプリの作業領域は別に必要です。

### メモリ上限が 8 GiB・6 GiB の場合（Linux 実験版）

同じ CPU の 10 スレッドで、推論処理とキャッシュに使えるメモリを制限しました。
どちらの上限でもスワップなしで SQL 3 問と日本語の質問 3 問を完了しました。
表はウォームアップ後の生成速度（トークン/秒）です。

| メモリ上限 | 本体のみ（従来） | 本体のみ（高速化後） | 混合 MTP（高速化後） |
|---|---:|---:|---:|
| 8 GiB | 11.28〜11.89 | 11.64 | 14.73〜15.22 |
| 6 GiB | 9.92〜10.10 | 10.63 | 11.11〜11.66 |

各上限で従来版は 2 回、高速化後の本体のみは 1 回、混合 MTP はキャッシュ配分を変えて計 4 回測定しました。範囲は最小値と最大値です。

混合 MTP で上限を 8 GiB から 6 GiB に下げると、6 問の合計時間は **約 42〜43 秒から約 55〜57 秒**に延びました。
同じ 6 問で NVMe SSD から読み出した量は 32.68〜37.04 GB から 62.78〜72.50 GB に増えました。

この実験では Linux 専用の重みキャッシュを使い、MTP の先読み候補を一部の語彙に絞っています。
**搭載 RAM が 6 GB・8 GB の Windows PC での動作や速度は未確認です。**

## 更新する

アプリを終了し、Git で取得した設置フォルダの PowerShell で実行します。
`models` の本体と MTP はそのまま使えます。

```powershell
git pull --ff-only
.\Setup.cmd
.\Start.cmd
```

## Git でインストールする

Git を使える Windows の PowerShell で、書き込み可能なフォルダから実行します。

```powershell
git clone https://github.com/microtaro/rust_chat2-tachyon.git
cd rust_chat2-tachyon
.\Setup.cmd
```

実行ファイルも一緒に取得できます。重みを置く前でもセットアップできます。
以前の設置先に `.git` がない場合は、新しく取得したフォルダの `models` に手持ちの重みを移してください。

## モデルを配置して起動する

[Hugging Face の配布ページ](https://huggingface.co/microtaro/Qwen4-Tachyon-Mobile-CPU)でログインして利用を申請します（自動承認）。
[mobile.tmg](https://huggingface.co/microtaro/Qwen4-Tachyon-Mobile-CPU/blob/main/mobile.tmg) を `models` に置きます。
**すでに持っている場合は再取得も変換も不要**です。MTP なしで使う場合も同じ本体です。

```powershell
.\Start.cmd
```

`Start.cmd` のダブルクリックでも起動します。読込後にブラウザが開きます。
開かなければ、起動時のコンソールに表示された URL を同じ PC のブラウザで開いてください。

主なファイルの配置は次のとおりです。

```text
設置フォルダ/
├── Setup.cmd
├── Start.cmd
├── rust-chat2.exe
├── bin/
│   └── llama-server.exe
├── models/
│   ├── mobile.tmg                         ← 必須
│   ├── mtp-mixed.gguf                     ← 任意
│   └── mtp-Qwen4-35B-A3B-Q4_K.gguf        ← 任意
├── README.txt
├── README-CP932.txt
└── THIRD_PARTY.txt
```

終了するには起動時のコンソールで Ctrl+C を押します。終了後はフォルダ全体を別のドライブへ移動できます。
実行ファイルのある場所からサーバーとモデルを探すため、環境変数やパスの書き換えは不要です。
ブラウザに保存された設定などはフォルダに含まれません。

## 先読みを試す場合（任意）

次のどちらかをファイル名のまま `models` に追加して再起動します。

- [混合 MTP（約 1.50 GB）](https://huggingface.co/microtaro/Qwen4-Tachyon-Mobile-CPU/blob/main/mtp-mixed.gguf) は `mtp-mixed.gguf` です。語彙の入出力は本体と同じ Q4_K、内部は従来の Q8 版に由来します。
- [Unsloth 公開 Q4_K 版（約 1.58 GB）](https://huggingface.co/unsloth/Qwen4-35B-A3B-GGUF/blob/3260a77d6f04ad2a5b227b1915b6a1d148140fad/MTP/mtp-Qwen4-35B-A3B-Q4_K.gguf) は `mtp-Qwen4-35B-A3B-Q4_K.gguf` です。

| `mobile.tmg` と同じフォルダにある追加ファイル | 起動時の選択 |
|---|---|
| なし | MTPなし |
| 混合版のみ | 混合MTP |
| 公開版のみ | Q4_K MTP |
| 両方 | 混合MTP |

画面上部のモデル選択欄で別の方式を選び、`LOAD` を押すと切り替わります。
MTP ファイルを残したまま「MTPなし」も選べます。起動時には毎回、上表の順で選び直します。
同時に読み込む MTP は最大 1 本です。思考の ON/OFF は別の設定です。

専用の llama-server が、AVX2 を使った計算と、先読み時の重複計算の削減を行います。
MTP は全語彙から次の 1 トークンを提案し、本体が各位置で検証します。
画面の温度や思考設定はそのまま有効です。
速度は PC や質問によって変わり、MTP なしの場合と回答が異なることがあります。
指定名以外の GGUF は対象外です。サイズまたはヘッダーが合わない MTP は警告して除外します。
起動に失敗する場合はアプリを終了し、追加した MTP を `models` の外に移してから起動してください。

## 説明書が文字化けするとき

このページはブラウザで読めます。`README.txt` は UTF-8（BOM 付き）です。
日本語 Windows で文字化けする場合は、同じ内容の **`README-CP932.txt`** を使ってください。
エディタで文字コードを選ぶ場合は Shift_JIS（Windows-31J）を指定します。

## 必要な環境

- Windows 10/11 x64 とブラウザ。CPU は AVX2、FMA、F16C、BMI2 に対応している必要があります。
- モデルは約 19.86 GB です。メモリや空き容量には、OS、アプリ、推論中の作業領域の分も見込んでください。
- 配布版の利用に管理者権限、Rust、Node.js、Python、GPU は不要です。
- この版はテキスト専用です。初期設定はコンテキスト 8,192、物理コア数に基づくスレッド数です。MTP は任意です。画像には対応していません。
- 接続先は PC 内の `127.0.0.1` です。画面のポートは通常 5109 で、使用中なら空きポートを選びます。

## 重みとファイルの確認

リポジトリに重みは含まれません。自動ダウンロードも行いません。
元の `.tm` を改名しても使えません。通常の GGUF や標準の llama-server にも置き換えられません。

`Setup.cmd` は CPU、同梱サーバー、配置済みモデルのサイズとヘッダーを確認します。
コピー後に全体を照合する場合は PowerShell で次を実行します。

```powershell
Get-FileHash .\models\mobile.tmg -Algorithm SHA256
```

| ファイル | バイト数 | SHA-256 |
|---|---:|---|
| `mobile.tmg` | 19,857,521,024 | `b4ef441272f104ac3324a2df3385a03f7380aaa87c49948bfae241a6f4ecb575` |
| `mtp-mixed.gguf` | 1,498,246,592 | `572c0185db6a856e9123e8cf648f1bfad683c3d0315610e83920b493cf444f02` |
| `mtp-Qwen4-35B-A3B-Q4_K.gguf` | 1,578,429,920 | `7f8c0bb48b83d2cb25bc97d1106c6d751a8be588ef8dd4a109b18b15e86e33aa` |

## 開発者向け

`microtaro/rust_chat2` の `eda20fd` を基にした Windows 配布用の独立版です。
React 画面を Rust バイナリに埋め込み、[llama.cpp の固定版](https://github.com/ggml-org/llama.cpp/commit/26c4f74c721af944961d61e71f27a9ad41021027)
に [Tachyon 読み込み用パッチ](scripts/llama-tachyon-26c4f74.patch)、
[CPU と MTP の高速化パッチ](scripts/llama-tachyon-cpu-26c4f74.patch) の順で適用します。
高速化版の先読みはテキスト 1 系列、外付け MTP 1 層、先読み 1 トークンの設定で動作します。
コンソールに `Tachyon: one-token MTP, full vocabulary, reuse committed draft KV` と表示されれば、この経路が有効です。

Linux x86_64 で Git、MinGW-w64（x86_64 POSIX）、CMake、Ninja、Rust stable、
Node.js 22.12 以上、npm、Python 3.11 以上を用意し、リポジトリ直下で実行します。
依存関係の初回取得にはネットワークが必要です。ビルドに重みは不要です。

```bash
rustup target add x86_64-pc-windows-gnu
bash scripts/portable/build-win64.sh
```

ビルドの最後に `scripts/portable/stage.py` が設置フォルダの `rust-chat2.exe`、
`bin/llama-server.exe`、`THIRD_PARTY.txt`、`README-CP932.txt` を更新します。
対象ファイルに未コミットの変更がある場合は上書きせずに止まります。
動作と `git status` の差分を確認し、変更したソースと生成物を一緒にコミットしてください。
`npm ci` の後、`npm test` でフロントエンドと Rust のテストを実行できます。

配布版は Linux 上の Wine で動作確認しています。Windows 実機での初回確認では、
ブラウザの自動起動、複数ターンの会話、Ctrl+C での終了を確認してください。
