package com.bgnresearch.moonship

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.ImageBitmapConfig
import androidx.compose.ui.graphics.colorspace.ColorSpaces
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import com.bgnresearch.moonship.bridge.ChatRefusal
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** The pictures of a chat: which there are, how they stand side by side, and how they come. */
class ChatPicturesTest {
    @get:Rule val folder = TemporaryFolder()

    /** An item as the computer says it. */
    private fun item(json: String): ChatItem {
        val line = ChatLine(1, "test", "Ada")
        line.connect { _, receive, _ ->
            hear = receive
            object : ChatPipe {
                override fun write(bytes: ByteArray) = true
                override fun close() = Unit
            }
        }
        val hello = """{"hello":1,"version":"0.20.0","chat":"9f","epoch":"k","agent":"claude","name":"Claude Code","folder":"/orbit"}"""
        hear((hello + "\n" + """{"n":1,"first":true,"more":false,"set":[${json.replace("\n", " ")}],"state":{"phase":"quiet"}}""" + "\n").toByteArray())
        return line.items.single()
    }

    private lateinit var hear: (ByteArray) -> Unit

    private fun picture(n: Int, wide: Float = 1200f, high: Float = 800f, bytes: Long = 100) = ChatPicture("s$n", 0, "shot.png", wide, high, bytes)

    @Test fun theOnesWithASizeArePicturesAndTheOtherFilesAreNames() {
        val said = item("""{"id":"u1","kind":"user","at":1,"text":"See","files":[
            {"name":"a/photo.jpg","type":"image/jpeg","bytes":9,"w":4032,"h":3024},{"name":"notes.pdf","type":"application/pdf","bytes":5}]}""")
        assertEquals(listOf(ChatPicture("u1", 0, "photo.jpg", 4032f, 3024f, 9)), ChatPicture.of(said))
        assertEquals(listOf(SentFile("notes.pdf", 5, null)), SentFile.of(said))
        val step = item("""{"id":"s1","kind":"step","at":2,"title":"Read","what":"docs/shot.png",
            "pictures":[{"type":"image/png","bytes":7,"w":0,"h":4},{"type":"image/png","bytes":8,"w":40,"h":4}]}""")
        assertEquals(listOf(ChatPicture("s1", 1, "shot.png", 40f, 4f, 8)), ChatPicture.of(step))
    }

    @Test fun asManyStandInALineAsHaveRoomAndTheRestAreCounted() {
        val four = (1..4).map { picture(it) }
        // 180 by 120 each; three and "+1" would need 620.
        val line = ChatTiles(four, 600f, folded = false)
        assertEquals(listOf("0 s1", "0 s2"), line.shown.map { it.picture.id })
        assertEquals(180f to 120f, line.shown[0].wide to line.shown[0].high)
        assertEquals(2 to "0 s3", line.more to line.next?.id)
        assertEquals(0, ChatTiles(four.take(3), 600f, folded = false).more)
        // Folded: the last ones, small, in their order, after how many came before.
        val small = ChatTiles(four, 240f, folded = true)
        assertEquals(listOf("0 s3", "0 s4"), small.shown.map { it.picture.id })
        assertEquals(84f to 56f, small.shown[0].wide to small.shown[0].high)
        assertEquals(2, small.more)
        // One alone always has room; what is tiny or thin keeps a size to press.
        assertEquals(1, ChatTiles(listOf(picture(1, 8000f, 400f)), 120f, folded = false).shown.size)
        assertEquals(48f to 28f, ChatTiles.size(picture(1, 16f, 16f), folded = false).let { it.wide to it.high })
    }

    private class Drawn(override val width: Int = 1, override val height: Int = 1) : ImageBitmap {
        override val colorSpace = ColorSpaces.Srgb
        override val hasAlpha = false
        override val config = ImageBitmapConfig.Argb8888
        override fun readPixels(buffer: IntArray, startX: Int, startY: Int, width: Int, height: Int, bufferOffset: Int, stride: Int) = Unit
        override fun prepareToDraw() = Unit
    }

