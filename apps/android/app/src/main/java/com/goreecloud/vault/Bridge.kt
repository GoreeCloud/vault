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

    /** `starts`: how many times this phone was started, or -1 if it does not say. */
    external fun open(folder: ByteArray, starts: Long)

    /** `up`: seconds since it was started last, also while it slept. */
    external fun ask(message: ByteArray, up: Long): ByteArray
}
