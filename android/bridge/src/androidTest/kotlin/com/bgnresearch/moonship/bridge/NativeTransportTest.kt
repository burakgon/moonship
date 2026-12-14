package com.bgnresearch.moonship.bridge

import androidx.test.ext.junit.runners.AndroidJUnit4
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class NativeTransportTest {
    @Test fun nativeKeyOperationsAndStorageRoundTrip() = runBlocking {
        val (key, public) = SSH.generateKey()
        assertTrue(public.startsWith("ssh-ed25519 "))
        assertEquals(public, SSH.publicKey(Credential.restored(key.storage())))
        val (other, _) = SSH.generateKey()
        assertNotEquals(public, SSH.publicKey(other))
    }

    @Test fun closeIsIdempotentAndDoesNotAliasAnotherChannel() {
        val handle = Handle()
        handle.close()
        handle.close()
        Handle().use { other ->
            assertNotEquals(handle.id, other.id)
            val error = assertThrows(LinkException::class.java) { handle.call(operation("key")) }
            assertEquals(Failure.Offline, error.failure)
            val key = other.call(operation("directKey"))
            assertEquals(65, key.getString("public").fromBase64().size)
            assertEquals(32, key.getString("key").fromBase64().size)
        }
    }
}
