#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Looks at the app for real phones before anybody signs it.

Usage: package.py <folder of the build tools> <apk> <number of the build>
"""
import hashlib
import re
import subprocess
import struct
import sys
import zipfile

tools, apk, number = sys.argv[1:]


def aapt2(*what):
    return subprocess.run([f"{tools}/aapt2", "dump", *what, apk], check=True, capture_output=True, text=True).stdout


def need(good, why):
    if not good:
        sys.exit(f"package.py: {why}")


badging = aapt2("badging")
need(f"package: name='com.goreecloud.vault.preview' versionCode='{number}' versionName='0.0.0-preview.{number}'" in badging, "another app or version")
need("application-debuggable" not in badging, "a cable could read its files")
need("application-label:'Vault preview'" in badging, "another name under the icon")
need("minSdkVersion:'30'" in badging or "sdkVersion:'30'" in badging, "another oldest Android")

# Whatever a library brings along would show up here, above all the network.
asks = set(re.findall(r"uses-permission: name='([^']+)'", aapt2("permissions")))
own = "com.goreecloud.vault.preview.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION"
allowed = {"android.permission.HIDE_OVERLAY_WINDOWS", "android.permission.USE_BIOMETRIC", "android.permission.CAMERA"}
need(asks - {own} == allowed, f"other permissions: {sorted(asks)}")

with zipfile.ZipFile(apk) as file:
    native = {name for name in file.namelist() if name.startswith("lib/")}
    need("lib/arm64-v8a/libvault_bridge.so" in native, "Vault itself is missing")
    need(all(name.startswith("lib/arm64-v8a/") for name in native), f"parts for other phones: {sorted(native)}")
    need(not [n for n in file.namelist() if re.fullmatch(r"META-INF/(?:[^/]+\.(?:RSA|DSA|EC|SF)|SIG-[^/]+)", n, re.IGNORECASE)], "JAR signature material already present")

with open(apk, "rb") as file:
    data = file.read()
# Android v2/v3 signatures are not ZIP entries. Reject their signing block,
# including a malformed one, rather than mistaking it for an unsigned APK.
# https://source.android.com/docs/security/features/apksigning/v2
eocd = data.rfind(b"PK\x05\x06", max(0, len(data) - 65557))
need(eocd >= 0 and eocd + 22 <= len(data), "invalid ZIP end")
disk, cd_disk, disk_entries, entries, cd_size, cd_offset, comment = struct.unpack_from("<4H2IH", data, eocd + 4)
need(disk == cd_disk == 0 and disk_entries == entries and entries != 0xffff
     and cd_offset + cd_size == eocd and eocd + 22 + comment == len(data),
     "unsupported APK ZIP layout")
need(cd_offset >= 16 and data[cd_offset - 16:cd_offset] != b"APK Sig Block 42",
     "APK signing block already present")
print(f"Build {number}, {len(data)} bytes, SHA-256 {hashlib.sha256(data).hexdigest()}")
print("Permissions:", ", ".join(sorted(asks)))
