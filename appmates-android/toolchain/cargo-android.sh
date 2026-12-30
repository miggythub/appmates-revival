#!/bin/bash
cd ${REPO}
N=$NDKROOT
export THLE_CUSTOM_TOOLCHAIN=1 CMAKE_TOOLCHAIN_FILE_aarch64_linux_android=$N/tc.cmake CMAKE_GENERATOR=Ninja
export CC_aarch64_linux_android=$N/acc CXX_aarch64_linux_android=$N/a++ AR_aarch64_linux_android=/usr/bin/llvm-ar RANLIB_aarch64_linux_android=/usr/bin/llvm-ranlib CXXSTDLIB_aarch64_linux_android=c++_static
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$N/a++ CARGO_TARGET_AARCH64_LINUX_ANDROID_AR=/usr/bin/llvm-ar
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-L native=$N/sr/lib -C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-soname,libtouchHLE.so"
cargo build --release --target aarch64-linux-android --lib --no-default-features --features touchHLE_openal_soft_wrapper/static "$@"
