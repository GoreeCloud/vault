#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Synthetic tests of the unsigned preview package gate (not an APK build)."""
import pathlib
import struct
import subprocess
import sys
import tempfile
import unittest
import zipfile

CHECK = pathlib.Path(__file__).with_name("package.py").resolve()


class PackageGate(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = pathlib.Path(self.tmp.name)
        self.apk = self.root / "preview.apk"
        aapt = self.root / "aapt2"
        aapt.write_text("""#!/bin/sh
case "$2" in
badging)
cat <<'EOF'
package: name='com.goreecloud.vault.preview' versionCode='7' versionName='0.0.0-preview.7'
application-label:'Vault preview'
sdkVersion:'30'
EOF
;;
permissions)
cat <<'EOF'
uses-permission: name='android.permission.HIDE_OVERLAY_WINDOWS'
uses-permission: name='android.permission.USE_BIOMETRIC'
uses-permission: name='android.permission.CAMERA'
EOF
;;
*) exit 1;;
esac
""")
        aapt.chmod(0o755)

    def make(self, extra=None):
        with zipfile.ZipFile(self.apk, "w") as z:
            z.writestr("lib/arm64-v8a/libvault_bridge.so", b"synthetic")
            if extra:
                z.writestr(extra, b"synthetic")

    def check(self):
        return subprocess.run([sys.executable, "-I", "-B", str(CHECK),
                               str(self.root), str(self.apk), "7"],
                              capture_output=True, text=True)

    def test_unsigned(self):
        self.make()
        self.assertEqual(self.check().returncode, 0)

    def test_jar_signature_material(self):
        for name in ("META-INF/TEST.RSA", "META-INF/test.sf", "META-INF/SIG-TEST"):
            with self.subTest(name=name):
                self.make(name)
                result = self.check()
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("JAR signature material", result.stderr)

    def test_apk_signing_block(self):
        self.make()
        data = self.apk.read_bytes()
        end = data.rfind(b"PK\x05\x06")
        offset = struct.unpack_from("<I", data, end + 16)[0]
        # A synthetic marker with the v2/v3 container framing. No signing keys.
        block = struct.pack("<QQ", 24, 24) + b"APK Sig Block 42"
        updated = bytearray(data[:offset] + block + data[offset:])
        struct.pack_into("<I", updated, end + len(block) + 16, offset + len(block))
        self.apk.write_bytes(updated)
        with zipfile.ZipFile(self.apk) as z:
            self.assertIn("lib/arm64-v8a/libvault_bridge.so", z.namelist())
        result = self.check()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("APK signing block", result.stderr)

    def test_other_architecture(self):
        self.make("lib/x86_64/libvault_bridge.so")
        result = self.check()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("parts for other phones", result.stderr)


if __name__ == "__main__":
    unittest.main()
