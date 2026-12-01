# 界面音效来源

`assets/sfx/ui/` 中的界面音效全部来自 Kenney 的两个素材包。两包均由 Kenney（Kenney Vleugels，
<https://kenney.nl>）以 **Creative Commons Zero 1.0（CC0-1.0）** 发布，允许用于个人、教育和商业
项目，也允许修改与再分发；许可证不要求署名。这里仍保留作者与来源记录，不声称素材由本项目创作。

## 来源包

| 素材包 | 页面 | 原件规模 | 本仓库选用 |
|---|---|---|---|
| Kenney Interface Sounds | <https://kenney.nl/assets/interface-sounds> | 100 个 OGG | 18 个：click、confirm、back、open、close、switch、select、error、confirmation 各 2 个 |
| Kenney UI Audio | <https://kenney.nl/assets/ui-audio> | `Audio/` 下 51 个 OGG（另含 `Preview.ogg`） | 3 个：rollover1..3 各 1 个 |

共选用 21 个文件，约 169 KiB。文件按用途重命名并以原始字节复制，未转码、未剪辑；逐文件的
`source_url`、下载日期、SHA-256 和用途见 `MANIFEST.json`。

## 许可证

- 许可证：CC0 1.0 Universal
- 许可证文本：<https://creativecommons.org/publicdomain/zero/1.0/>
- 两包内附的 `License.txt` 均明确写明 CC0；Kenney 的支持页也说明素材无需署名。

## 尚未入库的音效

判定音（just / great / good / miss）、长条开始/保持/结束、倒计时和结算音尚未入库。它们缺少
可直接使用的完整 CC0 套装，且需要统一的音色和无缝循环；按
`.agents/workfile/main/analysis/m3e-and-sfx-sources.md` §B.5 第 2 步，优先自行合成或录制。
长条与打击音的事件键见 `docs/assets.md` §3.3。
