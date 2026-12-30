# Building AppMATes Revival

Get the code with its submodules, plus Boost, as touchHLE's own guide explains
([docs/touchHLE/README.md](docs/touchHLE/README.md) and `dev-docs/building.md`):

    git clone --recurse-submodules https://github.com/miggythub/appmates-revival

## What is where

- `src/`, `vendor/`: touchHLE 0.3.0 (commit 8eb3418) with our changes. The first
  commit here is the original, without its `AGENTS.md`, `CLAUDE.md` and `.github`, so
  `git diff` against it shows every change.
- `src/cheats.rs`: cheats and small patches to the game in memory.
- `src/gles/gles2.rs`, `src/frameworks/opengles/gles2_guest.rs`: OpenGL ES 2.
- `appmates-android/`: the Android app. `StartActivity` picks the `.ipa` and holds the
  cheat switches; `GameActivity` runs the emulator.

## On a computer (for testing)

    cargo run --release -- "path/to/CarsAppMates.app"

`CarsAppMates.app` is in the `.ipa`, which is a zip file, under `Payload/`. For cheats,
put a `cheats.txt` with one name per line in the folder you run it from. The names are
in `StartActivity.java`. This was only run on Linux.

## For Android

The released app was built without Google's NDK, using the scripts in
`appmates-android/toolchain/`. They record exactly how it was made, but they expect a
folder prepared by hand: Android's libc headers (bionic), LLVM's runtimes, the OpenGL
and OpenSL registries, and the Rust standard library for `aarch64-linux-android`.

    export NDKROOT=/path/to/that/folder AOSP=/path/to/the/android/sources REPO=$PWD
    (cd vendor/SDL && git apply ../../appmates-android/sdl-audio.patch)
    appmates-android/toolchain/cargo-android.sh     # libtouchHLE.so
    appmates-android/toolchain/bsdl.sh              # libSDL2.so
    appmates-android/pack.sh AppMATesRevival.apk    # packs and signs

The normal way, with the NDK and `cargo-ndk` as in touchHLE's guide, should also work
for the two libraries, but **has not been tried with these changes**. A pull request
that makes this simpler would be very welcome.
