package io.recollectbeat.player

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.io.File
import java.nio.file.Files
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

class LibraryReturnTest {
    private fun fixture(block: suspend (File, File) -> Unit) = runBlocking {
        val temp = Files.createTempDirectory("rb-return").toFile()
        try {
            block(File(temp, "songs").apply { mkdir() }, File(temp, "cache").apply { mkdir() })
        } finally {
            temp.deleteRecursively()
        }
    }

    private fun manifest(id: String) =
        """{"id":"$id","title":"Track $id","artist":"test","charts":{"h":"h.json"},"levels":{"h":10},"tags":["test"]}"""

    private fun song(root: File, id: String): File {
        val dir = File(root, "song$id").apply { mkdirs() }
        File(dir, "song.json").writeText(manifest(id))
        File(dir, "h.json").writeText("""{"startbpm":120}""")
        return dir
    }

    @Test fun repeatedEntry() = exercise(1000, 3, 5)
    @Test fun minimal() = exercise(1, 1, 1)

    private fun exercise(size: Int, rounds: Int, returns: Int) = fixture { root, cache ->
        repeat(size) { song(File(root, "group${it % 10}"), it.toString()) }
        repeat(rounds) { round ->
            var publishedUs = -1L
            var scansAtPublish = -1
            var startNs = 0L
            lateinit var stats: LibraryScanStats
            stats = LibraryScanStats {
                publishedUs = (System.nanoTime() - startNs) / 1000
                scansAtPublish = stats.scans
            }
            val state = SelectUiState(LibraryIndex(stats))
            val verified = CompletableDeferred<Library>()
            kotlinx.coroutines.coroutineScope {
                val worker = launch(Dispatchers.IO) {
                    startNs = System.nanoTime()
                    state.index.watch(root, cache) { verified.complete(it) }
                }
                try {
                    val lib = withTimeout(10000) { verified.await() }
                    val coldUs = (System.nanoTime() - startNs) / 1000
                    assertEquals(if (round == 0) 1 else 0, scansAtPublish)
                    assertEquals(size, lib.songCount)
                    assertEquals(1, stats.scans)
                    assertEquals(if (round == 0) size else 0, stats.manifests)
                    assertEquals(stats.manifests, stats.heads)
                    println("$size cold=$round publishedUs=$publishedUs verifiedUs=$coldUs scans=${stats.scans} " +
                        "manifests=${stats.manifests} heads=${stats.heads}")
                    val list = state.songs(lib, "h", 0) { error("Title sort must not fetch rates") }
                    state.browsePath = list.last().dir.absolutePath
                    assertEquals(size, list.size)
                    stats.scans = 0
                    stats.manifests = 0
                    stats.heads = 0
                    repeat(returns) { visit ->
                        val start = System.nanoTime()
                        val first = state.library
                        val visible = state.songs(first, "h", visit + 1) { error("Unexpected rate read") }
                        val selected = first?.byPath?.get(state.browsePath)
                        val ns = System.nanoTime() - start
                        println("$size $round/$visit loading=${first == null} scans=${stats.scans} " +
                            "manifests=${stats.manifests} heads=${stats.heads} ns=$ns")
                        assertSame(lib, first)
                        assertSame(list, visible)
                        assertSame(list.last(), selected)
                        assertEquals(0, stats.scans + stats.manifests + stats.heads)
                    }
                    // Let even a debounced implicit refresh run before checking the counters.
                    kotlinx.coroutines.delay(250)
                } finally {
                    worker.cancelAndJoin()
                }
                assertEquals(0, stats.scans + stats.manifests + stats.heads)
            }
        }
    }

    @Test fun watchFollowsMutationsButNotNavigation() = fixture { root, cache ->
        val stats = LibraryScanStats()
        val state = SelectUiState(LibraryIndex(stats))
        val warm = Channel<Library>(Channel.UNLIMITED)
        kotlinx.coroutines.coroutineScope {
            val worker = launch(Dispatchers.IO) { state.index.watch(root, cache) { warm.send(it) } }
            suspend fun verified() = withTimeout(5000) { warm.receive() }
            try {
                assertEquals(0, verified().songCount)
                val bytes = ByteArrayOutputStream()
                ZipOutputStream(bytes).use { zip ->
                    zip.putNextEntry(ZipEntry("pkg/song.json"))
                    zip.write(manifest("a").toByteArray())
                    zip.putNextEntry(ZipEntry("pkg/h.json"))
                    zip.write("{}".toByteArray())
                }
                val imported = importZipStream({ bytes.toByteArray().inputStream() }, root, ImportTarget.Root)
                assertEquals(1, imported.songs)
                state.index.invalidate()
                val song = verified().rootSongs.single()
                assertEquals(1, organizeLibrary(root, ClassifyKey.Tags).moved)
                state.index.invalidate()
                val organized = verified().folders.single().songs.single()
                assertEquals(song.id, organized.id)
                assertNull(movePackage(root, organized, "second"))
                state.index.invalidate()
                val moved = verified()
                assertEquals("second", moved.folders.single().name)
                repeat(5) { assertSame(moved, state.library) }
                assertTrue(deletePackage(root, moved.allSongs.single()))
                state.index.invalidate()
                assertEquals(0, verified().songCount)
                assertEquals(5, stats.scans)
                assertTrue(warm.tryReceive().isFailure)
            } finally {
                worker.cancelAndJoin()
            }
        }
    }