    @Test fun aPictureComesCloserAroundTheFingerAndNeverLeavesItsPlace() {
        val place = IntSize(1000, 2000)
        // 1000 by 500 in its place: whole, it has no room to move.
        val picture = Drawn(2000, 1000)
        val lens = ChatLens()
        fun at(by: Float, x: Float) {
            assertEquals(by, lens.by, 0f)
            assertEquals(x, lens.to.x, 0f)
            assertEquals(0f, lens.to.y, 0f)
        }
        assertFalse(lens.come(place, picture, 1f, Offset(500f, 1000f), Offset(80f, 80f)))
        at(1f, 0f)
        // Three times around a spot on its right: that spot stays where it is.
        assertTrue(lens.come(place, picture, 3f, Offset(700f, 1000f)))
        at(3f, -400f)
        // Moved, it stops at its edge; down it has no room, as it is lower than its place.
        assertTrue(lens.come(place, picture, 1f, Offset(500f, 1000f), Offset(-5000f, -300f)))
        at(3f, -1000f)
        // Never closer than eight times, never smaller than whole.
        assertTrue(lens.come(place, picture, 100f, Offset(500f, 1000f)))
        assertEquals(8f, lens.by, 0f)
        assertFalse(lens.come(place, picture, .001f, Offset(500f, 1000f)))
        at(1f, 0f)
    }

    private suspend fun until(there: () -> Boolean) = withTimeout(5_000) { while (!there()) delay(5) }

    @Test fun threeComeAtOnceTheLastSeenFirstAndOneThatIsGoneSaysWhy() = runBlocking {
        val job = Job()
        val asked = ArrayList<Pair<String, Int>>()
        val answers = ArrayList<CompletableDeferred<ChatShelf.Part>>()
        val shelf = ChatShelf(CoroutineScope(coroutineContext + job), folder.root, { _, _ -> Drawn() }) { picture, from ->
            asked.add(picture.id to from)
            CompletableDeferred<ChatShelf.Part>().also(answers::add).await()
        }
        for (n in 0..4) shelf.want(picture(n))
        until { asked.size == 3 }
        // The second part is asked for where the first ended.
        answers[0].complete(ChatShelf.Part(byteArrayOf(1, 2), 3, "image/png"))
        until { asked.size == 4 }
        assertEquals(asked[0].first to 2, asked[3])
        answers[3].complete(ChatShelf.Part(byteArrayOf(3), 3, "image/png"))
        until { shelf.tiles.size == 1 && asked.size == 5 }
        val first = asked[0].first
        assertEquals("shot.png", shelf.files[first]?.name)
        assertEquals(listOf<Byte>(1, 2, 3), shelf.files[first]?.readBytes()?.toList())
        // One that is gone says why and is not asked for again.
        answers[1].completeExceptionally(ChatRefusal("The picture is no longer there."))
        until { shelf.lost.isNotEmpty() && asked.size == 6 }
        assertEquals(mapOf(asked[1].first to "The picture is no longer there."), shelf.lost.toMap())
        shelf.want(picture(asked[1].first.substringAfter("s").toInt()))
        delay(40)
        assertEquals(6, asked.size)
        // One out of sight stops at its next part, and goes on there once it is seen again.
        val away = picture(asked[2].first.substringAfter("s").toInt())
        shelf.leave(away)
        answers[2].complete(ChatShelf.Part(byteArrayOf(7), 2, "image/png"))
        delay(40)
        assertFalse(away.id in shelf.tiles)
        shelf.want(away)
        until { asked.size == 7 }
        assertEquals(away.id to 1, asked[6])
        // Another conversation: all that was held goes, and what is still on its way counts for nothing.
        shelf.clear()
        assertTrue(shelf.tiles.isEmpty() && shelf.files.isEmpty() && shelf.lost.isEmpty())
        answers[6].complete(ChatShelf.Part(byteArrayOf(8), 2, "image/png"))
        delay(40)
        assertTrue(shelf.tiles.isEmpty())
        job.cancel()
    }

