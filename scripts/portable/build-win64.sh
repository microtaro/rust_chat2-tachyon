#!/usr/bin/env bash
# Linux developer build. End users only need the resulting ZIP and mobile.tmg.
set -euo pipefail
cd "$(dirname "$0")/../.."
pin=26c4f74c721af944961d61e71f27a9ad41021027
U=$PWD/.runtime/llama.cpp-tachyon
patch=$PWD/scripts/llama-tachyon-26c4f74.patch
if [[ ! -e $U ]]; then
    mkdir -p "$PWD/.runtime"
    git init -q "$U"
    git -C "$U" fetch --depth=1 https://github.com/ggml-org/llama.cpp.git "$pin"
    git -C "$U" checkout --detach FETCH_HEAD
    git -C "$U" apply "$patch"
fi
[[ $(git -C "$U" rev-parse HEAD) == "$pin" ]] || { echo "Unexpected llama.cpp revision" >&2; exit 1; }
git -C "$U" apply --reverse --check "$patch"
# Accept either a freshly patched checkout or the existing v0.2.0 loader.
# A conflicting edit should fail here, before building a stale binary.
fast=$PWD/scripts/llama-tachyon-cpu-26c4f74.patch
if git -C "$U" apply --check "$fast" 2>/dev/null; then
    git -C "$U" apply "$fast"
fi
git -C "$U" apply --reverse --check "$fast"
x=$PWD/.runtime/win
export PATH=$x/tool/usr/bin:$PATH
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
root=${MINGW_ROOT:-$(dirname "$(dirname "$(command -v x86_64-w64-mingw32-gcc)")")/x86_64-w64-mingw32}
# Keep developer home directories out of diagnostic strings in both executables.
export CFLAGS="${CFLAGS:-} '-ffile-prefix-map=$PWD=.'"
export CXXFLAGS="${CXXFLAGS:-} '-ffile-prefix-map=$PWD=.'"
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo"$'\x1f'"--remap-path-prefix=$PWD=."
mkdir -p "$x"
cmake -G Ninja -S "$U" -B "$x/server" -DCMAKE_BUILD_TYPE=Release -DCMAKE_SYSTEM_NAME=Windows -DCMAKE_SYSTEM_PROCESSOR=x86_64 \
 -DCMAKE_C_COMPILER=x86_64-w64-mingw32-gcc -DCMAKE_CXX_COMPILER=x86_64-w64-mingw32-g++ -DCMAKE_RC_COMPILER=x86_64-w64-mingw32-windres \
 -DCMAKE_FIND_ROOT_PATH="$root" -DCMAKE_FIND_ROOT_PATH_MODE_PROGRAM=NEVER -DCMAKE_FIND_ROOT_PATH_MODE_LIBRARY=ONLY -DCMAKE_FIND_ROOT_PATH_MODE_INCLUDE=ONLY -DCMAKE_FIND_ROOT_PATH_MODE_PACKAGE=ONLY \
 -DCMAKE_EXE_LINKER_FLAGS="-static -static-libgcc -static-libstdc++ -s -Wl,--stack,8388608" -DBUILD_SHARED_LIBS=OFF -DGGML_STATIC=ON \
 -DGGML_CPU=ON -DGGML_NATIVE=OFF -DGGML_AVX=ON -DGGML_AVX2=ON -DGGML_BMI2=ON -DGGML_FMA=ON -DGGML_F16C=ON -DGGML_SSE42=ON -DGGML_CUDA=OFF -DGGML_BLAS=OFF -DGGML_OPENMP=OFF \
 -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_EXAMPLES=OFF -DLLAMA_BUILD_SERVER=ON -DLLAMA_BUILD_TOOLS=ON -DLLAMA_BUILD_UI=OFF -DLLAMA_USE_PREBUILT_UI=OFF -DLLAMA_OPENSSL=OFF -DLLAMA_BUILD_APP=OFF -DLLAMA_CONNECT=OFF
cmake --build "$x/server" --target llama-server -j8
npm ci --no-audit --no-fund
PORT=3109 VITE_PORT=5109 VITE_PJ_NAME=rust_chat2 npm run build:frontend
cargo build --locked --features portable --bin rust-chat2 --release --target x86_64-pc-windows-gnu -j 6
# MinGW import library symbols can include absolute build paths.
x86_64-w64-mingw32-strip --strip-all target/x86_64-pc-windows-gnu/release/rust-chat2.exe
python3 scripts/portable/package.py
