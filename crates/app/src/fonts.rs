//! 气泡和 Zzz 用的系统字体。用到时才在后台读取，平时不占内存，读取时也不会卡住动画。
use cat_effects::{FontData, FontSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// 依次查找。后一个包含中文、体积大，前面的字体缺字时才读。
const FILES: [&str; 2] = ["arialbd.ttf", "msyhbd.ttc"];

/// 设置窗口与自绘菜单共用的中文界面字体。
pub fn ui_font(bold: bool) -> Result<FontSet, String> {
    let mut fonts = FontSet::new();
    let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
    let candidates: Vec<(PathBuf, u32)> = vec![
        (dir.join(if bold { "msyhbd.ttc" } else { "msyh.ttc" }), 0),
        (dir.join("simsun.ttc"), 0),
        (
            PathBuf::from(if bold {
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc"
            } else {
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"
            }),
            2,
        ),
        (
            PathBuf::from(if bold {
                "/System/Library/Fonts/STHeiti Medium.ttc"
            } else {
                "/System/Library/Fonts/STHeiti Light.ttc"
            }),
            0,
        ),
        (PathBuf::from("/System/Library/Fonts/Hiragino Sans GB.ttc"), if bold { 2 } else { 0 }),
        (PathBuf::from("/System/Library/Fonts/Hiragino Sans GB.ttc"), 0),
        (PathBuf::from("/System/Library/Fonts/PingFang.ttc"), 0),
        (PathBuf::from("/System/Library/Fonts/Supplemental/Songti.ttc"), 0),
    ];
    for (path, index) in candidates {
        if let Ok(f) = FontData::from_file(path, index) {
            fonts.push(f);
            return Ok(fonts);
        }
    }
    Err("未找到中文字体，请安装简体中文字体".into())
}

pub struct Fonts {
    /// 按优先级尝试的系统字体文件；为空时不加载任何字体（例如在 Linux 上测试）。
    candidates: Vec<PathBuf>,
    set: FontSet,
    /// 已经读过几个文件。
    tried: usize,
    loading: Option<Receiver<FontData>>,
    /// 上次确认过不缺字的文字。
    checked: String,
}

impl Fonts {
    pub fn system() -> Self {
        #[cfg(target_os = "macos")]
        {
            return Self::from_paths(vec![
                PathBuf::from("/System/Library/Fonts/Supplemental/Arial Bold.ttf"),
                PathBuf::from("/System/Library/Fonts/Helvetica.ttc"),
                PathBuf::from("/System/Library/Fonts/STHeiti Medium.ttc"),
                PathBuf::from("/System/Library/Fonts/Hiragino Sans GB.ttc"),
                PathBuf::from("/System/Library/Fonts/PingFang.ttc"),
            ]);
        }
        #[cfg(not(target_os = "macos"))]
        {
            Self::new(std::env::var_os("WINDIR").map(|d| PathBuf::from(d).join("Fonts")))
        }
    }

    fn from_paths(candidates: Vec<PathBuf>) -> Self {
        Self { candidates, set: FontSet::new(), tried: 0, loading: None, checked: String::new() }
    }

    fn new(dir: Option<PathBuf>) -> Self {
        let candidates = dir.map_or_else(Vec::new, |d| FILES.iter().map(|f| d.join(f)).collect());
        Self::from_paths(candidates)
    }

    /// 能写出 `text` 的字体。还在读取时返回 `None`，过几帧再问。
    pub fn get(&mut self, text: &str) -> Option<&FontSet> {
        while self.checked != text && !text.is_empty() {
            if let Some(loading) = &self.loading {
                match loading.try_recv() {
                    Ok(font) => self.set.push(font),
                    Err(TryRecvError::Empty) => return None,
                    Err(TryRecvError::Disconnected) => {} // 没有这个字体，或者打不开
                }
                self.loading = None;
            }
            let complete = text.chars().all(|c| c.is_whitespace() || self.set.resolve_char(c).is_some());
            match self.candidates.get(self.tried) {
                Some(path) if !complete => {
                    let (path, (done, loading)) = (path.clone(), channel());
                    std::thread::spawn(move || FontData::from_file(path, 0).map(|font| done.send(font)));
                    self.loading = Some(loading);
                    self.tried += 1;
                }
                // 都读过了还缺字，就用现有的
                _ => self.checked = text.into(),
            }
        }
        Some(&self.set)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn wait(fonts: &mut Fonts, text: &str) -> usize {
        let start = Instant::now();
        while fonts.get(text).is_none() {
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(1));
        }
        fonts.set.len()
    }

    #[test]
    fn reads_only_the_fonts_the_text_needs() {
        let dir = std::env::temp_dir().join(format!("cat-cursor-fonts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let from = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../effects/assets/fonts");
        std::fs::copy(from.join("DejaVuSans-Bold-subset.ttf"), dir.join(FILES[0])).unwrap();
        std::fs::copy(from.join("NotoSansCJKsc-Bold-subset.otf"), dir.join(FILES[1])).unwrap();

        let mut fonts = Fonts::new(Some(dir.clone()));
        assert!(fonts.get("").unwrap().is_empty(), "用不到文字时不读");
        for c in cat_core::builtins() {
            assert_eq!(wait(&mut fonts, &c.word), 1, "内置角色的叫声用不到中文字体");
        }
        assert_eq!(wait(&mut fonts, "喵"), 2);
        std::fs::remove_dir_all(dir).unwrap();

        // 没有字体时照常显示，不会一直等
        assert_eq!(wait(&mut Fonts::new(Some("no-such-dir".into())), "Z"), 0);
        assert_eq!(wait(&mut Fonts::new(None), "Z"), 0);
    }
}