    /** Where the conversation's own copy has a picture nobody is asked for it, and one that comes stays with that: also once the chat goes. */
    @Test fun theOnesOfTheCopyAreThereAndNewOnesStayWithIt() = runBlocking {
        val job = Job()
        val asked = ArrayList<String>()
        val place = folder.newFolder("copy")
        val kept = object : ChatShelf.Kept {
            override suspend fun find(id: String, into: java.io.File) = place.resolve(id).takeIf { it.isFile }?.let { own -> into.apply { mkdirs() }.resolve("shot.png").also { own.copyTo(it) } }
            override suspend fun keep(id: String, called: String, picture: java.io.ByteArrayOutputStream) { if (id != picture(2).id) place.resolve(id).writeBytes(picture.toByteArray()) }
        }
        place.resolve(picture(0).id).writeBytes(byteArrayOf(9))
        val cache = folder.newFolder("cache")
        val shelf = ChatShelf(CoroutineScope(coroutineContext + job), cache, { _, _ -> Drawn() }, kept) { picture, _ ->
            asked += picture.id
            ChatShelf.Part(byteArrayOf(1, 2), 2, "image/png")
        }
        for (n in 0..2) shelf.want(picture(n))
        until { shelf.tiles.size == 3 }
        assertEquals(setOf(picture(1).id, picture(2).id), asked.toSet())
        assertEquals(listOf<Byte>(9), shelf.files[picture(0).id]?.readBytes()?.toList())
        val seen = (0..2).map { shelf.files[picture(it).id]!! }
        assertTrue("what is looked at is there while the chat is: $seen", seen.all { it.startsWith(cache) && it.isFile })
        shelf.clear()
        until { seen.none { it.exists() } }
        assertEquals("one stays with the copy, and one is too large for that", listOf(listOf<Byte>(1, 2), null), listOf(1, 2).map { place.resolve(picture(it).id).takeIf { it.isFile }?.readBytes()?.toList() })
        job.cancel()
    }

    @Test fun oneThatGoesAlongIsAsWideAsItIsWithinBounds() {
        assertEquals(64.dp, attachedWidth(0, 0, 64.dp))
        assertEquals("a photo", 85.dp, attachedWidth(4_000, 3_000, 64.dp).value.toInt().dp)
        assertEquals("a long page is cut", 48.dp, attachedWidth(1_080, 24_000, 64.dp))
        assertEquals("and so is a wide one", 96.dp, attachedWidth(5_120, 400, 64.dp))
        val file = folder.newFile()
        assertTrue(ChatFile("shot.png", "image/png", 1, file).isPicture)
        assertFalse(ChatFile("notes.pdf", "application/pdf", 1, file).isPicture)
        assertFalse(ChatFile(ChatPasted.NAME, "text/plain", 1, file, pasted = 60).isPicture)
    }

    @Test fun aHeavyOneComesOnceItIsPressed() = runBlocking {
        val job = Job()
        var asked = 0
        val shelf = ChatShelf(CoroutineScope(coroutineContext + job), folder.root, { _, _ -> Drawn() }) { _, _ ->
            asked++
            ChatShelf.Part(byteArrayOf(1), 1, "image/jpeg")
        }
        val heavy = picture(0, bytes = ChatShelf.HEAVY + 1)
        shelf.want(heavy)
        delay(40)
        assertTrue(asked == 0 && shelf.waitsForPress(heavy))
        shelf.want(heavy, looked = true)
        until { shelf.tiles.size == 1 }
        assertEquals("shot.png.jpg", shelf.files[heavy.id]?.name)
        assertFalse(shelf.waitsForPress(heavy))
        job.cancel()
    }
}
