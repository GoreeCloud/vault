// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

/**
 * Vault itself, which both apps share. It is written in Rust, and
 * `apps/android/bridge` answers these calls. One thread at a time.
 */
internal object Bridge {
    init {
        System.loadLibrary("vault_bridge")
    }

    external fun open(folder: ByteArray)

    external fun ask(message: ByteArray): ByteArray
}
