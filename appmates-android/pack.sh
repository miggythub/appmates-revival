#!/bin/bash
set -e
cd "$(dirname "$0")"; OUT=$(realpath -m "${1:-AppMATesRevival.apk}"); unset JAVA_TOOL_OPTIONS _JAVA_OPTIONS
# Run toolchain/cargo-android.sh and toolchain/bsdl.sh first. NDKROOT is the folder they used.
# Needs: javac, dalvik-exchange, zipalign, apksigner, llvm-strip, zip, aapt2 (pip install aapt2), libandroid-23-java
A2=${AAPT2:-$(python3 -c "import aapt2,os;print(os.path.join(os.path.dirname(aapt2.__file__),'bin/Linux/aapt2'))")}; chmod +x "$A2" 2>/dev/null || true; T=$(cd ..; pwd)
# Your own signing key, made on the first build. Keep it: updates only install over an app signed with the same key.
KEY=${KEYSTORE:-$PWD/my.keystore}; PASS=${KEYSTORE_PASS:-revival}
[ -f "$KEY" ] || keytool -genkeypair -keystore "$KEY" -storepass "$PASS" -keypass "$PASS" -alias key -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=AppMATes Revival"
rm -rf cls bld; mkdir -p cls bld/classes bld/lib/arm64-v8a bld/assets
javac -source 8 -target 8 -nowarn -bootclasspath /usr/share/java/com.android.android-23.jar -sourcepath stubs -d cls $(find src -name '*.java') 2>&1 | grep -A3 "error:" && exit 1
rm -rf cls/android; (cd cls; dalvik-exchange --dex --min-sdk-version=24 --output=../bld/classes.dex .)
$A2 compile --dir res -o bld/res.zip
$A2 link -o bld/base.apk --manifest AndroidManifest.xml -I /usr/share/java/com.android.android-23.jar bld/res.zip
cp $T/touchHLE_default_options.txt bld/assets/; cp -r $T/touchHLE_dylibs $T/touchHLE_fonts $T/licenses bld/assets/
for l in $T/target/aarch64-linux-android/release/libtouchHLE.so $NDKROOT/sr/lib/libSDL2.so; do llvm-strip --strip-unneeded -o bld/lib/arm64-v8a/$(basename $l) $l; done
cd bld; zip -qr base.apk classes.dex assets lib; zipalign -f -p 4 base.apk al.apk
apksigner sign --ks "$KEY" --ks-pass "pass:$PASS" --min-sdk-version 24 --out "$OUT" al.apk; rm -f "$OUT.idsig"; ls -la "$OUT"
