package io.recollectbeat.player

import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.File
import java.nio.file.Files
import java.nio.file.StandardCopyOption.ATOMIC_MOVE
import java.util.zip.CRC32
import java.util.zip.CheckedInputStream
import java.util.zip.CheckedOutputStream

/** Disposable, private cache. No Java object deserialization or paths supplied by the cache root. */
internal class SongIndexFile(cacheDir: File, private val root: File) {
    private val file = File(cacheDir, "song-index.bin")

    fun load(): Map<File, IndexedSong>? = runCatching {
        val crc = CRC32()
        DataInputStream(CheckedInputStream(file.inputStream().buffered(), crc)).use { input ->
            require(input.readInt() == VERSION && input.readUTF() == root.absolutePath)
            val rows = LinkedHashMap<File, IndexedSong>()
            repeat(input.readInt().also { require(it in 0..100_000) }) {
                val row = input.readRow()
                require(rows.put(row.song.dir, row) == null)
            }
            val expected = crc.value
            require(input.readLong() == expected && input.read() == -1)
            rows
        }
    }.getOrNull()

    fun save(rows: Collection<IndexedSong>) {
        // A failed or interrupted write never truncates the previous snapshot.
        runCatching {
            val temp = File.createTempFile("song-index-", ".tmp", file.parentFile)
            try {
                val crc = CRC32()
                DataOutputStream(CheckedOutputStream(temp.outputStream().buffered(), crc)).use { out ->
                    out.writeInt(VERSION)
                    out.writeUTF(root.absolutePath)
                    out.writeInt(rows.size)
                    rows.forEach { out.writeRow(it) }
                    out.writeLong(crc.value)
                }
                Files.move(temp.toPath(), file.toPath(), ATOMIC_MOVE)
            } finally {
                temp.delete()
            }
        }
    }

    private fun DataOutputStream.writeRow(row: IndexedSong) = with(row.song) {
        writeUTF(dir.relativeTo(root).invariantSeparatorsPath)
        writeUTF(id)
        writeUTF(title)
        writeUTF(artist)
        writeInt(version)
        writeMap(charts) { writeUTF(it) }
        writeMap(levels) { writeNullableInt(it) }
        writeMap(skillCoefficients) { writeNullableInt(it) }
        writeMap(type4) { writeBoolean(it) }
        writeUTF(coverFile?.name.orEmpty())
        writeUTF(audioFile?.name.orEmpty())
        writeDouble(bpm ?: Double.NaN)
        writeDouble(previewStart ?: Double.NaN)
        writeInt(tags.size)
        tags.forEach { writeUTF(it) }
        writeMap(row.files) { stamp ->
            writeBoolean(stamp != null)
            if (stamp != null) {
                writeLong(stamp.bytes)
                writeLong(stamp.modifiedNs)
            }
        }
    }

    private fun DataInputStream.readRow(): IndexedSong {
        val path = readUTF().split('/')
        require(path.size in 1..2 && path.all { safeName(it) })
        val dir = path.fold(root) { parent, name -> File(parent, name) }
        val id = readUTF()
        val title = readUTF()
        val artist = readUTF()
        val version = readInt()
        val charts = readMap { readUTF() }
        val levels = readMap { readNullableInt() }
        val coefficients = readMap { readNullableInt() }
        val type4 = readMap { readBoolean() }
        val cover = readUTF().takeIf { it.isNotEmpty() }
        val audio = readUTF().takeIf { it.isNotEmpty() }
        val bpm = readDouble().takeIf { it.isFinite() }
        val preview = readDouble().takeIf { it.isFinite() }
        val tags = List(count()) { readUTF() }
        val files = readMap { if (readBoolean()) FileStamp(readLong(), readLong()) else null }
        require(files.keys.all { safeName(it) } && files["song.json"] != null && charts.isNotEmpty())
        require((charts.values + listOfNotNull(cover, audio)).all { files[it] != null })
        val song = SongEntry(
            dir, id, title, artist, version, charts, levels, coefficients, type4,
            cover?.let { File(dir, it) }, audio != null, audio?.let { File(dir, it) },
            bpm, preview, tags, if (cover == null) 0 else System.nanoTime(),
        )
        return IndexedSong(song, files)
    }

    private fun DataOutputStream.writeNullableInt(value: Int?) {
        writeBoolean(value != null)
        if (value != null) writeInt(value)
    }

    private fun DataInputStream.readNullableInt(): Int? = if (readBoolean()) readInt() else null

    private inline fun <T> DataOutputStream.writeMap(map: Map<String, T>, writeValue: (T) -> Unit) {
        writeInt(map.size)
        map.forEach { (key, value) ->
            writeUTF(key)
            writeValue(value)
        }
    }

    private inline fun <T> DataInputStream.readMap(readValue: () -> T): Map<String, T> = buildMap {
        repeat(this@readMap.count()) { put(readUTF(), readValue()) }
    }

    private fun DataInputStream.count() = readInt().also { require(it in 0..65535) }

    private fun safeName(name: String) = name.isNotEmpty() && name != "." && name != ".." &&
        '/' !in name && '\u0000' !in name

    private companion object {
        const val VERSION = 1
    }
}
