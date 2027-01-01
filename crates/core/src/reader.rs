//! 读取角色和服装文件：一次列出全部问题，每条都指明字段和应有的内容。

use crate::quadruped::Rgb;
use serde_json::{Map, Value};
use std::{cell::RefCell, collections::BTreeSet, fmt, path::Path};

/// 角色或服装文件为什么不能用。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadError {
    pub file: String,
    pub problems: Vec<String>,
}
impl LoadError {
    pub(crate) fn one(file: &str, problem: impl Into<String>) -> Self {
        LoadError { file: file.into(), problems: vec![problem.into()] }
    }
}
impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "文件 {} 有问题：{}", self.file, self.problems.join("；"))
    }
}
impl std::error::Error for LoadError {}

/// 认出 JSON 和版本。先认版本，免得对新版文件报出一堆不相干的错误。
pub(crate) fn document(file: &str, json: &[u8], version: u64) -> Result<Map<String, Value>, LoadError> {
    let json = json.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(json); // 记事本会加的 BOM
    let value = serde_json::from_slice(json).map_err(|e| {
        LoadError::one(file, format!("第 {} 行第 {} 列附近不是正确的 JSON（{e}）", e.line(), e.column()))
    })?;
    let Value::Object(map) = value else {
        return Err(LoadError::one(file, "最外层应为一组字段 { … }"));
    };
    match map.get("schema_version") {
        None => Err(LoadError::one(file, "schema_version 缺少这个字段")),
        Some(v) if v.as_u64() != Some(version) => {
            let hint = if v.as_u64().is_some_and(|n| n > version) { "，请更新软件" } else { "" };
            Err(LoadError::one(file, format!("schema_version 应为 {version}，实际是 {v}{hint}")))
        }
        _ => Ok(map),
    }
}
/// 读取 [`document`] 认过的内容，有任何问题就全部报告。
pub(crate) fn read<T>(file: &str, map: &Map<String, Value>, read: impl FnOnce(&Obj) -> T) -> Result<T, LoadError> {
    let problems = RefCell::new(Vec::new());
    let o = Obj::new(map, &problems);
    o.optional("schema_version");
    let out = read(&o);
    o.finish();
    let problems = problems.into_inner();
    if problems.is_empty() {
        Ok(out)
    } else {
        Err(LoadError { file: file.into(), problems })
    }
}
/// 文件名和内容。
pub(crate) type JsonFile = (String, Result<Vec<u8>, LoadError>);
/// 一个目录里的全部 JSON 文件，按文件名排序。
pub(crate) fn json_files(dir: &Path) -> std::io::Result<Vec<JsonFile>> {
    let mut paths: Vec<_> = std::fs::read_dir(dir)?.map(|e| e.map(|e| e.path())).collect::<Result<_, _>>()?;
    paths.retain(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")));
    paths.sort();
    let read = |p: std::path::PathBuf| {
        let file = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let json = std::fs::read(&p).map_err(|e| LoadError::one(&file, format!("读不了文件（{e}）")));
        (file, json)
    };
    Ok(paths.into_iter().map(read).collect())
}

pub(crate) fn valid_id(s: &str) -> bool {
    let bytes = s.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 64
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes.iter().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
}

pub(crate) fn rgb(n: u32) -> Rgb {
    [n >> 16 & 255, n >> 8 & 255, n & 255].map(|c| c as f32 / 255.0)
}
/// 颜色在文件里的写法。
pub(crate) fn hex(c: Rgb) -> Value {
    let [r, g, b] = c.map(|x| (x * 255.0).round().clamp(0.0, 255.0) as u8);
    format!("{r:02X}{g:02X}{b:02X}").into()
}
/// 数字在文件里的写法：1.05 而不是 1.0499999523。
pub(crate) fn number(x: f32) -> Value {
    x.to_string().parse::<f64>().map_or(Value::Null, Value::from)
}

/// JSON 里的一个对象。出错时记下来并返回占位值，最后统一报告。
pub(crate) struct Obj<'a> {
    map: Option<&'a Map<String, Value>>,
    path: String,
    seen: RefCell<BTreeSet<String>>,
    problems: &'a RefCell<Vec<String>>,
}

