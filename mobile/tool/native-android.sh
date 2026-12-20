#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
: "${ANDROID_HOME:?Set ANDROID_HOME to your Android SDK}"
ndk="${ANDROID_NDK_HOME:-$ANDROID_HOME/ndk/28.2.13676358}"
case "$(uname -s)" in
  Linux) host=linux-x86_64 ;;
  Darwin) host=darwin-x86_64 ;;
  *) echo "Use a Linux or macOS build host." >&2; exit 2 ;;
esac
bin="$ndk/toolchains/llvm/prebuilt/$host/bin"
export CC_aarch64_linux_android="$bin/aarch64-linux-android24-clang"
export CXX_aarch64_linux_android="$bin/aarch64-linux-android24-clang++"
export AR_aarch64_linux_android="$bin/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CC_aarch64_linux_android"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/native/target}"
test -x "$CC_aarch64_linux_android"
cargo build --locked --manifest-path native/Cargo.toml --target aarch64-linux-android --lib --release -j "${JOBS:-2}"
dest=android/app/src/main/jniLibs/arm64-v8a
mkdir -p "$dest"
"$bin/llvm-strip" --strip-unneeded -o "$dest/libfukidashi_mobile_native.so" "$CARGO_TARGET_DIR/aarch64-linux-android/release/libfukidashi_mobile_native.so"
"$bin/llvm-readelf" --dyn-syms --wide "$dest/libfukidashi_mobile_native.so" | grep ' fuki_'
