package io.recollectbeat.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import java.nio.file.Files
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

class SongLibraryTest {

    private val taxonomy = Taxonomy(
        generations = listOf("", "REFLEC BEAT", "limelight", "colette", "groovin'!!", "VOLZZA", "悠久のリフレシア"),
        genres = listOf("动画", "联动", "古典", "原创", "东方", "VOCALOID", "ひなビタ"),
    )

    private fun tempRoot(): File = Files.createTempDirectory("rb-library-test").toFile()

    private fun writePackage(dir: File, songJson: String, chartBody: String = "{}"): File {
        dir.mkdirs()
        File(dir, "song.json").writeText(songJson)
        File(dir, "notes_hard.json").writeText(chartBody)
        return dir
    }

    private fun manifest(
        id: String,
        title: String,
        version: Int = 0,
        genreId: Int? = null,
        artist: String = "",
        bpm: Double? = null,
    ): String {
        val extra = buildString {
            if (genreId != null) {
                append(",\"genre_id\":").append(genreId)
                append(",\"genre\":\"").append(taxonomy.genreName(genreId) ?: "").append('"')
            }
            if (bpm != null) append(",\"bpm\":").append(bpm)
        }
        return """{"format":1,"id":"$id","title":"$title","artist":"$artist","version":$version,""" +
            """"version_name":"","levels":{"h":10},"charts":{"h":"notes_hard.json"},"cover":null,"audio":null$extra}"""
    }

    @Test
    fun scan_reads_one_folder_level_and_merges_a_physical_unclassified_folder() {
        val root = tempRoot()
        writePackage(File(root, "Root Song"), manifest("r1", "Root Song", version = 1))
        writePackage(File(root, "VOLZZA/Old Song"), manifest("v1", "Old Song", version = 5))
        writePackage(File(root, UNCLASSIFIED_FOLDER + "/Loose Song"), manifest("l1", "Loose Song"))
        // A package whose directory name looks like a classification folder is still a package.
        writePackage(File(root, "东方"), manifest("t1", "Touhou Song", genreId = 4))
        // A broken package and an empty folder are skipped.
        File(root, "Broken").mkdirs()
        File(root, "Empty").mkdirs()
        File(root, "notes.txt").writeText("not a package")

        val library = scanLibrary(root, taxonomy)

        assertEquals(listOf("Loose Song", "Root Song", "Touhou Song"), library.rootSongs.map { it.title })
        assertEquals(listOf("VOLZZA"), library.folders.map { it.name })
        assertEquals(listOf("Old Song"), library.folders[0].songs.map { it.title })
        assertEquals(4, library.songCount)
        root.deleteRecursively()
    }

    @Test
    fun scan_reads_genre_and_bpm_and_falls_back_to_the_chart_head() {
        val root = tempRoot()
        writePackage(
            File(root, "With Bpm"),
            manifest("w1", "With Bpm", genreId = 6, bpm = 148.28),
            chartBody = """{"header":1,"type":20,"startbpm":100.0}""",
        )
        writePackage(
            File(root, "Head Bpm"),
            manifest("h1", "Head Bpm", genreId = 4),
            chartBody = """{"header":1,"type":20,"startbpm":172.3,"notes":[]}""",
        )

        val library = scanLibrary(root, taxonomy)
        val withBpm = library.rootSongs.first { it.title == "With Bpm" }
        val headBpm = library.rootSongs.first { it.title == "Head Bpm" }

        assertEquals(6, withBpm.genreId)
        assertEquals("ひなビタ", withBpm.genre)
        assertEquals(148.28, withBpm.bpm!!, 1e-9)
        assertEquals(4, headBpm.genreId)
        assertEquals("东方", headBpm.genre)
        assertEquals(172.3, headBpm.bpm!!, 1e-9)
        root.deleteRecursively()
    }

    @Test
    fun classify_uses_the_chosen_key_and_sanitizes_artist_names() {
        val entry = SongEntry(
            dir = File("x"),
            id = "c1",
            title = "Song",
            artist = "DJ Sharpnel ft. a/b: test?",
            version = 6,
            versionName = "",
            charts = mapOf("h" to "notes_hard.json"),
            levels = emptyMap(),
            type4 = emptyMap(),
            coverFile = null,
            hasAudio = false,
            genreId = 5,
        )
        assertEquals("悠久のリフレシア", classifyFolder(entry, ClassifyKey.Generation, taxonomy))
        assertEquals("VOCALOID", classifyFolder(entry, ClassifyKey.Genre, taxonomy))
        assertEquals("DJ Sharpnel ft. a_b_ test_", classifyFolder(entry, ClassifyKey.Artist, taxonomy))
        assertNull(classifyFolder(entry, ClassifyKey.None, taxonomy))

        val unknown = entry.copy(version = 0, genreId = -1, artist = " ")
        assertNull(classifyFolder(unknown, ClassifyKey.Generation, taxonomy))
        assertNull(classifyFolder(unknown, ClassifyKey.Genre, taxonomy))
        assertNull(classifyFolder(unknown, ClassifyKey.Artist, taxonomy))
    }

    @Test
    fun folder_names_are_validated_and_capped() {
        assertTrue(isValidFolderName("悠久のリフレシア"))
        assertTrue(!isValidFolderName(""))
        assertTrue(!isValidFolderName(".."))
        assertTrue(!isValidFolderName("a/b"))
        assertTrue(!isValidFolderName(UNCLASSIFIED_FOLDER))
        assertTrue(!isValidFolderName("x".repeat(81)))

        val longArtist = "a".repeat(120)
        val sanitized = sanitizeFolderName(longArtist)!!
        assertTrue(sanitized.length <= 72)
        assertEquals(sanitized, sanitizeFolderName(longArtist))
        // Two different long credits must not collapse into one folder.
        val other = sanitizeFolderName("b" + "a".repeat(119))!!
        assertTrue(sanitized != other)
    }

