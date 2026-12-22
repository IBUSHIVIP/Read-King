//! Legado（阅读 3.0）书源数据模型与导入解析。
//!
//! 书源 JSON 完全按照 Legado 的字段命名（camelCase）反序列化，原始 JSON 会整条保存到
//! `book_sources.raw_json`，规则引擎直接使用这些规则，不需要用户改写成别的格式。

use serde::{Deserialize, Serialize};
use serde_json::Value;

fn empty_to_none(s: &Option<String>) -> Option<String> {
    s.as_ref().filter(|v| !v.trim().is_empty()).cloned()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SearchRule {
    pub book_list: Option<String>,
    pub name: Option<String>,
    pub author: Option<String>,
    pub book_url: Option<String>,
    pub cover_url: Option<String>,
    pub intro: Option<String>,
    pub kind: Option<String>,
    pub last_chapter: Option<String>,
    pub word_count: Option<String>,
    pub check_key_word: Option<String>,
}

impl SearchRule {
    pub fn book_list(&self) -> &str {
        self.book_list.as_deref().unwrap_or("").trim()
    }
    pub fn name(&self) -> &str {
        self.name.as_deref().unwrap_or("").trim()
    }
    pub fn author(&self) -> &str {
        self.author.as_deref().unwrap_or("").trim()
    }
    pub fn book_url(&self) -> &str {
        self.book_url.as_deref().unwrap_or("").trim()
    }
    pub fn cover_url(&self) -> &str {
        self.cover_url.as_deref().unwrap_or("").trim()
    }
    pub fn intro(&self) -> &str {
        self.intro.as_deref().unwrap_or("").trim()
    }
    pub fn kind(&self) -> &str {
        self.kind.as_deref().unwrap_or("").trim()
    }
    pub fn last_chapter(&self) -> &str {
        self.last_chapter.as_deref().unwrap_or("").trim()
    }
    pub fn word_count(&self) -> &str {
        self.word_count.as_deref().unwrap_or("").trim()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BookInfoRule {
    pub init: Option<String>,
    pub name: Option<String>,
    pub author: Option<String>,
    pub cover_url: Option<String>,
    pub intro: Option<String>,
    pub kind: Option<String>,
    pub last_chapter: Option<String>,
    pub word_count: Option<String>,
    pub toc_url: Option<String>,
    pub download_urls: Option<String>,
    pub can_re_name: Option<String>,
}

impl BookInfoRule {
    fn get(v: &Option<String>) -> &str {
        v.as_deref().unwrap_or("").trim()
    }
    pub fn init(&self) -> &str {
        Self::get(&self.init)
    }
    pub fn name(&self) -> &str {
        Self::get(&self.name)
    }
    pub fn author(&self) -> &str {
        Self::get(&self.author)
    }
    pub fn cover_url(&self) -> &str {
        Self::get(&self.cover_url)
    }
    pub fn intro(&self) -> &str {
        Self::get(&self.intro)
    }
    pub fn kind(&self) -> &str {
        Self::get(&self.kind)
    }
    pub fn last_chapter(&self) -> &str {
        Self::get(&self.last_chapter)
    }
    pub fn toc_url(&self) -> &str {
        Self::get(&self.toc_url)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TocRule {
    pub chapter_list: Option<String>,
    pub chapter_name: Option<String>,
    pub chapter_url: Option<String>,
    pub is_volume: Option<String>,
    pub next_toc_url: Option<String>,
    pub update_time: Option<String>,
    pub is_pay: Option<String>,
    pub is_vip: Option<String>,
}

impl TocRule {
    fn get(v: &Option<String>) -> &str {
        v.as_deref().unwrap_or("").trim()
    }
    pub fn chapter_list(&self) -> &str {
        Self::get(&self.chapter_list)
    }
    pub fn chapter_name(&self) -> &str {
        Self::get(&self.chapter_name)
    }
    pub fn chapter_url(&self) -> &str {
        Self::get(&self.chapter_url)
    }
    pub fn is_volume(&self) -> &str {
        Self::get(&self.is_volume)
    }
    pub fn next_toc_url(&self) -> &str {
        Self::get(&self.next_toc_url)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ContentRule {
    pub content: Option<String>,
    pub replace_regex: Option<String>,
    pub next_content_url: Option<String>,
    pub source_regex: Option<String>,
    pub image_style: Option<String>,
}

impl ContentRule {
    fn get(v: &Option<String>) -> &str {
        v.as_deref().unwrap_or("").trim()
    }
    pub fn content(&self) -> &str {
        Self::get(&self.content)
    }
    pub fn replace_regex(&self) -> &str {
        Self::get(&self.replace_regex)
    }
    pub fn next_content_url(&self) -> &str {
        Self::get(&self.next_content_url)
    }
}

/// 一个 Legado 书源（与 662.json 里的字段一一对应）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BookSource {
    pub book_source_name: String,
    pub book_source_url: String,
    pub book_source_group: Option<String>,
    pub book_source_type: Option<i64>,
    pub book_source_comment: Option<String>,
    pub enabled: Option<bool>,
    pub enabled_explore: Option<bool>,
    pub enabled_cookie_jar: Option<bool>,
    pub search_url: Option<String>,
    pub explore_url: Option<String>,
    pub header: Option<String>,
    pub login_url: Option<String>,
    pub book_url_pattern: Option<String>,
    pub weight: Option<i64>,
    pub custom_order: Option<i32>,
    pub last_update_time: Option<i64>,
    pub respond_time: Option<i64>,
    pub rule_search: Option<SearchRule>,
    pub rule_book_info: Option<BookInfoRule>,
    pub rule_toc: Option<TocRule>,
    pub rule_content: Option<ContentRule>,
}

impl BookSource {
    pub fn name(&self) -> String {
        self.book_source_name.trim().to_string()
    }

    pub fn url(&self) -> String {
        self.book_source_url.trim().to_string()
    }

    pub fn group(&self) -> String {
        self.book_source_group.clone().unwrap_or_default().trim().to_string()
    }

    pub fn source_type(&self) -> i64 {
        self.book_source_type.unwrap_or(0)
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.unwrap_or(true)
    }

    pub fn search_rule(&self) -> SearchRule {
        self.rule_search.clone().unwrap_or_default()
    }

    pub fn book_info_rule(&self) -> BookInfoRule {
        self.rule_book_info.clone().unwrap_or_default()
    }

    pub fn toc_rule(&self) -> TocRule {
        self.rule_toc.clone().unwrap_or_default()
    }

    pub fn content_rule(&self) -> ContentRule {
        self.rule_content.clone().unwrap_or_default()
    }

    pub fn search_url(&self) -> Option<String> {
        empty_to_none(&self.search_url)
    }

    pub fn header(&self) -> Option<String> {
        empty_to_none(&self.header)
    }

    /// 从数据库保存的原始 JSON 恢复书源。
    pub fn from_raw(raw: &str) -> Result<Self, String> {
        serde_json::from_str::<BookSource>(raw).map_err(|e| format!("书源解析失败: {e}"))
    }
}

/// 解析结果中的一条书源（附带格式化后的原始 JSON）。
#[derive(Debug, Clone)]
pub struct ParsedSource {
    pub source: BookSource,
    pub raw: String,
}

#[derive(Debug, Clone)]
pub struct ParseReport {
    pub sources: Vec<ParsedSource>,
    /// 输入里的总条目数（含无效条目）。
    pub total: usize,
    /// 因缺少名称/地址或格式错误被跳过的条数。
    pub invalid: usize,
}

/// 解析用户导入的 Legado 书源 JSON 文本。
///
/// 支持三种常见形式：
/// 1. 书源数组 `[ {...}, {...} ]`（如 662.json）
/// 2. 单个书源对象 `{...}`
/// 3. `{ "bookSources": [ ... ] }`（部分备份文件）
pub fn parse_sources(text: &str) -> Result<ParseReport, String> {
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Err("文件内容为空".into());
    }
    let value: Value =
        serde_json::from_str(text).map_err(|e| format!("不是有效的 JSON 文件：{e}"))?;
    let items: Vec<Value> = match &value {
        Value::Array(arr) => arr.clone(),
        Value::Object(map) => {
            if let Some(Value::Array(arr)) = map.get("bookSources") {
                arr.clone()
            } else {
                vec![value.clone()]
            }
        }
        _ => return Err("JSON 根节点应为数组或对象".into()),
    };

    let total = items.len();
    let mut sources = Vec::new();
    let mut invalid = 0usize;
    for item in items {
        match serde_json::from_value::<BookSource>(item.clone()) {
            Ok(source) => {
                if source.name().is_empty() || source.url().is_empty() {
                    invalid += 1;
                    continue;
                }
                let raw = serde_json::to_string(&item).unwrap_or_default();
                sources.push(ParsedSource { source, raw });
            }
            Err(_) => invalid += 1,
        }
    }
    if sources.is_empty() {
        return Err(format!(
            "没有解析到有效的书源（共 {total} 条，跳过 {invalid} 条），请确认为 Legado 书源 JSON"
        ));
    }
    Ok(ParseReport {
        sources,
        total,
        invalid,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_array_sources() {
        let json = r##"[
            {
                "bookSourceName": "测试源",
                "bookSourceUrl": "https://example.com",
                "bookSourceGroup": "测试",
                "enabled": true,
                "searchUrl": "https://example.com/search?q={{key}}",
                "ruleSearch": { "bookList": ".book", "name": ".name@text", "bookUrl": "a@href" },
                "ruleToc": { "chapterList": "#list dd", "chapterName": "a@text", "chapterUrl": "a@href" },
                "ruleContent": { "content": "#content@html" }
            },
            { "bookSourceName": "", "bookSourceUrl": "https://bad.example.com" },
            { "bookSourceName": "无地址" }
        ]"##;
        let report = parse_sources(json).unwrap();
        assert_eq!(report.total, 3);
        assert_eq!(report.invalid, 2);
        assert_eq!(report.sources.len(), 1);
        let s = &report.sources[0].source;
        assert_eq!(s.name(), "测试源");
        assert_eq!(s.url(), "https://example.com");
        assert_eq!(s.group(), "测试");
        assert!(s.is_enabled());
        assert_eq!(s.search_rule().book_list(), ".book");
        assert_eq!(s.toc_rule().chapter_url(), "a@href");
        assert_eq!(s.content_rule().content(), "#content@html");
    }

    #[test]
    fn parse_single_object_and_wrapped() {
        let single = r#"{ "bookSourceName": "单条", "bookSourceUrl": "https://a.example" }"#;
        let r = parse_sources(single).unwrap();
        assert_eq!(r.sources.len(), 1);
        assert!(r.sources[0].source.is_enabled());

        let wrapped = r#"{ "bookSources": [ { "bookSourceName": "包裹", "bookSourceUrl": "https://b.example", "enabled": false } ] }"#;
        let r = parse_sources(wrapped).unwrap();
        assert_eq!(r.sources.len(), 1);
        assert!(!r.sources[0].source.is_enabled());
    }

    #[test]
    fn reject_invalid_json() {
        assert!(parse_sources("not json").is_err());
        assert!(parse_sources("").is_err());
        assert!(parse_sources("[]").is_err());
    }
}