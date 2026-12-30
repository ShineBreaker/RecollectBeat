package io.recollectbeat.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.io.File
import java.nio.file.Files

class UserDataStorageTest {
    @Test
    fun prepare_uses_external_directory_without_copying_private_files() {
        val source = Files.createTempDirectory("rb-private-data").toFile()
        val target = Files.createTempDirectory("rb-external-data").toFile()
        File(source, "songs/demo/song.json").apply {
            parentFile!!.mkdirs()
            writeText("demo")
        }
        try {
            val location = UserDataStorage.prepare(source, target)

            assertTrue(location.usesExternalStorage)
            assertEquals(target.canonicalFile, location.root.canonicalFile)
            assertEquals("demo", File(source, "songs/demo/song.json").readText())
            assertFalse(File(target, "songs/demo/song.json").exists())
            assertTrue(target.list().isNullOrEmpty())
        } finally {
            source.deleteRecursively()
            target.deleteRecursively()
        }
    }

    @Test
    fun prepare_falls_back_to_private_data_when_external_is_missing() {
        val source = Files.createTempDirectory("rb-private-data").toFile()
        try {
            val location = UserDataStorage.prepare(source, null)

            assertFalse(location.usesExternalStorage)
            assertEquals(source.canonicalFile, location.root.canonicalFile)
        } finally {
            source.deleteRecursively()
        }
    }

    @Test
    fun prepare_falls_back_to_private_data_when_external_cannot_be_created() {
        val source = Files.createTempDirectory("rb-private-data").toFile()
        val blocker = File(source, "external-root-is-a-file").apply { writeText("occupied") }
        try {
            val location = UserDataStorage.prepare(source, blocker)

            assertFalse(location.usesExternalStorage)
            assertEquals(source.canonicalFile, location.root.canonicalFile)
        } finally {
            source.deleteRecursively()
        }
    }

    @Test
    fun prepare_falls_back_to_private_data_when_external_is_not_writable() {
        val source = Files.createTempDirectory("rb-private-data").toFile()
        val target = Files.createTempDirectory("rb-readonly-data").toFile()
        try {
            assumeTrue(target.setWritable(false))
            val probe = File(target, ".probe")
            assumeTrue(runCatching { probe.writeText("x") }.isFailure)

            val location = UserDataStorage.prepare(source, target)

            assertFalse(location.usesExternalStorage)
            assertEquals(source.canonicalFile, location.root.canonicalFile)
        } finally {
            target.setWritable(true)
            source.deleteRecursively()
            target.deleteRecursively()
        }
    }
}
