//! 读取角色文件：一次列出全部问题，每条都指明字段和应有的内容。

use crate::quadruped::Rgb;
use serde_json::{Map, Value};
use std::{cell::RefCell, collections::BTreeSet, fmt};

/// 角色文件为什么不能用。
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
        write!(f, "角色文件 {} 有问题：{}", self.file, self.problems.join("；"))
    }
}
impl std::error::Error for LoadError {}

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
    pub fn num(&self, key: &str, min: f32, max: f32) -> f32 {
        let Some(v) = self.required(key) else { return min };
        match v.as_f64() {
            Some(x) if x >= min as f64 && x <= max as f64 => x as f32,
            _ => {
                self.wrong(key, format!(" {min} 到 {max} 之间的数字"), v);
                min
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
    pub fn color(&self, key: &str) -> Rgb {
        self.required(key).map_or([0.0; 3], |v| self.parse_color(key, v))
    }
    pub fn maybe_color(&self, key: &str) -> Option<Rgb> {
        self.optional(key).map(|v| self.parse_color(key, v))
    }
    fn parse_color(&self, key: &str, v: &Value) -> Rgb {
        let hex = v.as_str().filter(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()));
        match hex.and_then(|s| u32::from_str_radix(s, 16).ok()) {
            Some(n) => [n >> 16 & 255, n >> 8 & 255, n & 255].map(|c| c as f32 / 255.0),
            None => {
                self.wrong(key, "六位颜色，例如 \"F08C2E\"", v);
                [0.0; 3]
            }
        }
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
    /// 报告不认识的字段，多半是写错了名字。
    pub fn finish(&self) {
        let seen = self.seen.borrow();
        for k in self.map.into_iter().flat_map(|m| m.keys()).filter(|k| !seen.contains(*k)) {
            self.problem(k, "是不认识的字段，请检查拼写");
        }
    }
}
