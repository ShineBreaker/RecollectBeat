package io.recollectbeat.player

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp

/** K182. result, music_main and result_score_00 place children by their centre
 * in cabinet pixels. Keep this aspect ratio on short displays as well. */
private fun frame(unit: Dp, x: Int, y: Int, w: Int, h: Int) =
    Modifier.offset(unit * (x - w / 2f), unit * (y - h / 2f)).size(unit * w, unit * h)

@Composable
private fun ResultImage(name: String, modifier: Modifier, archive: String = "result") {
    uiBitmap(name, archive)?.let { Image(it, null, modifier, contentScale = ContentScale.FillBounds) }
}

@Composable
private fun BoardText(text: String, height: Dp, color: Color, modifier: Modifier, centered: Boolean = false) {
    val font = with(LocalDensity.current) { height.toSp() }
    Box(modifier, contentAlignment = if (centered) Alignment.Center else Alignment.CenterStart) {
        Text(text, color = color, fontSize = font, lineHeight = font, fontFamily = GameSerif,
            fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
internal fun ResultBoard(
    state: HudState,
    numberTick: Int,
    entry: SongEntry,
    song: SongInfo,
    sfx: SfxPlayer?,
    onExit: () -> Unit,
) {
    val context = LocalContext.current
    // AutoPlay is machine play: the result screen still plays, but nothing is written to the
    // score or skill records.
    val newRecord = remember(entry.id, song.difficulty, state.resultStartNs) {
        !state.autoplay && Records.submit(context, entry.id, song.difficulty, state.score, state.resultRate, state.judgeAreaPercent)
    }
    val skill = remember(entry.id, song.difficulty, state.resultStartNs) {
        Records.skill(context, entry, song.difficulty, state)
    }
    val local = remember(state) { ResultValues.local(state) }
    val button = uiBitmap("main_decide_bt_base", "result")
    BoxWithConstraints(Modifier.fillMaxSize().background(GameTheme.PanelDarkSolid), contentAlignment = Alignment.Center) {
        val unit = minOf(maxWidth / 768, maxHeight / 1360)
        val layout = MenuMovies.resultLayouts["result"]
        val music = MenuMovies.resultLayouts["music_main"]
        val pose by rememberPanelFrame(layout, state.resultStartNs)
        val details by rememberPanelFrame(music, state.resultStartNs)
        val back = {
            sfx?.play("back")
            RbPlayer.nativeStop()
            onExit()
        }
        val retry: () -> Unit = {
            sfx?.play("confirm")
            RbPlayer.nativeStop()
            RbPlayer.nativePlay()
        }
        val buttons = rememberResultButtons(layout, pose, music, details, back, retry)
        Box(Modifier.size(unit * 768, unit * 1360).then(buttons)) {
            uiBitmap("bg_select")?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
            BoardText("RESULT", unit * 28, GameTheme.GoldBright, frame(unit, 116, 35, 162, 46))
            if (state.autoplay) {
                BoardText("AUTOPLAY — 成绩不记录", unit * 18, GameTheme.Gold, frame(unit, 384, 35, 260, 46), true)
            }
            if (state.judgeAreaPercent != 100) {
                BoardText("自定义判定 ${state.judgeAreaPercent}%", unit * 18, GameTheme.Gold, frame(unit, 650, 35, 220, 46), true)
            }
            ResultPlacement(layout, pose, "music", unit, 384, 247, 752, 270) {
                @Composable fun At(key: String, x: Int, y: Int, w: Int, h: Int, body: @Composable () -> Unit) =
                    ResultPlacement(music, details, key, unit, x, y, w, h, body)
                ResultImage("main_base", Modifier.fillMaxSize())
                val family = difficultyFamily(song.difficulty)
                At("main_mj_base", 145, 135, 218, 218) { ResultImage("main_mj_base_$family", Modifier.fillMaxSize()) }
                val cover = remember(entry.coverFile) { entry.coverFile?.let(::decodeCover) } ?: uiBitmap("mj_none")
                if (cover != null) At("mj", 145, 135, 212, 212) {
                    Image(cover, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                }
                At("bpm", 364, 36, 172, 20) { BoardText(song.bpm, unit * 16, GameTheme.ArcadeInk, Modifier.fillMaxSize(), true) }
                At("main_music_name", 375, 80, 204, 27) { BoardText(song.title, unit * 19, GameTheme.ArcadeInk, Modifier.fillMaxSize()) }
                At("main_art_name", 375, 128, 204, 23) { BoardText(song.artist, unit * 16, GameTheme.ArcadeInk, Modifier.fillMaxSize()) }
                val difficultyX = when (family) { "b" -> 306; "m" -> 375; "wh" -> 453; else -> 444 }
                At("main_dif_$family", difficultyX, 215, 80, 80) {
                    DifficultySlot(entry, song.difficulty, true, state.resultStartNs, "result", unit)
                }
                val title = if (state.normalClear) "CLEAR" else "FAILED"
                At("clear", 616, 120, 230, 94) {
                    if (state.resultTitleArt) ResultMovieSurface(ResultSlot.Title, Modifier.fillMaxSize(), title)
                    else ResultTitle(state.normalClear, title, state.resultStartNs, Modifier.fillMaxSize())
                }
                At("result_next_bt", 616, 207, 240, 90) {
                    GameSkinButton("Back", back, Modifier.fillMaxSize(), base = button)
                }
            }
            ResultPlacement(layout, pose, "score_you_00", unit, 198, 717, 376, 636) {
                ScoreBoard(local, state.resultStartNs, numberTick, state.resultSide != 1, false,
                    newRecord, state.resultRecordArt, unit)
            }
            state.rival?.let { rival ->
                ResultPlacement(layout, pose, "score_rival", unit, 570, 717, 376, 636) {
                    ScoreBoard(rival, state.resultStartNs, numberTick, state.resultSide == 1, true,
                        false, false, unit)
                }
            }
            state.collection?.let { totals ->
                ResultPlacement(layout, pose, "score_you_01", unit, 198, 1145, 376, 248) {
                    CollectionNumbers(totals, state.resultSide, skill, state.resultStartNs, numberTick)
                }
            }
            GameSkinButton("Retry", retry, frame(unit, 570, 1145, 240, 90), base = button)
        }
    }
}

@Composable
private fun ScoreBoard(
    values: ResultValues, startNs: Long, tick: Int, red: Boolean, rival: Boolean,
    newRecord: Boolean, recordArt: Boolean, unit: Dp,
) {
    val name = if (rival) "rival" else "you"
    val palette = if (red) "red" else "blue"
    Box(Modifier.fillMaxSize()) {
        ResultNumbers(values, startNs, tick)
        val banner = uiBitmap("result_${name}_$palette", "result")
        val card = MenuMovies.resultLayouts["result_score_00"]
        val pose by rememberPanelFrame(card, startNs)
        @Composable fun At(key: String, x: Int, y: Int, w: Int, h: Int, body: @Composable () -> Unit) =
            ResultPlacement(card, pose, key, unit, x, y, w, h, body)
        At("you", 188, 39, 350, 39) {
            if (banner != null) Image(banner, null, Modifier.fillMaxSize(), contentScale = ContentScale.FillBounds)
            else BoardText(name.uppercase(), unit * 21, Color.White, Modifier.fillMaxSize().background(
                if (red) Color(0xFF94354B) else Color(0xFF355C85)), centered = true)
        }
        val portrait = if (rival) "characard_s_008" else "characard_s_000"
        At("characard_s", 100, 182, 160, 230) { ResultImage(portrait, Modifier.fillMaxSize(), "characard_s_00") }
        At("friend_card_waku", 100, 183, 178, 258) { ResultImage("friend_card_waku_00", Modifier.fillMaxSize()) }
        At("result_rank", 274, 163, 140, 70) {
            if (values.rankArt) {
                ResultMovieSurface(if (rival) ResultSlot.RivalRank else ResultSlot.Rank, Modifier.fillMaxSize(), values.rank)
            } else ResultRank(values.rank, startNs, Modifier.fillMaxSize())
        }
        At("name", 271, 287, 155, 20) {
            BoardText(if (rival) "CPU" else "PLAYER", unit * 15, GameTheme.ArcadeInk, Modifier.fillMaxSize())
        }
        if (newRecord) At("newrecord", 93, 326, 132, 24) {
            if (recordArt) ResultMovieSurface(ResultSlot.Record, Modifier.fillMaxSize(), "NEW RECORD")
            else RecordBadge(startNs, Modifier.fillMaxSize())
        }
    }
}