    @Test fun externalChangesAndRecords() = fixture { root, cache ->
        val a = song(root, "a")
        val b = song(root, "b")
        val stats = LibraryScanStats()
        val index = LibraryIndex(stats)
        val state = SelectUiState(index)
        val first = index.refresh(root, cache)!!
        assertSame(first, index.refresh(root, cache))
        state.sortMode = SongSortMode.Record
        assertEquals("b", state.songs(first, "h", 1) { if (it == "b") 100 else null }.first().id)
        assertEquals("a", state.songs(first, "h", 2) { if (it == "a") 200 else null }.first().id)
        state.filter = SongFilter(recordKind = RecordKind.Unplayed)
        assertEquals("b", state.songs(first, "h", 2) { if (it == "a") 200 else null }.single().id)
        assertEquals(2, state.songs(first, "h", 3) { null }.size)
        assertEquals(2, stats.manifests)
        val file = File(a, "song.json")
        val time = Files.getLastModifiedTime(file.toPath())
        file.writeText(manifest("z"))
        Files.setLastModifiedTime(file.toPath(), time)
        index.invalidate(file)
        val edited = index.refresh(root, cache)!!
        assertEquals(setOf("b", "z"), edited.allSongs.map { it.id }.toSet())
        assertEquals(3, stats.manifests)
        assertFalse(deletePackage(root, first.byPath.getValue(a.absolutePath)))
        assertNotNull(movePackage(root, first.byPath.getValue(a.absolutePath), "other"))
        File(a, "h.json").writeText("""{"startbpm":123.5}""")
        assertEquals(123.5, index.refresh(root, cache)!!.byPath.getValue(a.absolutePath).bpm)
        assertEquals(4, stats.manifests)
        b.deleteRecursively()
        val c = song(root, "c")
        val target = File(root, "new/moved").apply { parentFile!!.mkdir() }
        assertTrue(a.renameTo(target))
        val updated = index.refresh(root, cache)!!
        assertEquals(setOf(c, target), updated.allSongs.map { it.dir }.toSet())
        File(c, "song.json").writeText("{")
        File(target, "h.json").delete()
        assertEquals(0, index.refresh(root, cache)!!.songCount)
        File(c, "song.json").writeText(manifest("fixed"))
        assertEquals("fixed", index.refresh(root, cache)!!.allSongs.single().id)
    }

    @Test fun corruptWrongVersionOrWrongRootRebuilds() = fixture { root, cache ->
        val dir = song(root, "a")
        File(dir, "song.json").writeText("""{"id":"a","title":"A","charts":{"h":"h.json"},"levels":{"h":null},"type4":{"h":true},"skill_coefficients":{"h":12},"preview_start":1.25,"cover":"cover.png","audio":"sound.ogg"}""")
        val original = LibraryIndex().refresh(root, cache)!!
        val index = cache.listFiles()!!.single()
        val data = index.readBytes()
        val next = LibraryIndex()
        assertEquals(original, next.refresh(root, cache))
        File(dir, "cover.png").writeText("synthetic")
        File(dir, "sound.ogg").writeText("synthetic")
        val media = next.refresh(root, cache)!!.allSongs.single()
        assertNotNull(media.coverFile)
        assertTrue(media.hasAudio)
        for (invalid in listOf(data.copyOf(5), data.clone().apply { this[3] = 99 }, data.clone().apply { this[lastIndex]++ })) {
            index.writeBytes(invalid)
            assertNull(SongIndexFile(cache, root).load())
            assertEquals(1, LibraryIndex().refresh(root, cache)!!.songCount)
        }
        val other = File(root.parentFile, "other")
        song(other, "different")
        assertNull(SongIndexFile(cache, other).load())
        val switched = next.refresh(other, cache)!!
        assertEquals("different", switched.allSongs.single().id)
        assertTrue(dir.exists())
    }

    @Test fun unavailableRootAndFailedCacheWritePreserveData() = fixture { root, cache ->
        val directory = song(root, "a")
        val index = LibraryIndex()
        val good = index.refresh(root, cache)!!
        val backup = File(root.parentFile, "unmounted")
        assertTrue(root.renameTo(backup))
        root.writeText("not a directory")
        assertNull(index.refresh(root, cache))
        assertSame(good, index.library)
        assertEquals(1, SongIndexFile(cache, root).load()!!.size)
        root.delete()
        assertTrue(backup.renameTo(root))
        val badCache = File(cache, "file").apply { writeText("not a directory") }
        assertEquals(good, LibraryIndex().refresh(root, badCache))
        assertEquals(manifest("a"), File(directory, "song.json").readText())
    }

    @Test fun invalidatedScanCannotPublishOrPersist() = fixture { root, cache ->
        val file = File(song(root, "a"), "song.json")
        LibraryIndex().refresh(root, cache)
        val restored = CompletableDeferred<Unit>()
        val release = java.util.concurrent.CountDownLatch(1)
        val index = LibraryIndex(LibraryScanStats {
            restored.complete(Unit)
            assertTrue(release.await(5, java.util.concurrent.TimeUnit.SECONDS))
        })
        kotlinx.coroutines.coroutineScope {
            val old = launch(Dispatchers.IO) { assertNull(index.refresh(root, cache)) }
            withTimeout(5000) { restored.await() }
            file.writeText(manifest("replacement"))
            index.invalidate(file)
            release.countDown()
            old.join()
            assertEquals("a", index.library!!.allSongs.single().id)
            assertEquals("a", SongIndexFile(cache, root).load()!!.values.single().song.id)
            assertEquals("replacement", index.refresh(root, cache)!!.allSongs.single().id)
        }
    }
}
