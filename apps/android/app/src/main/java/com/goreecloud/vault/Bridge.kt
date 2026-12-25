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

    /**
     * `starts`: how many times this phone was started, or -1 if it does not say.
     * `marks` is asked which save is the newest, during these calls only.
     */
    external fun open(folder: ByteArray, starts: Long, marks: Marks)

    /** `up`: seconds since it was started last, also while it slept. */
    external fun ask(message: ByteArray, up: Long): ByteArray

    /**
     * Look into the export of another password manager. `file` is an open file,
     * which Vault reads and closes. So its passwords are never in this part.
     */
    external fun lookInto(file: Int, up: Long): ByteArray
}