    @Test
    fun taxonomy_parses_and_falls_back() {
        val parsed = parseTaxonomy("""{"generations":["","G1"],"genres":["动画"]}""")
        // Wrong lengths fall back to the builtin table rather than indexing garbage.
        assertEquals(Taxonomy.builtin(), parsed)
        assertEquals(Taxonomy.builtin(), parseTaxonomy("not json"))
    }

    @Test
    fun organize_files_root_packages_and_refuses_to_overwrite() {
        val root = tempRoot()
        writePackage(File(root, "Gen1"), manifest("g1", "Gen1", version = 1))
        writePackage(File(root, "Gen5"), manifest("g5", "Gen5", version = 5))
        writePackage(File(root, "Mystery"), manifest("m1", "Mystery", version = 0))
        writePackage(File(root, "VOLZZA/Gen5"), manifest("g5b", "Gen5 Again", version = 5))

        val result = organizeLibrary(root, ClassifyKey.Generation, taxonomy)

        assertEquals(1, result.moved)
        assertEquals(2, result.stayed)
        assertEquals(1, result.errors.size)
        val library = scanLibrary(root, taxonomy)
        // Gen5 stayed at the root: its target folder already holds a package of the same name.
        assertEquals(listOf("Gen5", "Mystery"), library.rootSongs.map { it.title })
        assertEquals(listOf("REFLEC BEAT", "VOLZZA"), library.folders.map { it.name })
        assertEquals(listOf("Gen5 Again"), library.folders.first { it.name == "VOLZZA" }.songs.map { it.title })
        root.deleteRecursively()
    }

    @Test
    fun move_package_between_root_and_folders() {
        val root = tempRoot()
        val pkg = writePackage(File(root, "Mover"), manifest("mv1", "Mover", version = 2))
        val entry = scanLibrary(root, taxonomy).rootSongs.single()

        assertEquals(null, movePackage(root, entry, "limelight"))
        assertTrue(File(root, "limelight/Mover/song.json").isFile)
        assertTrue(!pkg.exists())

        val moved = scanLibrary(root, taxonomy).folders.single().songs.single()
        assertEquals(null, movePackage(root, moved, null))
        assertTrue(File(root, "Mover/song.json").isFile)

        val back = scanLibrary(root, taxonomy).rootSongs.single()
        assertEquals(null, movePackage(root, back, null))
        assertTrue(movePackage(root, back, "..") != null)
        assertTrue(movePackage(root, back, UNCLASSIFIED_FOLDER) != null)
        root.deleteRecursively()
    }

    @Test
    fun zip_import_files_packages_by_the_resolved_target() {
        val root = tempRoot()
        val bytes = ByteArrayOutputStream()
        ZipOutputStream(bytes).use { zip ->
            fun put(name: String, body: String) {
                zip.putNextEntry(ZipEntry(name))
                zip.write(body.toByteArray(Charsets.UTF_8))
                zip.closeEntry()
            }
            put("pack/Gen6/song.json", manifest("z6", "Gen6", version = 6))
            put("pack/Gen6/notes_hard.json", "{}")
            put("pack/Gen6/nested/junk.txt", "junk")
            put("pack/Plain/song.json", manifest("z1", "Plain", version = 1))
            put("pack/Plain/notes_hard.json", "{}")
            put("pack/Plain/cover.png", "png")
            put("../evil/song.json", manifest("ze", "Evil", version = 2))
            put("../evil/notes_hard.json", "{}")
        }
        val data = bytes.toByteArray()

        val result = importZipStream(
            open = { ByteArrayInputStream(data) },
            dest = root,
            target = ImportTarget.Auto(ClassifyKey.Generation),
            taxonomy = taxonomy,
        )

        assertEquals(2, result.songs)
        assertEquals(5, result.files)
        assertTrue(File(root, "悠久のリフレシア/Gen6/song.json").isFile)
        assertTrue(!File(root, "悠久のリフレシア/Gen6/nested").exists())
        assertTrue(File(root, "REFLEC BEAT/Plain/song.json").isFile)
        assertTrue(File(root, "REFLEC BEAT/Plain/cover.png").isFile)
        assertTrue(!File(root.parentFile, "evil").exists())

        val again = scanLibrary(root, taxonomy)
        assertEquals(2, again.songCount)
        root.deleteRecursively()
    }

    @Test
    fun zip_import_to_a_named_folder_and_to_the_root() {
        val root = tempRoot()
        fun archive(): ByteArray {
            val bytes = ByteArrayOutputStream()
            ZipOutputStream(bytes).use { zip ->
                zip.putNextEntry(ZipEntry("Pkg/song.json"))
                zip.write(manifest("n1", "Named", version = 3).toByteArray(Charsets.UTF_8))
                zip.closeEntry()
                zip.putNextEntry(ZipEntry("Pkg/notes_hard.json"))
                zip.write("{}".toByteArray(Charsets.UTF_8))
                zip.closeEntry()
            }
            return bytes.toByteArray()
        }

        val intoFolder = importZipStream(
            open = { ByteArrayInputStream(archive()) },
            dest = root,
            target = ImportTarget.Folder("自制谱"),
            taxonomy = taxonomy,
        )
        assertTrue(File(root, "自制谱/Pkg/song.json").isFile)

        val intoRoot = importZipStream(
            open = { ByteArrayInputStream(archive()) },
            dest = root,
            target = ImportTarget.Root,
            taxonomy = taxonomy,
        )
        assertTrue(File(root, "Pkg/song.json").isFile)
        assertEquals(2, intoFolder.songs + intoRoot.songs)
        root.deleteRecursively()
    }
}
