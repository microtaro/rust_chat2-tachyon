rust_chat2  /  Tachyon Mobile  /  Windows x64  /  CPU
UTF-8: README.txt   |   Japanese Windows (Shift_JIS): README-CP932.txt

1. PowerShell で書き込み可能な場所にアプリを取得します。
   git clone https://github.com/microtaro/rust_chat2-tachyon.git
   cd rust_chat2-tachyon
2. 設置フォルダの PowerShell で次のコマンドを実行します。
   .\Setup.cmd
   重みがなくても準備できます。Rust、Node.js、Python、管理者権限は不要です。
3. 変換済みの mobile.tmg を models フォルダに置きます。
   すでにある場合は再取得不要です。配布先は次のページです。
   https://huggingface.co/microtaro/Qwen4-Tachyon-Mobile-CPU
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
コンテキストは初期値8,192。画像入力は使用しません。
会話履歴などのブラウザデータは別PCへ引き継がれません。
サーバーは llama.cpp 26c4f74 にTachyon用の読出しとCPU高速化を追加したものです。
v0.3.0 では推論サーバーを更新しました。従来の本体とMTPはそのまま使えます。
Git からの更新は、終了後に設置フォルダで git pull --ff-only を実行してから
Setup.cmd、Start.cmd の順で行ってください。

配布元で確認した mobile.tmg のサイズと SHA-256
19,857,521,024 bytes
b4ef441272f104ac3324a2df3385a03f7380aaa87c49948bfae241a6f4ecb575

外付け MTP を使う場合のみ、次のファイルを models に置きます。
  mtp-mixed.gguf                   混合版 (本体と同じ配布先)
  mtp-Qwen4-35B-A3B-Q4_K.gguf      Unsloth 公開版 (README.md のリンク参照)

アプリ起動時は混合版、公開版、MTPなしの順に選びます。
起動後はモデル選択欄から切り替える方式を選び、LOAD を押します。
設定を変えても次回の起動時にはファイルの有無で選び直します。
先読みは全語彙から1トークンを提案し、本体が検証します。
先読みの効果はPCや質問により変わり、回答が変わる場合があります。
サイズやヘッダが違うMTPは警告して除外します。

mtp-mixed.gguf  1,498,246,592 bytes
572c0185db6a856e9123e8cf648f1bfad683c3d0315610e83920b493cf444f02
mtp-Qwen4-35B-A3B-Q4_K.gguf  1,578,429,920 bytes
7f8c0bb48b83d2cb25bc97d1106c6d751a8be588ef8dd4a109b18b15e86e33aa
