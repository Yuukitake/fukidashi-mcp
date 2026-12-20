#!/usr/bin/env bash
# macOS device build. Supply the arm64 dynamic ONNX Runtime framework.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${ORT_FRAMEWORK:?Set ORT_FRAMEWORK to the arm64 onnxruntime.framework folder}"
test -f "$ORT_FRAMEWORK/onnxruntime"
file "$ORT_FRAMEWORK/onnxruntime" | grep -q 'dynamically linked shared library'
xcrun lipo -verify_arch arm64 "$ORT_FRAMEWORK/onnxruntime"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/native/target}"
cargo build --locked --manifest-path native/Cargo.toml --target aarch64-apple-ios --release -j "${JOBS:-2}"
mkdir -p ios/Native
cp "$CARGO_TARGET_DIR/aarch64-apple-ios/release/libfukidashi_mobile_native.a" ios/Native/
ditto "$ORT_FRAMEWORK" ios/Native/onnxruntime.framework

