# rust_chat2 for Tachyon Mobile

[日本語](./README.md) · **English**

Run Qwen4-35B-A3B-Tachyon-Mobile locally on a Windows PC using only the CPU.
The repository includes the Windows executables and a Japanese-language chat interface.
**The only model file you need is `mobile.tmg`.** Since v0.2.0, you can also add a separate multi-token prediction (MTP) model to predict one token ahead.

**v0.3.0** speeds up the CPU inference server. You can keep using the main model and MTP files from v0.2.0.

## CPU benchmarks

### All weights in memory (Windows build)

We ran the [v0.3.0](https://github.com/microtaro/rust_chat2-tachyon/releases/tag/v0.3.0) Windows inference server under Wine on Linux.
The test PC had an Intel Core i9-10900K and about 121 GiB of RAM. We used 10 CPU threads and no GPU.

| Configuration | Weights in memory | Generation speed | Median time to complete a response |
|---|---:|---:|---:|
| Main model only (no MTP) | 19.86 GB | 13.93 tokens/s | 8.68 s |
| Main model with mixed MTP (1 token ahead) | 21.36 GB | 17.08 tokens/s | 7.60 s |

After loading the model and warming it up, we tested four SQL prompts and four questions in Japanese.
We measured generation speed from the second token onward. Response times include prompt processing.
The memory figures cover the weights alone. The operating system and the app need additional memory.

### Memory limits of 8 GiB and 6 GiB (experimental Linux build)

We used 10 threads on the same CPU and capped the memory available to inference and its cache.
At both limits, the server completed three SQL prompts and three questions in Japanese without using swap.
The table shows generation speed in tokens per second after warm-up.

| Memory limit | Main model only, original | Main model only, optimized | Mixed MTP, optimized |
|---|---:|---:|---:|
| 8 GiB | 11.28–11.89 | 11.64 | 14.73–15.22 |
| 6 GiB | 9.92–10.10 | 10.63 | 11.11–11.66 |

At each limit, we ran the original version twice, the optimized main model alone once, and the optimized mixed MTP configuration four times with different cache allocations. Ranges show the minimum and maximum across runs.

With mixed MTP, lowering the limit from 8 GiB to 6 GiB increased the total time for all six prompts **from about 42–43 seconds to about 55–57 seconds**.
The amount of data read from the NVMe SSD for those prompts rose from 32.68–37.04 GB to 62.78–72.50 GB.

This experiment used a Linux-only weight cache and restricted MTP predictions to a subset of the vocabulary.
**We have not tested compatibility or speed on Windows PCs with 6 GB or 8 GB of installed RAM.**

## Update an existing installation

Close the app. Open PowerShell in the folder you cloned with Git and run the following commands.
You can keep the main model and MTP files in `models`.

```powershell
git pull --ff-only
.\Setup.cmd
.\Start.cmd
```

## Install with Git

On Windows, open PowerShell in a folder where you have write access. Make sure Git is available, then run the following commands.

```powershell
git clone https://github.com/microtaro/rust_chat2-tachyon.git
cd rust_chat2-tachyon
.\Setup.cmd
```

Cloning the repository also downloads the executables. You can run setup before adding the weights.
If your previous installation has no `.git` directory, move your existing weights into the `models` folder in the new clone.

## Add the model and start the app

Sign in to [Hugging Face](https://huggingface.co/microtaro/Qwen4-Tachyon-Mobile-CPU) and request access to the model. Approval is automatic.
Download [mobile.tmg](https://huggingface.co/microtaro/Qwen4-Tachyon-Mobile-CPU/blob/main/mobile.tmg) and place it in `models`.
**If you already have `mobile.tmg`, you can use it as is.** The same file works with or without MTP.

```powershell
.\Start.cmd
```

You can also double-click `Start.cmd`. Your browser opens when the model finishes loading.
If it stays closed, open the URL shown in the startup console in a browser on the same PC.

The main files should be arranged as follows.

```text
rust_chat2-tachyon/
├── Setup.cmd
├── Start.cmd
├── rust-chat2.exe
├── bin/
│   └── llama-server.exe
├── models/
│   ├── mobile.tmg                         ← required
│   ├── mtp-mixed.gguf                     ← optional
│   └── mtp-Qwen4-35B-A3B-Q4_K.gguf        ← optional
├── README.txt
├── README-CP932.txt
└── THIRD_PARTY.txt
```

To quit, press Ctrl+C in the startup console. Once the app has stopped, you can move the entire folder to another drive.
The executable locates the server and model relative to its own directory, so you can leave paths and environment variables unchanged.
Settings saved in your browser stay with that browser.

## Try speculative decoding with MTP (optional)

Add either of these files to `models`, keep its original filename, and restart the app.

- [Mixed MTP (about 1.50 GB)](https://huggingface.co/microtaro/Qwen4-Tachyon-Mobile-CPU/blob/main/mtp-mixed.gguf) uses the filename `mtp-mixed.gguf`. Its vocabulary input and output weights use Q4_K, as in the main model. Its internal weights come from the earlier Q8 version.
- [Unsloth Q4_K (about 1.58 GB)](https://huggingface.co/unsloth/Qwen4-35B-A3B-GGUF/blob/3260a77d6f04ad2a5b227b1915b6a1d148140fad/MTP/mtp-Qwen4-35B-A3B-Q4_K.gguf) uses the filename `mtp-Qwen4-35B-A3B-Q4_K.gguf`.

| Extra files next to `mobile.tmg` | Mode selected at startup |
|---|---|
| None | No MTP (`MTPなし`) |
| Mixed MTP only | Mixed MTP (`混合MTP`) |
| Unsloth Q4_K only | `Q4_K MTP` |
| Both | Mixed MTP (`混合MTP`) |

To switch modes, use the model selector at the top of the screen and press `LOAD`.
You can select `MTPなし` (no MTP) while leaving the files in place. Each time you start the app, it selects the mode shown in the table.
The server loads at most one MTP file at a time. You can turn thinking on or off independently.

The bundled `llama-server` uses AVX2 and avoids redundant calculations during speculative decoding.
At each position, MTP proposes one token from the full vocabulary and the main model verifies it.
Your temperature and thinking settings still apply.
Speed depends on your PC and the prompt. Responses may differ from those generated with MTP off.

The app ignores GGUF files with other names. If an MTP file has an unexpected size or header, the app warns you and skips it.
If the app fails to start, close it, move the optional MTP files out of `models`, and start it again.

## If the Japanese text looks garbled

You can read this guide in your browser. The bundled Japanese `README.txt` uses UTF-8 with a byte order mark (BOM).
If the text looks garbled on Japanese Windows, open **`README-CP932.txt`** for the same instructions.
If your editor lets you choose the encoding, select Shift_JIS (Windows-31J).

## System requirements

- Windows 10 or 11 (x64), a browser, and a CPU that supports AVX2, FMA, F16C, and BMI2.
- The main model is about 19.86 GB. Allow extra RAM and disk space for the operating system, the app, and inference.
- You can run the packaged build without administrator privileges, Rust, Node.js, Python, or a GPU.
- This build supports text only. The default context window is 8,192 tokens. The default thread count depends on the number of physical CPU cores. MTP is optional.
- The app connects locally to `127.0.0.1`. The browser interface normally uses port 5109 and selects a free port if that port is busy.

## Verify the model files

Download the weights separately. The repository does not include them, and the app does not download them automatically.
Renaming the original `.tm` file will not work. The app requires `mobile.tmg` and the bundled server. A standard GGUF file or an unmodified `llama-server` cannot replace them.

`Setup.cmd` checks the CPU, the bundled server, and the sizes and headers of the model files you installed.
To verify the entire main model after copying it, run this command in PowerShell and compare the result with the table.

```powershell
Get-FileHash .\models\mobile.tmg -Algorithm SHA256
```

| File | Bytes | SHA-256 |
|---|---:|---|
| `mobile.tmg` | 19,857,521,024 | `b4ef441272f104ac3324a2df3385a03f7380aaa87c49948bfae241a6f4ecb575` |
| `mtp-mixed.gguf` | 1,498,246,592 | `572c0185db6a856e9123e8cf648f1bfad683c3d0315610e83920b493cf444f02` |
| `mtp-Qwen4-35B-A3B-Q4_K.gguf` | 1,578,429,920 | `7f8c0bb48b83d2cb25bc97d1106c6d751a8be588ef8dd4a109b18b15e86e33aa` |

## For developers

This standalone Windows distribution is based on commit `eda20fd` of `microtaro/rust_chat2`.
The Rust binary embeds the React interface. To build the server, start with the [pinned llama.cpp revision](https://github.com/ggml-org/llama.cpp/commit/26c4f74c721af944961d61e71f27a9ad41021027).
Apply the [Tachyon loader patch](scripts/llama-tachyon-26c4f74.patch) first, followed by the [CPU and MTP optimization patch](scripts/llama-tachyon-cpu-26c4f74.patch).

The optimized speculative decoding path supports one text sequence, one external MTP layer, and one draft token at a time.
The following console message confirms that this path is active.

`Tachyon: one-token MTP, full vocabulary, reuse committed draft KV`

On Linux x86_64, install Git, MinGW-w64 (x86_64 POSIX), CMake, Ninja, stable Rust, Node.js 22.12 or later, npm, and Python 3.11 or later.
Run these commands from the repository root. The first build needs a network connection to fetch dependencies. You can build without the model weights.

```bash
rustup target add x86_64-pc-windows-gnu
bash scripts/portable/build-win64.sh
```

At the end of the build, `scripts/portable/stage.py` updates `rust-chat2.exe`, `bin/llama-server.exe`, `THIRD_PARTY.txt`, and `README-CP932.txt` in the installation folder.
The script stops before overwriting any of these files if they have uncommitted changes.
Test the app, review `git status` and the diff, then commit the changed source files and build artifacts together.
After `npm ci`, run `npm test` to test both the frontend and the Rust code.

We tested the packaged build under Wine on Linux. On your first run on a Windows PC, check that the browser opens automatically, you can exchange multiple messages in a conversation, and Ctrl+C stops the app.
