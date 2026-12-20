# Fukidashi Mobile

Flutter UI for the shared Fukidashi Rust engine. The first Android test target is a 64-bit ARM phone running Android 7.0 or later. Model weights are downloaded separately.

## First chapter

1. Open **Models → Install essentials**. Pick the source language, review the total size and confirm. The router compares English and Latin candidates and uses Han alongside Japanese. The installer also includes the comic detector, script ID, text detection and LaMa. Individual downloads are checked against the pinned size and SHA-256. Use **+** for a compatible custom CTC recognizer with its dictionary.
2. In **API & Models**, add an OpenAI-compatible endpoint, key and model. Health Check sends `hi` and can incur a provider charge. Keys use the platform secure store. The translation service receives text. The on-device 1.8B GGUF translator is pending, so automatic translation currently requires an endpoint.
3. Pick a target language and select a folder or multiple PNG, JPEG or WebP pages. Fukidashi copies the pages into app storage. **Manual Mode** opens the editor without automatic translation.
4. Keep the app in the foreground during import and translation. After an interruption open **QA Editor** and resume the pending job with its original target language. Completed pages use the Rust checkpoint. An in-flight API call can be repeated if the app dies before its response is saved.
5. Tap a box to edit. Pinch to zoom with drawing tools off. Use region OCR to translate missed dialogue, restore the original art under a removed box, or mark an area for review. Wait for a successful save before closing the app.
6. **Approve & Export** shares CBZ, PDF, both, or ZIP. Save the result outside the app before uninstalling. Clearing the project search index preserves jobs. The library indexes app-owned projects. A .fuki link references an existing job and cannot transfer pages by itself.

## Android development build

Run from this directory inside the full repository. Use Flutter 3.44.2, JDK 21, Android SDK 36, NDK 28.2.13676358, a current Rust toolchain and a Linux or macOS host. Set ANDROID_HOME to the SDK root.

```sh
flutter pub get
rustup target add aarch64-linux-android
bash tool/native-android.sh
dart analyze lib test
flutter test --no-pub
flutter build apk --release --split-per-abi --target-platform android-arm64
```

The template currently signs for development. Configure a stable private signing key before distributing updates. Install only the arm64-v8a APK. The app loads the Rust library via Dart FFI and uses ONNX Runtime Android from Maven. Keep the native and Flutter lockfiles together. Rebuild the native library whenever the shared Rust code changes.

## iPhone device build

Requires macOS, Xcode, device signing, the Rust aarch64-apple-ios target and an arm64 dynamic onnxruntime.framework compatible with the shared engine. Set ORT_FRAMEWORK to the framework path. Run flutter pub get, bash tool/native-ios.sh and flutter build ios on the Mac. Check signing, file access, Keychain and inference on device. This target has not been built or tested here.

## Native smoke test

On Linux with Pillow installed, run from mobile/

```sh
cargo build --manifest-path native/Cargo.toml --locked
python3 tool/native_smoke.py native/target/debug/libfukidashi_mobile_native.so
```

The smoke test uses generated pages and needs no API key. It checks import order, events, render, removal with restoration, CBZ and PDF. Flutter tests cover the project index, catalog, navigation, narrow screens and QA startup. Neither suite substitutes for testing pickers, native loading and sharing on a physical phone.
