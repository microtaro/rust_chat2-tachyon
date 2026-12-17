rust_chat2  /  Tachyon Mobile  /  Windows x64  /  CPU
UTF-8: README.txt   |   Japanese Windows (Shift_JIS): README-CP932.txt

1. Git で取得したフォルダがアプリの設置場所です。ZIP 版の場合は展開してください。
   書き込みのできるローカルフォルダを使ってください。
2. 設置フォルダの PowerShell で次のコマンドを実行します。
   .\Setup.cmd
   重みがなくても準備できます。Rust、Node.js、Python、管理者権限は不要です。
3. 変換済みの mobile.tmg を models フォルダに置きます。
   .tm の名前を変えたものや、通常の GGUF は使えません。
4. Start.cmd をダブルクリックします。
   初回の読込後に既定のブラウザで開きます。開かないときは画面に表示された
   http://127.0.0.1:.../ を同じPC上で開いてください。
   終了するときは起動時のコンソールで Ctrl+C を押します。

  rust-chat2.exe             チャット本体と画面
  bin\llama-server.exe       Tachyon 専用サーバー
  models\mobile.tmg          重み（別途用意）

別途必要なデータは mobile.tmg だけです。フォルダを移すときは終了後に
bin と models を含めたフォルダ全体を移してください。ドライブ名の設定は不要です。
重みの確認には Setup.cmd を再実行できます。ファイルサイズとヘッダを調べます。
モデルの内容や既存設定を上書きしません。アプリと推論の通信はこのPC内で完結します。

Windows 10/11 x64、AVX2・FMA・F16C・BMI2対応のCPU用。
コンテキストは初期値8,192。MTPと画像入力は使用しません。
会話履歴などのブラウザデータは別PCへ引き継がれません。
サーバーは llama.cpp 26c4f74 にTachyon専用の読出しを追加したものです。

配布元で確認した mobile.tmg のサイズと SHA-256
19,857,521,024 bytes
b4ef441272f104ac3324a2df3385a03f7380aaa87c49948bfae241a6f4ecb575
