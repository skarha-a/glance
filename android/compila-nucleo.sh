#!/bin/sh
# Compila glance-android (Rust) per i telefoni (arm64) e lo copia in jniLibs.
set -e
cd "$(dirname "$0")/.."
# Niente percorsi di questa macchina dentro la libreria (finisce nell'APK pubblicato).
export RUSTFLAGS="${RUSTFLAGS:---remap-path-prefix=$HOME=~}"
DIR="${CARGO_TARGET_DIR:-target}"
NDK="$HOME/Android/Sdk/ndk/30.0.16248370"
BIN="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
for T in aarch64-linux-android x86_64-linux-android; do
  U=$(echo $T | tr a-z- A-Z_); u=$(echo $T | tr - _)
  export CARGO_TARGET_${U}_LINKER="$BIN/${T}31-clang"; export CC_${u}="$BIN/${T}31-clang"; export AR_${u}="$BIN/llvm-ar"
  nice -n 19 cargo build --release -p glance-android --target $T
done
mkdir -p android/app/src/main/jniLibs/arm64-v8a android/app/src/main/jniLibs/x86_64
cp "$DIR"/aarch64-linux-android/release/libglance_android.so android/app/src/main/jniLibs/arm64-v8a/
cp "$DIR"/x86_64-linux-android/release/libglance_android.so android/app/src/main/jniLibs/x86_64/
