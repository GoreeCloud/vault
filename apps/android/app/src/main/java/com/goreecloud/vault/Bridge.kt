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
     * `marks` is asked which save is the newest, and `keys` for the passkeys of this
     * phone, during these calls only. `name` is what a person calls the phone.
     */
    external fun open(folder: ByteArray, starts: Long, marks: Marks, keys: Keys, name: ByteArray)

    /** `up`: seconds since it was started last, also while it slept. */
    external fun ask(message: ByteArray, up: Long): ByteArray

    /**
     * Look into the export of another password manager. `file` is an open file,
     * which Vault reads and closes. So its passwords are never in this part.
     */
    external fun lookInto(file: Int, up: Long): ByteArray

    /**
     * What the square code in a picture says, or nothing. `grey` has one byte for
     * each point, row by row. This needs no vault, so the camera may ask it at any
     * time.
     */
    external fun find(wide: Int, grey: ByteArray): ByteArray
}
