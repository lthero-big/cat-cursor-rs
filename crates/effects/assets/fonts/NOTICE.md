# 测试用开源字体说明

`crates/effects` 运行时由调用方通过 `FontSet` 传入字体字节，不依赖任何操作系统字体目录。
本目录中的字体仅用于单元测试与总览图（`overview` 示例）生成：

1. **`DejaVuSans-Bold-subset.ttf`**
   - 来源：DejaVu Fonts（`DejaVuSans-Bold.ttf` 的子集，覆盖基础拉丁字母、数字、Latin-1 扩展与常用标点，作为测试与示例的主字体）
   - 许可证：Bitstream Vera / DejaVu 许可证，详见同目录 `LICENSE-DEJAVU.txt`。
2. **`NotoSansCJKsc-Bold-subset.otf`**
   - 来源：Google / Adobe Noto Sans CJK SC Bold（`NotoSansCJK-Bold.ttc` face index 2 的子集，作为中文后备字体，覆盖上游全部中文气泡台词、常用标点与测试汉字）
   - 许可证：SIL Open Font License 1.1（无保留字体名），详见同目录 `LICENSE-NOTO-CJK-OFL-1.1.txt`。
