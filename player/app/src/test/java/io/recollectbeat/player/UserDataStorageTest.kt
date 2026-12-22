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
    fun migration_copies_all_files_before_removing_the_old_root() {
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
        assertFalse(File(source, "songs").exists())
        assertFalse(File(source, "skin").exists())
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
}
