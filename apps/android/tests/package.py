#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Looks at the app for real phones before anybody signs it.

Usage: package.py <folder of the build tools> <apk> <number of the build>
"""
import hashlib
import re
import subprocess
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
    need(not [n for n in file.namelist() if re.fullmatch(r"META-INF/.*\.(RSA|DSA|EC)", n)], "signed already")

with open(apk, "rb") as file:
    data = file.read()
print(f"Build {number}, {len(data)} bytes, SHA-256 {hashlib.sha256(data).hexdigest()}")
print("Permissions:", ", ".join(sorted(asks)))
