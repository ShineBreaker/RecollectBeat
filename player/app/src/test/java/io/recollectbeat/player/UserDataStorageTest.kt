package io.recollectbeat.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.nio.file.Files

class UserDataStorageTest {
    @Test
    fun migration_copies_all_files_and_keeps_the_old_root() {
        val source = Files.createTempDirectory("rb-old-data").toFile()
        val target = Files.createTempDirectory("rb-new-data").toFile()
        File(source, "songs/demo/song.json").apply {
            parentFile!!.mkdirs()
            writeText("demo")
        }
        File(source, "skin/atlas.png").apply {
            parentFile!!.mkdirs()
            writeBytes(byteArrayOf(1, 2, 3))
        }
        File(source, "profileInstalled").writeText("previous-install")
        File(target, "profileInstalled").writeText("current-install")

        UserDataStorage.migrateFiles(source, target)

        assertEquals("demo", File(target, "songs/demo/song.json").readText())
        assertTrue(File(target, "skin/atlas.png").isFile)
        assertEquals("current-install", File(target, "profileInstalled").readText())
        assertEquals("previous-install", File(source, "profileInstalled").readText())
        assertEquals("demo", File(source, "songs/demo/song.json").readText())
        assertTrue(File(source, "skin/atlas.png").isFile)
        source.deleteRecursively()
        target.deleteRecursively()
    }

    @Test
    fun migration_refuses_conflicting_external_files_and_keeps_the_source() {
        val source = Files.createTempDirectory("rb-old-data").toFile()
        val target = Files.createTempDirectory("rb-new-data").toFile()
        File(source, "songs/demo/song.json").apply {
            parentFile!!.mkdirs()
            writeText("old")
        }
        File(target, "songs/demo/song.json").apply {
            parentFile!!.mkdirs()
            writeText("different")
        }

        assertThrows(Exception::class.java) { UserDataStorage.migrateFiles(source, target) }
        assertEquals("old", File(source, "songs/demo/song.json").readText())
        source.deleteRecursively()
        target.deleteRecursively()
    }

    @Test
    fun prepare_migrates_once_and_keeps_the_private_backup() {
        val source = Files.createTempDirectory("rb-old-data").toFile()
        val target = Files.createTempDirectory("rb-new-data").toFile()
        File(source, "songs/demo/song.json").apply {
            parentFile!!.mkdirs()
            writeText("demo")
        }
        File(source, "profileInstalled").writeText("previous-install")
        File(target, "profileInstalled").writeText("current-install")

        val first = UserDataStorage.prepare(source, target)

        assertTrue(first.usesExternalStorage)
        assertEquals(target.canonicalFile, first.root.canonicalFile)
        assertEquals("demo", File(target, "songs/demo/song.json").readText())
        assertEquals("demo", File(source, "songs/demo/song.json").readText())
        assertEquals("current-install", File(target, "profileInstalled").readText())
        assertTrue(File(target, UserDataStorage.READY_MARKER).isFile)

        File(target, "songs/demo/song.json").writeText("edited in external")
        val second = UserDataStorage.prepare(source, target)

        assertTrue(second.usesExternalStorage)
        assertEquals("edited in external", File(target, "songs/demo/song.json").readText())
        assertEquals("demo", File(source, "songs/demo/song.json").readText())
        source.deleteRecursively()
        target.deleteRecursively()
    }

    @Test
    fun prepare_falls_back_to_private_data_when_external_is_missing() {
        val source = Files.createTempDirectory("rb-old-data").toFile()
        File(source, "songs/demo/song.json").apply {
            parentFile!!.mkdirs()
            writeText("demo")
        }

        val location = UserDataStorage.prepare(source, null)

        assertFalse(location.usesExternalStorage)
        assertEquals(source.canonicalFile, location.root.canonicalFile)
        assertEquals("demo", File(source, "songs/demo/song.json").readText())
        source.deleteRecursively()
    }

    @Test
    fun prepare_restores_external_files_after_external_root_is_cleared() {
        val source = Files.createTempDirectory("rb-old-data").toFile()
        val target = Files.createTempDirectory("rb-new-data").toFile()
        File(source, "songs/demo/song.json").apply {
            parentFile!!.mkdirs()
            writeText("demo")
        }
        UserDataStorage.prepare(source, target)

        target.deleteRecursively()
        val restored = UserDataStorage.prepare(source, target)

        assertTrue(restored.usesExternalStorage)
        assertEquals("demo", File(target, "songs/demo/song.json").readText())
        assertEquals("demo", File(source, "songs/demo/song.json").readText())
        assertTrue(File(target, UserDataStorage.READY_MARKER).isFile)
        source.deleteRecursively()
        target.deleteRecursively()
    }

    @Test
    fun prepare_keeps_deleted_external_data_after_initialization() {
        val source = Files.createTempDirectory("rb-old-data").toFile()
        val target = Files.createTempDirectory("rb-new-data").toFile()
        File(source, "songs/demo/song.json").apply {
            parentFile!!.mkdirs()
            writeText("demo")
        }
        UserDataStorage.prepare(source, target)

        File(target, "songs").deleteRecursively()
        UserDataStorage.prepare(source, target)

        assertFalse(File(target, "songs").exists())
        assertEquals("demo", File(source, "songs/demo/song.json").readText())
        source.deleteRecursively()
        target.deleteRecursively()
    }
}