fn show(v: &Value) -> String {
    let s = v.to_string();
    if s.chars().count() > 40 {
        s.chars().take(40).collect::<String>() + "…"
    } else {
        s
    }
}

impl<'a> Obj<'a> {
    pub fn new(map: &'a Map<String, Value>, problems: &'a RefCell<Vec<String>>) -> Self {
        Obj { map: Some(map), path: String::new(), seen: Default::default(), problems }
    }
    pub fn problem(&self, key: &str, text: impl fmt::Display) {
        self.problems.borrow_mut().push(format!("{}{key} {text}", self.path));
    }
    /// 可以不写或写 null 的字段。
    fn optional(&self, key: &str) -> Option<&'a Value> {
        self.seen.borrow_mut().insert(key.into());
        self.map?.get(key).filter(|v| !v.is_null())
    }
    fn required(&self, key: &str) -> Option<&'a Value> {
        let v = self.optional(key);
        // 上一级本身缺失时已经报告过，不再逐个报告
        if v.is_none() && self.map.is_some() {
            self.problem(key, "缺少这个字段");
        }
        v
    }
    fn wrong(&self, key: &str, want: impl fmt::Display, got: &Value) {
        self.problem(key, format!("应为{want}，实际是 {}", show(got)));
    }

    pub fn text(&self, key: &str) -> String {
        match self.required(key) {
            Some(Value::String(s)) if !s.trim().is_empty() => s.clone(),
            Some(v) => {
                self.wrong(key, "非空文字", v);
                String::new()
            }
            None => String::new(),
        }
    }
    pub fn id_text(&self, key: &str) -> String {
        let s = self.text(key);
        if !s.is_empty() && !valid_id(&s) {
            self.problem(key, "只能使用小写 ASCII 字母、数字、- 和 _，以字母或数字开头，长度 1..=64");
        }
        s
    }
    pub fn maybe_id(&self, key: &str) -> Option<String> {
        let s = self.maybe_text(key)?;
        if !valid_id(&s) {
            self.problem(key, "只能使用小写 ASCII 字母、数字、- 和 _，以字母或数字开头，长度 1..=64");
            return None;
        }
        Some(s)
    }
    pub fn req_value(&self, key: &str) -> Option<&'a Value> {
        self.required(key)
    }
    pub fn opt_value(&self, key: &str) -> Option<&'a Value> {
        self.optional(key)
    }
    pub fn parse_rgb_u8(&self, key: &str) -> [u8; 3] {
        match self.required(key) {
            Some(v) => self.parse_rgb_u8_val(key, v),
            None => [0; 3],
        }
    }
    pub fn parse_rgb_u8_val(&self, key: &str, v: &Value) -> [u8; 3] {
        let hex = v.as_str().filter(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()));
        match hex.and_then(|s| u32::from_str_radix(s, 16).ok()) {
            Some(n) => [((n >> 16) & 255) as u8, ((n >> 8) & 255) as u8, (n & 255) as u8],
            None => {
                self.wrong(key, "六位颜色，例如 \"F08C2E\"", v);
                [0; 3]
            }
        }
    }
    pub fn sub_obj(&self, key: &str, v: &'a Value) -> Obj<'a> {
        self.nested(key, Some(v))
    }
    pub fn maybe_text(&self, key: &str) -> Option<String> {
        match self.optional(key)? {
            Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
            v => {
                self.wrong(key, "非空文字", v);
                None
            }
        }
    }
    pub fn num(&self, key: &str, min: f32, max: f32) -> f32 {
        self.required(key).map_or(min, |v| self.parse_num(key, v, min, max))
    }
    pub fn num_or(&self, key: &str, min: f32, max: f32, default: f32) -> f32 {
        self.optional(key).map_or(default, |v| self.parse_num(key, v, min, max))
    }
    pub fn maybe_num(&self, key: &str, min: f32, max: f32) -> Option<f32> {
        self.optional(key).map(|v| self.parse_num(key, v, min, max))
    }
    pub fn num_f64(&self, key: &str, min: f64, max: f64) -> f64 {
        self.required(key).map_or(min, |v| match v.as_f64() {
            Some(x) if x.is_finite() && x >= min && x <= max => x,
            _ => {
                self.wrong(key, format!(" {min} 到 {max} 之间的数字"), v);
                min
            }
        })
    }
    pub fn flag_required(&self, key: &str) -> bool {
        match self.required(key) {
            Some(Value::Bool(b)) => *b,
            Some(v) => {
                self.wrong(key, " true 或 false", v);
                false
            }
            None => false,
        }
    }
    pub fn has(&self, key: &str) -> bool {
        self.map.is_some_and(|m| m.get(key).is_some_and(|v| !v.is_null()))
    }
    pub fn map_entries<T>(&self, key: &str, read: impl Fn(&str, &Obj) -> T) -> Option<Vec<(String, T)>> {
        let v = self.optional(key)?;
        let Some(map) = v.as_object() else {
            self.wrong(key, "一组命名字段 { … }", v);
            return Some(Vec::new());
        };
        let mut out = Vec::with_capacity(map.len());
        for (name, val) in map {
            let o = self.nested(&format!("{key}.{name}"), Some(val));
            let item = read(name, &o);
            o.finish();
            out.push((name.clone(), item));
        }
        Some(out)
    }
    fn parse_num(&self, key: &str, v: &Value, min: f32, max: f32) -> f32 {
        match v.as_f64().map(|x| x as f32) {
            Some(x) if x.is_finite() && x >= min && x <= max => x,
            _ => {
                self.wrong(key, format!(" {min} 到 {max} 之间的数字"), v);
                min
            }
        }
    }
    /// 固定个数的一串数字。
    pub fn nums<const N: usize>(&self, key: &str, min: f32, max: f32) -> [f32; N] {
        self.required(key).map_or([min; N], |v| self.parse_nums(key, v, min, max))
    }
    pub fn nums_or<const N: usize>(&self, key: &str, min: f32, max: f32, default: [f32; N]) -> [f32; N] {
        self.optional(key).map_or(default, |v| self.parse_nums(key, v, min, max))
    }
    fn parse_nums<const N: usize>(&self, key: &str, v: &Value, min: f32, max: f32) -> [f32; N] {
        match v.as_array().filter(|a| a.len() == N) {
            Some(a) => std::array::from_fn(|i| self.parse_num(&format!("{key}[{i}]"), &a[i], min, max)),
            None => {
                self.wrong(key, format!(" {N} 个数字，例如 [{}]", ["0"; N].join(", ")), v);
                [min; N]
            }
        }
    }
    pub fn flag(&self, key: &str) -> bool {
        match self.optional(key) {
            None => false,
            Some(Value::Bool(b)) => *b,
            Some(v) => {
                self.wrong(key, " true 或 false", v);
                false
            }
        }
    }
    pub fn choice<T: Copy>(&self, key: &str, options: &[(&str, T)]) -> T {
        if let Some(v) = self.required(key) {
            if let Some(o) = options.iter().find(|o| v.as_str() == Some(o.0)) {
                return o.1;
            }
            let names: Vec<_> = options.iter().map(|o| o.0).collect();
            self.wrong(key, format!("以下之一：{}", names.join("、")), v);
        }
        options[0].1
    }
    /// 不写时用第一个选项。
    pub fn choice_or<T: Copy>(&self, key: &str, options: &[(&str, T)]) -> T {
        match self.optional(key) {
            Some(_) => self.choice(key, options),
            None => options[0].1,
        }
    }
    /// 可以不写或写 null；写了就必须匹配给定选项之一。
    pub fn maybe_choice<T: Copy>(&self, key: &str, options: &[(&str, T)]) -> Option<T> {
        self.optional(key).map(|_| self.choice(key, options))
    }
    pub fn color(&self, key: &str) -> Rgb {
        self.required(key).map_or([0.0; 3], |v| self.parse_color(key, v))
    }
    pub fn maybe_color(&self, key: &str) -> Option<Rgb> {
        self.optional(key).map(|v| self.parse_color(key, v))
    }
    fn parse_color(&self, key: &str, v: &Value) -> Rgb {
        let hex = v.as_str().filter(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()));
        match hex.and_then(|s| u32::from_str_radix(s, 16).ok()) {
            Some(n) => rgb(n),
            None => {
                self.wrong(key, "六位颜色，例如 \"F08C2E\"", v);
                [0.0; 3]
            }
        }
    }

    /// 一串颜色，个数在 `min` 到 `max` 之间。
    pub fn colors(&self, key: &str, min: usize, max: usize) -> Vec<Rgb> {
        self.required(key).map_or(Vec::new(), |v| self.parse_colors(key, v, min, max))
    }
    pub fn colors_or_none(&self, key: &str, max: usize) -> Vec<Rgb> {
        self.optional(key).map_or(Vec::new(), |v| self.parse_colors(key, v, 0, max))
    }
    fn parse_colors(&self, key: &str, v: &Value, min: usize, max: usize) -> Vec<Rgb> {
        match v.as_array().filter(|a| (min..=max).contains(&a.len())) {
            Some(a) => a.iter().enumerate().map(|(i, c)| self.parse_color(&format!("{key}[{i}]"), c)).collect(),
            None => {
                self.wrong(key, format!(" {min} 到 {max} 个颜色，例如 [\"F08C2E\"]"), v);
                Vec::new()
            }
        }
    }

    /// 至少有一项的列表，每项是一组字段。
    pub fn list<T>(&self, key: &str, read: impl FnMut(&Obj) -> T) -> Vec<T> {
        let Some(v) = self.required(key) else { return Vec::new() };
        self.parse_list(key, v, false, read)
    }
    /// 可以没有的列表，每项是一组字段。
    pub fn maybe_list<T>(&self, key: &str, read: impl FnMut(&Obj) -> T) -> Option<Vec<T>> {
        let v = self.optional(key)?;
        Some(self.parse_list(key, v, true, read))
    }
    fn parse_list<T>(&self, key: &str, v: &'a Value, allow_empty: bool, mut read: impl FnMut(&Obj) -> T) -> Vec<T> {
        let Some(items) = v.as_array().filter(|a| allow_empty || !a.is_empty()) else {
            self.wrong(key, if allow_empty { "列表 [ … ]" } else { "至少有一项的列表 [ … ]" }, v);
            return Vec::new();
        };
        let mut one = |(i, v): (usize, &'a Value)| {
            let o = self.nested(&format!("{key}[{i}]"), Some(v));
            let out = read(&o);
            o.finish();
            out
        };
        items.iter().enumerate().map(|pair| one(pair)).collect()
    }

    fn nested(&self, key: &str, v: Option<&'a Value>) -> Obj<'a> {
        let map = v.and_then(|v| {
            if !v.is_object() {
                self.wrong(key, "一组字段 { … }", v);
            }
            v.as_object()
        });
        Obj { map, path: format!("{}{key}.", self.path), seen: Default::default(), problems: self.problems }
    }
    /// 必须有的一组字段。
    pub fn group<T>(&self, key: &str, read: impl FnOnce(&Obj) -> T) -> T {
        let o = self.nested(key, self.required(key));
        let out = read(&o);
        o.finish();
        out
    }
    /// 可以没有的一组字段。
    pub fn maybe_group<T>(&self, key: &str, read: impl FnOnce(&Obj) -> T) -> Option<T> {
        let o = self.nested(key, Some(self.optional(key)?));
        let out = read(&o);
        o.finish();
        Some(out)
    }
    /// 报告不认识的字段，多半是写错了名字或需要更新软件。
    pub fn finish(&self) {
        let seen = self.seen.borrow();
        for k in self.map.into_iter().flat_map(|m| m.keys()).filter(|k| !seen.contains(*k)) {
            self.problem(k, "是不认识的字段，请检查拼写或更新软件");
        }
    }
}
