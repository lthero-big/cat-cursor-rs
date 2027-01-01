# 声音来源

动物的声音剪自下列录音，全部是 CC0 或公有领域，允许修改、商用和分发，不要求署名。许可均于 2026-12-31 在原始页面逐个核对，文件同日下载。

| 文件 | 内容 | 原始录音 | 作者 | 许可 | 本地文件名 |
|---|---|---|---|---|---|
| `cat-1`～`3` | 猫叫 | [Meow of a pleading cat](https://commons.wikimedia.org/wiki/File:Meow_of_a_pleading_cat.oga) | Heismark | 公有领域（PD-self） | `cat6.oga` |
| `cat-4`、`5` | 猫叫 | [NoTrip](https://commons.wikimedia.org/wiki/File:NoTrip.ogg) | Heismark | 公有领域（PD-self） | `cat7.ogg` |
| `cat-6` | 猫叫 | [GettingOutImpatient](https://commons.wikimedia.org/wiki/File:GettingOutImpatient.ogg) | Heismark | 公有领域（PD-self） | `cat8.ogg` |
| `purr-1`～`4` | 猫呼噜 | [Whiskers' purr](https://commons.wikimedia.org/wiki/File:Whiskers%27_purr.ogg) | Adam Cuerden | 公有领域（PD-self） | `purr5.ogg` |
| `dog-large-1`～`6` | 大狗 | [Red Library: Animals Dogs](https://archive.org/details/Red_Library_Animals_Dogs)，`R01-52-Large Dog Barking.wav` | USC Cinema / Sunset Editorial 音效库 | CC0 1.0 | `dogL1.wav` |
| `dog-small-1`～`6` | 小狗 | [GOLD TAPE: 12 Animals](https://archive.org/details/GOLD_TAPE_12_Animals)，`G12-12-Small Dog Barking.wav` | USC Cinema / Sunset Editorial 音效库 | CC0 1.0 | `dogS6.wav` |
| `duck-1`～`5` | 鸭子 | [Ducks snatching](https://commons.wikimedia.org/wiki/File:Ducks_snatching.ogg) | Bert76 | CC0 1.0 | `duck2.ogg` |
| `fox-1`～`4` | 赤狐 | [Sound Library - Red Fox](https://www.nps.gov/yell/learn/photosmultimedia/sounds-redfox.htm) | 美国国家公园管理局（NPS）/ Shan Burson | 公有领域（[音库说明](https://www.nps.gov/yell/learn/photosmultimedia/soundlibrary.htm)） | `fox1.mp3` |
| `bear-1`～`5` | 小熊哼叫 | [Bear with cubs](https://www.nps.gov/subjects/sound/sounds-bearcubs.htm) | 美国国家公园管理局（NPS） | 公有领域（[音库说明](https://www.nps.gov/subjects/sound/gallery.htm)） | `bearcub.mp3` |
| `rabbit-1`～`6` | 兔子，用豚鼠的轻哼代替 | [Guinea Pig Happy](https://commons.wikimedia.org/wiki/File:Guinea_Pig_Happy.ogg) | The undertow | 公有领域（PD-self） | `gp2.ogg` |
| `hamster-1`～`5` | 仓鼠，用豚鼠的啾啾声代替 | [Guinea Pig Chirping](https://commons.wikimedia.org/wiki/File:Guinea_Pig_Chirping.ogg) | The undertow | 公有领域（PD-self） | `gp1.ogg` |

`tap-*`（点击）、`roll-*`（滚动）、`fall-*`（摔倒）由本项目合成，适用仓库的 [LICENSE](../../../LICENSE)。

## 所做的修改

全部录音：剪取单次叫声，转为单声道 24 kHz，滤掉低频轰鸣和刺耳的高频，统一响度，首尾渐变。另外：

- 狗、鸭子、熊、兔子、仓鼠、呼噜：降噪。
- 呼噜：缩小吸气和呼气的音量差。
- 兔子放慢到 0.85 倍，仓鼠加快到 1.25 倍，音高随之变化。

每段的起止时间和参数在 [`make_sounds.py`](../scripts/make_sounds.py)。重新生成时，把原始录音按上表的本地文件名放进一个目录：

```
python3 crates/audio/scripts/make_sounds.py 原始录音目录
```

需要 numpy 和 ffmpeg。脚本会核对原始录音的哈希值。

## 增加声音

只用原始页面明确写着 CC0 或公有领域、不必登录就能下载的录音。需要署名、禁止商用、来源不明的不用。每种声音准备 4～6 个版本，并在上表补一行。
