package com.pasich.encly.core.backup

import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class BackupExchangeTest {
    @Test
    fun rustExchange() {
        val dir = File(System.getenv("EXCHANGE_DIR"))
        fun phrase() = BackupSecret.RecoveryPhrase(("abandon ".repeat(11) + "about").toCharArray())
        val data = BackupPayloadCodec.decode(BackupCipher.open(File(dir, "request").readBytes(), phrase()))
        assertEquals(1, data.tasks.size)
        assertTrue(data.notes.single().value.contains("Interop"))
        val reply = data.copy(notes = listOf(data.notes.single().copy(title = "Kotlin reply")))
        File(dir, "reply").writeBytes(BackupCipher.seal(BackupPayloadCodec.encode(reply), phrase()))
    }
}
