#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-only
# Builds Vault itself for phones, and for the emulator on a computer.
# Usage: ANDROID_NDK_HOME=<folder of NDK 28> ./native.sh
set -euo pipefail
cd "$(dirname "$0")"
bin="${ANDROID_NDK_HOME:?}/toolchains/llvm/prebuilt/linux-x86_64/bin"
for pair in arm64-v8a:aarch64-linux-android x86_64:x86_64-linux-android; do
  abi="${pair%%:*}" target="${pair##*:}"
  name="${target//-/_}"
  export "CC_$name=$bin/${target}30-clang" "AR_$name=$bin/llvm-ar"
  export "CARGO_TARGET_${name^^}_LINKER=$bin/${target}30-clang"
  cargo +1.99.1 build --manifest-path bridge/Cargo.toml --release --locked --lib --target "$target"
  install -D "bridge/target/$target/release/libvault_bridge.so" "app/src/main/jniLibs/$abi/libvault_bridge.so"
done
