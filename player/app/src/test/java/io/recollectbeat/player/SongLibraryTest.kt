package io.recollectbeat.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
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
        tags: List<String> = emptyList(),
        artist: String = "",
        bpm: Double? = null,
    ): String {
        val extra = buildString {
            if (tags.isNotEmpty()) {
                append(",\"tags\":[")
                append(tags.joinToString(",") { "\"${it.replace("\\", "\\\\").replace("\"", "\\\"")}\"" })
                append("]")
            }
            if (bpm != null) append(",\"bpm\":").append(bpm)
        }
        return """{"format":1,"id":"$id","title":"$title","artist":"$artist","version":$version,""" +
            """"levels":{"h":10},"charts":{"h":"notes_hard.json"},"cover":null,"audio":null$extra}"""
    }

    @Test
    fun scan_reads_one_folder_level_and_merges_a_physical_unclassified_folder() {
        val root = tempRoot()
        writePackage(File(root, "Root Song"), manifest("r1", "Root Song", version = 1))
        writePackage(File(root, "VOLZZA/Old Song"), manifest("v1", "Old Song", version = 5))
        writePackage(File(root, UNCLASSIFIED_FOLDER + "/Loose Song"), manifest("l1", "Loose Song"))
        // A package whose directory name looks like a classification folder is still a package.
        writePackage(File(root, "东方"), manifest("t1", "Touhou Song", tags = listOf("东方")))
        // A broken package and an empty folder are skipped.
        File(root, "Broken").mkdirs()
        File(root, "Empty").mkdirs()
        File(root, "notes.txt").writeText("not a package")

        val library = scanLibrary(root)

        assertEquals(listOf("Loose Song", "Root Song", "Touhou Song"), library.rootSongs.map { it.title })
        assertEquals(listOf("VOLZZA"), library.folders.map { it.name })
        assertEquals(listOf("Old Song"), library.folders[0].songs.map { it.title })
        assertEquals(4, library.songCount)
        root.deleteRecursively()
    }

    @Test
    fun scan_and_zip_import_read_rb_plus_special_packages() {
        val root = tempRoot()
        val pkg = File(root, "RB Plus Special")
        pkg.mkdirs()
        File(pkg, "song.json").writeText(
            "{\"format\":1,\"id\":\"rbp1\",\"title\":\"RB+ Song\",\"artist\":\"Tester\",\"version\":13," +
                "\"levels\":{\"b\":3,\"m\":7,\"h\":10,\"s\":12},\"charts\":{\"b\":\"notes_basic.json\",\"m\":\"notes_medium.json\",\"h\":\"notes_hard.json\",\"s\":\"notes_special.json\"}," +
                "\"cover\":\"cover.png\",\"audio\":\"audio.ogg\",\"tags\":[\"RB plus\",\"RB plus (extend)\"]}"
        )
        File(pkg, "cover.png").writeBytes(byteArrayOf(1, 2, 3))
        File(pkg, "audio.ogg").writeBytes(byteArrayOf(4, 5, 6))
        File(pkg, "notes_basic.json").writeText("{\"format\":1,\"difficulty\":\"b\",\"level\":3,\"notes\":[]}")
        File(pkg, "notes_medium.json").writeText("{\"format\":1,\"difficulty\":\"m\",\"level\":7,\"notes\":[]}")
        File(pkg, "notes_hard.json").writeText("{\"format\":1,\"difficulty\":\"h\",\"level\":10,\"notes\":[]}")
        File(pkg, "notes_special.json").writeText(
            "{\"format\":1,\"difficulty\":\"s\",\"level\":12,\"notes\":[{\"time\":1000,\"lane\":0,\"size\":2,\"type\":14,\"chain_index\":1,\"chain_pos\":0,\"chain_len\":3},{\"time\":1100,\"lane\":1,\"size\":2,\"type\":15,\"chain_index\":1,\"chain_pos\":1,\"chain_len\":3},{\"time\":1200,\"lane\":2,\"size\":2,\"type\":16,\"chain_index\":1,\"chain_pos\":2,\"chain_len\":3}]}"
        )

        val scanned = scanLibrary(root)
        val song = scanned.rootSongs.single()
        assertEquals(listOf("b", "m", "h", "s"), song.availableDiffs)
        assertEquals(12, song.levels["s"])
        assertEquals("s", song.resolveDiff("s"))
        assertEquals("h", song.preferredDiff())
        assertEquals("notes_special.json", song.charts["s"])
        assertTrue(song.hasAudio)

        val bytes = ByteArrayOutputStream().also { out ->
            ZipOutputStream(out).use { zip ->
                pkg.walkTopDown().filter { it.isFile }.forEach { file ->
                    zip.putNextEntry(ZipEntry("pack/${file.name}"))
                    zip.write(file.readBytes())
                    zip.closeEntry()
                }
            }
        }.toByteArray()
        val importedRoot = tempRoot()
        val result = importZipStream(
            open = { ByteArrayInputStream(bytes) },
            dest = importedRoot,
            target = ImportTarget.Root,
        )
        assertEquals(1, result.songs)
        val imported = scanLibrary(importedRoot).rootSongs.single()
        assertEquals(listOf("b", "m", "h", "s"), imported.availableDiffs)
        assertEquals("s", imported.resolveDiff("s"))
        assertEquals(listOf("RB plus", "RB plus (extend)"), imported.tags)
        importedRoot.deleteRecursively()
        root.deleteRecursively()
    }

    @Test
    fun scan_reads_tags_and_bpm_and_falls_back_to_the_chart_head() {
        val root = tempRoot()
        writePackage(
            File(root, "With Bpm"),
            manifest("w1", "With Bpm", tags = listOf("ひなビタ"), bpm = 148.28),
            chartBody = """{"header":1,"type":20,"startbpm":100.0}""",
        )
        writePackage(
            File(root, "Head Bpm"),
            manifest("h1", "Head Bpm", tags = listOf("东方")),
            chartBody = """{"header":1,"type":20,"startbpm":172.3,"notes":[]}""",
        )

        val library = scanLibrary(root)
        val withBpm = library.rootSongs.first { it.title == "With Bpm" }
        val headBpm = library.rootSongs.first { it.title == "Head Bpm" }

        assertEquals(listOf("ひなビタ"), withBpm.tags)
        assertEquals(148.28, withBpm.bpm!!, 1e-9)
        assertEquals(listOf("东方"), headBpm.tags)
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
            charts = mapOf("h" to "notes_hard.json"),
            levels = emptyMap(),
            type4 = emptyMap(),
            coverFile = null,
            hasAudio = false,
            tags = listOf("悠久のリフレシア", "VOCALOID"),
        )
        // The Tags key files by the first tag; the rest of the list is filter vocabulary.
        assertEquals("悠久のリフレシア", classifyFolder(entry, ClassifyKey.Tags))
        assertEquals("DJ Sharpnel ft. a_b_ test_", classifyFolder(entry, ClassifyKey.Artist))
        assertNull(classifyFolder(entry, ClassifyKey.None))

        val unknown = entry.copy(tags = emptyList(), artist = " ")
        assertNull(classifyFolder(unknown, ClassifyKey.Tags))
        assertNull(classifyFolder(unknown, ClassifyKey.Artist))
    }

    @Test
    fun folder_names_are_validated_and_capped() {
        assertTrue(isValidFolderName("悠久のリフレシア"))
        assertTrue(!isValidFolderName(""))
        assertTrue(!isValidFolderName(".."))
        assertTrue(!isValidFolderName("a/b"))
        assertTrue(!isValidFolderName(UNCLASSIFIED_FOLDER))
        assertTrue(!isValidFolderName("Unclassified"))
        assertTrue(!isValidFolderName("未分類"))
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
    fun manifest_lite_reads_tags_leniently() {
        val lite = parseManifestLite("""{"tags":[" 动画 ","动画",""],"artist":"A"}""")
        assertEquals(listOf("动画"), lite.tags)
        assertEquals("A", lite.artist)
        assertEquals(ManifestLite(emptyList(), ""), parseManifestLite("not json"))
    }

    @Test
    fun organize_files_root_packages_and_refuses_to_overwrite() {
        val root = tempRoot()
        writePackage(File(root, "Gen1"), manifest("g1", "Gen1", version = 1, tags = listOf("REFLEC BEAT")))
        writePackage(File(root, "Gen5"), manifest("g5", "Gen5", version = 5, tags = listOf("VOLZZA")))
        writePackage(File(root, "Mystery"), manifest("m1", "Mystery", version = 0))
        writePackage(File(root, "VOLZZA/Gen5"), manifest("g5b", "Gen5 Again", version = 5, tags = listOf("VOLZZA")))

        val result = organizeLibrary(root, ClassifyKey.Tags)

        assertEquals(1, result.moved)
        assertEquals(2, result.stayed)
        assertEquals(1, result.errors.size)
        val library = scanLibrary(root)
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
        val entry = scanLibrary(root).rootSongs.single()

        assertEquals(null, movePackage(root, entry, "limelight"))
        assertTrue(File(root, "limelight/Mover/song.json").isFile)
        assertTrue(!pkg.exists())

        val moved = scanLibrary(root).folders.single().songs.single()
        assertEquals(null, movePackage(root, moved, null))
        assertTrue(File(root, "Mover/song.json").isFile)

        val back = scanLibrary(root).rootSongs.single()
        assertEquals(null, movePackage(root, back, null))
        assertTrue(movePackage(root, back, "..") != null)
        assertTrue(movePackage(root, back, UNCLASSIFIED_FOLDER) != null)
        root.deleteRecursively()
    }

    @Test
    fun delete_package_removes_only_the_selected_song() {
        val root = tempRoot()
        val first = writePackage(File(root, "Category/First"), manifest("d1", "First"))
        val second = writePackage(File(root, "First"), manifest("d2", "First"))
        val entry = scanLibrary(root).folders.single().songs.single()

        assertFalse(deletePackage(root, entry.copy(dir = root)))
        assertFalse(deletePackage(second, entry))
        assertFalse(deletePackage(root, entry.copy(dir = second)))
        assertTrue(deletePackage(root, entry))
        assertFalse(first.exists())
        assertTrue(second.isDirectory)
        assertEquals(1, scanLibrary(root).songCount)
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
            put("pack/Gen6/song.json", manifest("z6", "Gen6", version = 6, tags = listOf("悠久のリフレシア")))
            put("pack/Gen6/notes_hard.json", "{}")
            put("pack/Gen6/nested/junk.txt", "junk")
            put("pack/Plain/song.json", manifest("z1", "Plain", version = 1, tags = listOf("REFLEC BEAT")))
            put("pack/Plain/notes_hard.json", "{}")
            put("pack/Plain/cover.png", "png")
            put("../evil/song.json", manifest("ze", "Evil", version = 2))
            put("../evil/notes_hard.json", "{}")
        }
        val data = bytes.toByteArray()

        val result = importZipStream(
            open = { ByteArrayInputStream(data) },
            dest = root,
            target = ImportTarget.Auto(ClassifyKey.Tags),
        )

        assertEquals(2, result.songs)
        assertEquals(5, result.files)
        assertTrue(File(root, "悠久のリフレシア/Gen6/song.json").isFile)
        assertTrue(!File(root, "悠久のリフレシア/Gen6/nested").exists())
        assertTrue(File(root, "REFLEC BEAT/Plain/song.json").isFile)
        assertTrue(File(root, "REFLEC BEAT/Plain/cover.png").isFile)
        assertTrue(!File(root.parentFile, "evil").exists())

        val again = scanLibrary(root)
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
        )
        assertTrue(File(root, "自制谱/Named/song.json").isFile)

        val intoRoot = importZipStream(
            open = { ByteArrayInputStream(archive()) },
            dest = root,
            target = ImportTarget.Root,
        )
        assertTrue(File(root, "Named/song.json").isFile)
        assertEquals(2, intoFolder.songs + intoRoot.songs)
        root.deleteRecursively()
    }

    @Test
    fun flat_zip_import_names_folder_from_song_title_and_suffixes_duplicates() {
        fun flatZip(id: String, title: String, tags: List<String> = emptyList()): ByteArray =
            ByteArrayOutputStream().also { out ->
                ZipOutputStream(out).use { zip ->
                    zip.putNextEntry(ZipEntry("song.json"))
                    zip.write(manifest(id, title, tags = tags).toByteArray(Charsets.UTF_8))
                    zip.closeEntry()
                    zip.putNextEntry(ZipEntry("notes_hard.json"))
                    zip.write("{}".toByteArray(Charsets.UTF_8))
                    zip.closeEntry()
                }
            }.toByteArray()

        val root = tempRoot()
        val first = importZipStream(
            open = { ByteArrayInputStream(flatZip("f1", "Erosion Mark")) },
            dest = root,
            target = ImportTarget.Root,
        )
        assertEquals(1, first.songs)
        assertTrue(File(root, "Erosion Mark/song.json").isFile)
        assertFalse(File(root, "imported").exists())

        val second = importZipStream(
            open = { ByteArrayInputStream(flatZip("f2", "Erosion Mark")) },
            dest = root,
            target = ImportTarget.Root,
        )
        assertEquals(1, second.songs)
        assertTrue(File(root, "Erosion Mark_2/song.json").isFile)
        val scanned = scanLibrary(root).rootSongs
        assertEquals("f1", scanned.first { it.dir.name == "Erosion Mark" }.id)
        assertEquals("f2", scanned.first { it.dir.name == "Erosion Mark_2" }.id)

        // A ':' in the title is sanitized to '_', and a second copy gets the numeric suffix.
        val third = importZipStream(
            open = { ByteArrayInputStream(flatZip("f3", "CODE:1")) },
            dest = root,
            target = ImportTarget.Root,
        )
        assertEquals(1, third.songs)
        assertTrue(File(root, "CODE_1/song.json").isFile)
        importZipStream(
            open = { ByteArrayInputStream(flatZip("f4", "CODE:1")) },
            dest = root,
            target = ImportTarget.Root,
        )
        assertTrue(File(root, "CODE_1_2/song.json").isFile)

        // Tag-classified import uses the title under the classification folder too.
        val tagged = importZipStream(
            open = { ByteArrayInputStream(flatZip("f5", "Tagged Song", listOf("REFLEC BEAT plus"))) },
            dest = root,
            target = ImportTarget.Auto(ClassifyKey.Tags),
        )
        assertEquals(1, tagged.songs)
        assertTrue(File(root, "REFLEC BEAT plus/Tagged Song/song.json").isFile)
        root.deleteRecursively()
    }

    @Test
    fun zip_import_suffixes_duplicate_titles_within_one_archive_and_against_existing_folders() {
        val root = tempRoot()
        File(root, "Same").mkdirs()
        File(root, "Same/keep.txt").writeText("existing")
        val bytes = ByteArrayOutputStream().also { out ->
            ZipOutputStream(out).use { zip ->
                for ((dir, id) in listOf("p1" to "d1", "p2" to "d2")) {
                    zip.putNextEntry(ZipEntry("$dir/song.json"))
                    zip.write(manifest(id, "Same").toByteArray(Charsets.UTF_8))
                    zip.closeEntry()
                    zip.putNextEntry(ZipEntry("$dir/notes_hard.json"))
                    zip.write("{}".toByteArray(Charsets.UTF_8))
                    zip.closeEntry()
                }
            }
        }.toByteArray()
        val result = importZipStream(
            open = { ByteArrayInputStream(bytes) },
            dest = root,
            target = ImportTarget.Root,
        )
        assertEquals(2, result.songs)
        assertTrue(File(root, "Same/keep.txt").isFile)
        assertTrue(File(root, "Same_2/song.json").isFile)
        assertTrue(File(root, "Same_3/song.json").isFile)
        root.deleteRecursively()
    }

    @Test
    fun imported_package_names_follow_title_and_skip_taken_names() {
        assertEquals("CODE_1", importedPackageBaseName("CODE:1", null))
        assertEquals("Fallback Name", importedPackageBaseName("   ", "Fallback Name"))
        assertEquals("song", importedPackageBaseName("", null))

        val root = tempRoot()
        File(root, "Code_1").mkdirs()
        val used = HashSet<String>()
        // Existing "Code_1" collides case-insensitively with "code_1".
        assertEquals("code_1_2", uniquePackageName(root, null, "code_1", used))
        File(root, "Folder").mkdirs()
        File(root, "Folder/Fresh").mkdirs()
        assertEquals("Fresh_2", uniquePackageName(root, "Folder", "Fresh", used))
        assertEquals("Fresh_3", uniquePackageName(root, "Folder", "Fresh", used))
        root.deleteRecursively()
    }

    @Test
    fun skin_relative_path_isolates_ui_atlas_and_accepts_non_png_ui_images() {
        assertEquals("ui/atlas.png", skinRelativePath("pack/ui/atlas.png"))
        assertEquals("ui/atlas.png", skinRelativePath("ui\\atlas.png"))
        assertEquals("atlas.png", skinRelativePath("pack/atlas.png"))
        assertEquals("atlas.json", skinRelativePath("atlas.json"))
        assertEquals("ui/bg_select.jpg", skinRelativePath("theme/ui/bg_select.jpg"))
        assertEquals("ui/banner.jpeg", skinRelativePath("ui/banner.jpeg"))
        assertEquals("ui/backdrop.webp", skinRelativePath("ui/backdrop.webp"))
        assertNull(skinRelativePath("ui/readme.txt"))
        assertNull(skinRelativePath("../ui/bg_select.png"))
        assertNull(skinRelativePath("/abs/atlas.png"))
    }

    @Test
    fun skin_zip_import_deletes_stale_unmatched_atlas_partner() {
        val root = tempRoot()
        File(root, "atlas.json").writeText("""{"stale":true}""")
        val pngOnly = ByteArrayOutputStream().also { out ->
            ZipOutputStream(out).use { zip ->
                zip.putNextEntry(ZipEntry("pack/atlas.png"))
                zip.write(byteArrayOf(1, 2, 3))
                zip.closeEntry()
                zip.putNextEntry(ZipEntry("pack/ui/atlas.png"))
                zip.write(byteArrayOf(4, 5, 6))
                zip.closeEntry()
                zip.putNextEntry(ZipEntry("pack/ui/bg_select.jpg"))
                zip.write(byteArrayOf(7, 8, 9))
                zip.closeEntry()
            }
        }.toByteArray()

        val first = importSkinZipStream(open = { ByteArrayInputStream(pngOnly) }, dest = root)
        assertEquals(3, first.files)
        assertTrue(first.errors.isEmpty())
        assertTrue(File(root, "atlas.png").isFile)
        assertTrue(File(root, "ui/atlas.png").isFile)
        assertTrue(File(root, "ui/bg_select.jpg").isFile)
        assertTrue(!File(root, "atlas.json").exists())
        assertEquals(3L, File(root, "atlas.png").length())

        val jsonOnly = ByteArrayOutputStream().also { out ->
            ZipOutputStream(out).use { zip ->
                zip.putNextEntry(ZipEntry("atlas.json"))
                zip.write("""{"atlas":{"width":1,"height":1}}""".toByteArray(Charsets.UTF_8))
                zip.closeEntry()
            }
        }.toByteArray()
        val second = importSkinZipStream(open = { ByteArrayInputStream(jsonOnly) }, dest = root)
        assertEquals(1, second.files)
        assertTrue(File(root, "atlas.json").isFile)
        assertTrue(!File(root, "atlas.png").exists())
        root.deleteRecursively()
    }
}
