//! 书源链路引擎：把 Legado 书源规则跑起来——搜索、书籍详情、目录、正文。

pub mod http;
pub mod js;
pub mod rule;

use crate::source::BookSource;
use rule::Content;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;
use url::Url;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchBook {
    pub name: String,
    pub author: String,
    pub book_url: String,
    pub cover_url: String,
    pub intro: String,
    pub kind: String,
    pub last_chapter: String,
    pub word_count: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BookInfo {
    pub name: String,
    pub author: String,
    pub cover_url: String,
    pub intro: String,
    pub kind: String,
    pub latest_chapter: String,
    pub toc_url: String,
    pub book_url: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TocChapter {
    pub title: String,
    pub url: String,
    pub is_volume: bool,
}

fn source_base(source: &BookSource) -> String {
    let raw = source.url();
    raw.split("##").next().unwrap_or("").trim().to_string()
}

fn dummy_url() -> Url {
    Url::parse("https://example.com/").unwrap()
}

fn first_line(s: &str) -> &str {
    s.lines().map(|l| l.trim()).find(|l| !l.is_empty()).unwrap_or("")
}

/// 规则返回的地址文本：整段就是一个地址（可能带 ",{选项}" 且跨多行）时整段保留，否则取第一行。
fn pick_url_text(s: &str) -> String {
    let t = s.trim();
    if t.starts_with("http://") || t.starts_with("https://") || t.starts_with("//") {
        if t.contains(",{") || !t.contains('\n') {
            return t.to_string();
        }
    }
    first_line(s).to_string()
}

fn clean_intro(s: &str) -> String {
    let t = rule::html_to_text(s);
    rule::clean_inline(&t.replace('\n', " "))
}

/// 单行文本字段（最新章节、字数、分类等）：去掉规则误带出来的 HTML 标签。
fn clean_field(s: &str) -> String {
    rule::clean_inline(&rule::html_to_text(s).replace('\n', " "))
}

// ---------------------------------------------------------------------------
// 请求头（header 字段，可能是 JSON 或 <js>）
// ---------------------------------------------------------------------------

fn parse_headers_text(text: &str) -> Vec<(String, String)> {
    let t = text.trim().trim_start_matches('\u{feff}').trim();
    if t.is_empty() {
        return Vec::new();
    }
    let mut v: Option<Value> = serde_json::from_str(t).ok();
    if v.is_none() {
        v = serde_json::from_str(&format!("{{{t}}}")).ok();
    }
    match v {
        Some(Value::Object(map)) => map
            .into_iter()
            .filter_map(|(k, val)| match val {
                Value::String(s) => Some((k, s)),
                Value::Number(n) => Some((k, n.to_string())),
                Value::Bool(b) => Some((k, b.to_string())),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// 解析书源的 header 字段（支持 JSON 与 `<js>` 返回对象）。
pub fn headers_of(source: &BookSource) -> Vec<(String, String)> {
    let Some(raw) = source.header() else {
        return Vec::new();
    };
    let raw = raw.trim();
    let mut text = raw.to_string();
    if raw.contains("<js>") || raw.starts_with("@js:") {
        let content = Content::text(String::new(), dummy_url());
        text = rule::eval_rule(raw, &content).unwrap_or_default();
    }
    parse_headers_text(&text)
}

// ---------------------------------------------------------------------------
// URL 选项（Legado 的 “地址,{json}” 写法：method / body / headers / charset）
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 搜索地址解析（searchUrl 支持：{{key}}/{{page}} 模板、@js:/<js>、",{选项}" 后缀）
// ---------------------------------------------------------------------------

/// 解析选项对象：优先标准 JSON；失败时用内置 JS 引擎按对象字面量解析（兼容单引号等写法）。
fn parse_options_object(suffix: &str) -> Option<Value> {
    if let Ok(v @ Value::Object(_)) = serde_json::from_str::<Value>(suffix) {
        return Some(v);
    }
    let dummy = Content::text(String::new(), dummy_url());
    let code = format!("({suffix})");
    if let Ok(json) = js::eval(&code, "", &dummy) {
        if let Ok(v @ Value::Object(_)) = serde_json::from_str::<Value>(&json) {
            return Some(v);
        }
    }
    None
}

/// 把 `地址,{选项}` 拆成地址和选项对象（也支持整段就是 `{"url": "...", ...}`）。
fn split_url_options(raw: &str) -> (String, Option<Value>) {
    let text = raw.trim();
    if text.starts_with('{') {
        if let Ok(v) = serde_json::from_str::<Value>(text) {
            if let Some(u) = v.get("url").and_then(|x| x.as_str()) {
                return (u.to_string(), Some(v));
            }
        }
    }
    let mut from = 0usize;
    while let Some(rel) = text[from..].find(",{") {
        let pos = from + rel;
        let suffix = &text[pos + 1..];
        if let Some(v) = parse_options_object(suffix) {
            return (text[..pos].to_string(), Some(v));
        }
        from = pos + 2;
    }
    (text.to_string(), None)
}

fn set_header(headers: &mut Vec<(String, String)>, key: &str, value: &str) {
    let lower = key.to_ascii_lowercase();
    if let Some(slot) = headers
        .iter_mut()
        .find(|(k, _)| k.to_ascii_lowercase() == lower)
    {
        slot.1 = value.to_string();
    } else {
        headers.push((key.to_string(), value.to_string()));
    }
}

fn has_header(headers: &[(String, String)], name: &str) -> bool {
    headers.iter().any(|(k, _)| k.eq_ignore_ascii_case(name))
}

/// body 选项可以是字符串，也可以直接是 JSON 对象（Legado 会把它序列化为 JSON 提交）。
fn body_value_to_string(v: &Value) -> (String, bool) {
    match v {
        Value::String(s) => (s.clone(), false),
        other => (serde_json::to_string(other).unwrap_or_default(), true),
    }
}

/// 把 `{method, body, headers, charset}` 选项应用到请求参数上。
fn apply_url_options(opts: &mut http::RequestOptions, opt: Option<Value>) {
    let Some(Value::Object(map)) = opt else {
        return;
    };
    if let Some(cs) = map.get("charset").and_then(|v| v.as_str()) {
        opts.charset = Some(cs.to_string());
    }
    if let Some(Value::Object(hs)) = map.get("headers") {
        for (k, v) in hs {
            if let Some(s) = v.as_str() {
                set_header(&mut opts.headers, k, s);
            }
        }
    }
    let method = map
        .get("method")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_uppercase();
    let mut json_body = false;
    if let Some(b) = map.get("body") {
        let (body, is_json) = body_value_to_string(b);
        if !body.trim().is_empty() {
            opts.body = Some(body);
            json_body = is_json;
            opts.method = if method == "GET" {
                reqwest::Method::GET
            } else {
                reqwest::Method::POST
            };
        }
    }
    if method == "POST" {
        opts.method = reqwest::Method::POST;
    }
    if json_body && !has_header(&opts.headers, "content-type") {
        set_header(
            &mut opts.headers,
            "Content-Type",
            "application/json; charset=utf-8",
        );
    }
}

/// 根据书源与（可能带选项的）地址构造请求：书籍详情、目录页、正文页等通用场景。
pub fn build_request_options(
    source: &BookSource,
    raw: &str,
) -> Result<http::RequestOptions, String> {
    let base = source_base(source);
    let (url_part, opt) = split_url_options(raw);
    let url_part = url_part.trim();
    if url_part.is_empty() {
        return Err("地址为空".to_string());
    }
    let resolved = rule::resolve_url(&base, url_part);
    let final_url = sanitize_url(&resolved).ok_or_else(|| format!("无法解析地址：{url_part}"))?;
    let mut opts = http::RequestOptions::get(final_url);
    opts.headers = headers_of(source);
    apply_url_options(&mut opts, opt);
    Ok(opts)
}

fn render_templates_with_key(
    input: &str,
    keyword: &str,
    page: u32,
    charset: Option<&str>,
    encode_key: bool,
) -> String {
    let content = Content::text(String::new(), dummy_url());
    let mut out = String::new();
    let mut rest = input;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("}}") {
            Some(end) => {
                let expr = after[..end].trim();
                let val = if expr == "key" {
                    if encode_key {
                        http::percent_encode(keyword, charset)
                    } else {
                        keyword.to_string()
                    }
                } else if expr == "page" {
                    page.to_string()
                } else if expr.starts_with('$')
                    || expr.starts_with("@json:")
                    || expr.starts_with("@css:")
                {
                    rule::eval_rule(expr, &content).unwrap_or_default()
                } else {
                    match js::eval_expr(expr, &content) {
                        Ok(s) => s,
                        Err(_) => rule::eval_rule(expr, &content).unwrap_or_default(),
                    }
                };
                out.push_str(&val);
                rest = &after[end + 2..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

fn sanitize_url(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(u) = Url::parse(raw) {
        return Some(u.to_string());
    }
    let mut out = String::with_capacity(raw.len() * 2);
    for b in raw.as_bytes() {
        match b {
            b' ' => out.push_str("%20"),
            0x21..=0x7e => out.push(*b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    Url::parse(&out).ok().map(|u| u.to_string())
}

/// 解析并渲染 searchUrl，得到最终的请求参数。
pub fn build_search_options(
    source: &BookSource,
    raw: &str,
    keyword: &str,
    page: u32,
) -> Result<http::RequestOptions, String> {
    let base = source_base(source);
    // 1. 先拆出 ",{选项}" 后缀
    let (mut url_part, mut option) = split_url_options(raw);

    // 2. 渲染地址：@js:/<js> 整段求值；否则渲染 {{key}} / {{page}} 等模板
    if url_part.contains("@js:") || url_part.contains("<js>") {
        let content = Content::text(String::new(), dummy_url());
        let rendered = rule::eval_rule(&url_part, &content)?;
        let rendered = rendered
            .trim()
            .trim_matches('\'')
            .trim_matches('"')
            .to_string();
        // JS 返回的地址里也可能带 ",{选项}"（如 青羽阅读）
        let (u2, opt2) = split_url_options(&rendered);
        url_part = u2.trim().to_string();
        if let Some(o2) = opt2 {
            let merge = matches!(option, Some(Value::Object(_))) && o2.is_object();
            if merge {
                if let (Some(Value::Object(existing)), Value::Object(extra)) = (option.as_mut(), o2) {
                    for (k, v) in extra {
                        existing.entry(k).or_insert(v);
                    }
                }
            } else {
                option = Some(o2);
            }
        }
    } else if url_part.contains("{{") {
        let cs = option
            .as_ref()
            .and_then(|o| o.get("charset"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        url_part = render_templates_with_key(&url_part, keyword, page, cs.as_deref(), true);
    }
    if url_part.trim().is_empty() {
        return Err("书源 searchUrl 为空".to_string());
    }
    let resolved = rule::resolve_url(&base, url_part.trim());
    let final_url =
        sanitize_url(&resolved).ok_or_else(|| format!("无法解析搜索地址：{}", url_part.trim()))?;

    // 3. 组装请求参数；body 里的 {{key}}/{{page}} 模板按 charset 编码
    let charset = option
        .as_ref()
        .and_then(|o| o.get("charset"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    if let Some(Value::Object(ref mut map)) = option {
        if let Some(Value::String(b)) = map.get("body").cloned() {
            let rendered_body =
                render_templates_with_key(&b, keyword, page, charset.as_deref(), true);
            map.insert("body".to_string(), Value::String(rendered_body));
        }
    }
    let mut opts = http::RequestOptions::get(final_url);
    opts.headers = headers_of(source);
    apply_url_options(&mut opts, option);
    Ok(opts)
}

// ---------------------------------------------------------------------------
// 搜索结果
// ---------------------------------------------------------------------------

pub fn search(source: &BookSource, keyword: &str) -> Result<Vec<SearchBook>, String> {
    js::begin_session();
    let base = source_base(source);
    js::set_context(Some(keyword), 1, &base);
    let search_url = source
        .search_url()
        .ok_or_else(|| "该书源没有配置搜索地址（searchUrl）".to_string())?;
    let mut opts = build_search_options(source, &search_url, keyword, 1)?;
    opts.timeout_secs = Some(14);
    let fetched = http::fetch(&opts)?;
    js::set_context(Some(keyword), 1, fetched.url.as_str());
    let content = Content::from_body(&fetched.body, fetched.url.clone());
    let sr = source.search_rule();
    if sr.book_list().is_empty() {
        return Err("该书源没有配置搜索列表规则（ruleSearch.bookList）".into());
    }
    let items = rule::eval_items(sr.book_list(), &content)?;
    let mut books: Vec<SearchBook> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for item in &items {
        let name = rule::clean_inline(&rule::eval_string(sr.name(), item));
        if name.is_empty() {
            continue;
        }
        let book_url_raw = rule::eval_string(sr.book_url(), item);
        let book_url = rule::resolve_url(fetched.url.as_str(), &pick_url_text(&book_url_raw));
        if book_url.is_empty() {
            continue;
        }
        let author = rule::clean_inline(&rule::eval_string(sr.author(), item));
        let cover_raw = rule::eval_string(sr.cover_url(), item);
        let cover_url = rule::resolve_url(fetched.url.as_str(), &pick_url_text(&cover_raw));
        let intro = clean_intro(&rule::eval_string(sr.intro(), item));
        let kind = rule::clean_inline(
            &clean_field(&rule::eval_string(sr.kind(), item)).replace(['\n', ','], "、"),
        );
        let last_chapter = clean_field(&rule::eval_string(sr.last_chapter(), item));
        let word_count = clean_field(&rule::eval_string(sr.word_count(), item));
        if !seen.insert(format!("{book_url}|{name}")) {
            continue;
        }
        books.push(SearchBook {
            name,
            author,
            book_url,
            cover_url,
            intro,
            kind,
            last_chapter,
            word_count,
        });
    }
    Ok(books)
}

// ---------------------------------------------------------------------------
// 书籍详情
// ---------------------------------------------------------------------------

pub fn book_info(source: &BookSource, book_url: &str) -> Result<BookInfo, String> {
    js::begin_session();
    let base = source_base(source);
    let original_book_url = book_url.trim().to_string();
    js::set_context(None, 1, &base);
    let opts = build_request_options(source, &original_book_url)?;
    let fetched = http::fetch(&opts)?;
    js::set_context(None, 1, fetched.url.as_str());
    let mut content = Content::from_body(&fetched.body, fetched.url.clone());
    let r = source.book_info_rule();
    if !r.init().is_empty() {
        let init = r.init();
        // init 是“定位子内容”的规则（如 $.data.bookInfo / .book-info）时，后续规则以子内容为上下文
        if let Some(sub) = rule::select_content(init, &content) {
            content = sub;
        } else {
            let _ = rule::eval_string(init, &content);
        }
    }
    let name = rule::clean_inline(&rule::eval_string(r.name(), &content));
    let author = rule::clean_inline(&rule::eval_string(r.author(), &content));
    let cover_raw = rule::eval_string(r.cover_url(), &content);
    let cover_url = rule::resolve_url(fetched.url.as_str(), &pick_url_text(&cover_raw));
    let intro = clean_intro(&rule::eval_string(r.intro(), &content));
    let kind = rule::clean_inline(&clean_field(&rule::eval_string(r.kind(), &content)).replace(['\n', ','], "、"));
    let latest_chapter = clean_field(&rule::eval_string(r.last_chapter(), &content));
    let toc_raw = rule::eval_string(r.toc_url(), &content);
    let mut toc_url = rule::resolve_url(fetched.url.as_str(), &pick_url_text(&toc_raw));
    if toc_url.is_empty() {
        toc_url = fetched.url.to_string();
    }
    Ok(BookInfo {
        name,
        author,
        cover_url,
        intro,
        kind,
        latest_chapter,
        toc_url,
        book_url: original_book_url,
    })
}

// ---------------------------------------------------------------------------
// 目录
// ---------------------------------------------------------------------------

fn pick_next_url(text: &str, base: &str, visited: &HashSet<String>) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let mut candidates: Vec<String> = Vec::new();
    let push_array = |s: &str, out: &mut Vec<String>| {
        if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(s.trim()) {
            for v in arr {
                if let Some(u) = v.as_str() {
                    out.push(u.to_string());
                }
            }
        }
    };
    if text.starts_with('[') {
        push_array(text, &mut candidates);
    }
    if candidates.is_empty() {
        for line in text.lines() {
            let s = line.trim().trim_matches(|c| c == '\'' || c == '"').trim();
            if s.is_empty() {
                continue;
            }
            if s.starts_with('[') {
                push_array(s, &mut candidates);
            } else if s.starts_with("http://") || s.starts_with("https://") {
                // 整行保留（可能带 ",{选项}" 后缀，里面含有逗号）
                candidates.push(s.to_string());
            } else {
                for part in s.split(',') {
                    let p = part.trim().trim_matches(|c| c == '\'' || c == '"').trim();
                    if !p.is_empty() {
                        candidates.push(p.to_string());
                    }
                }
            }
        }
    }
    for cand in candidates {
        let url = rule::resolve_url(base, &cand);
        if url.starts_with("http://") || url.starts_with("https://") {
            if !visited.contains(&url) {
                return Some(url);
            }
        }
    }
    None
}

pub fn toc(source: &BookSource, toc_url: &str) -> Result<Vec<TocChapter>, String> {
    js::begin_session();
    let base = source_base(source);
    js::set_context(None, 1, &base);
    let r = source.toc_rule();
    if r.chapter_list().is_empty() {
        return Err("该书源没有配置目录规则（ruleToc.chapterList）".into());
    }
    let mut chapters: Vec<TocChapter> = Vec::new();
    let mut visited: HashSet<String> = HashSet::new();
    let mut next_url = rule::resolve_url(&base, toc_url);
    let mut page_no = 0u32;
    while page_no < 30 && !next_url.is_empty() && visited.insert(next_url.clone()) {
        page_no += 1;
        js::set_context(None, page_no, &next_url);
        let opts = build_request_options(source, &next_url)?;
        let fetched = http::fetch(&opts)?;
        js::set_context(None, page_no, fetched.url.as_str());
        let content = Content::from_body(&fetched.body, fetched.url.clone());
        let items = rule::eval_items(r.chapter_list(), &content)?;
        let before = chapters.len();
        for item in &items {
            let title = rule::clean_inline(&rule::eval_string(r.chapter_name(), item));
            if title.is_empty() {
                continue;
            }
            let href_raw = rule::eval_string(r.chapter_url(), item);
            let href = rule::resolve_url(fetched.url.as_str(), &pick_url_text(&href_raw));
            if href.is_empty() {
                continue;
            }
            let is_volume = if r.is_volume().is_empty() {
                false
            } else {
                let v = rule::eval_string(r.is_volume(), item);
                let v = v.trim().to_ascii_lowercase();
                v == "true" || v == "1"
            };
            chapters.push(TocChapter {
                title,
                url: href,
                is_volume,
            });
        }
        if chapters.len() == before && page_no == 1 {
            break;
        }
        if r.next_toc_url().is_empty() {
            break;
        }
        // 部分书源的下一页脚本依赖 java.get('page') / java.get('url')
        js::put_session("page", &chapters.len().to_string());
        js::put_session("url", fetched.url.as_str());
        let next_raw = rule::eval_string(r.next_toc_url(), &content);
        next_url = pick_next_url(&next_raw, fetched.url.as_str(), &visited).unwrap_or_default();
    }
    let mut seen: HashSet<String> = HashSet::new();
    chapters.retain(|c| seen.insert(c.url.clone()));
    if chapters.is_empty() {
        return Err("目录为空（书源目录规则可能已失效）".into());
    }
    Ok(chapters)
}

// ---------------------------------------------------------------------------
// 正文
// ---------------------------------------------------------------------------

fn apply_replace_regex(rules: &str, text: &str, url: &str) -> String {
    let rules = rules.trim();
    if rules.is_empty() {
        return text.to_string();
    }
    if rules.contains("<js>") || rules.starts_with("@js:") {
        let content = Content::text(text.to_string(), Url::parse(url).unwrap_or_else(|_| dummy_url()));
        if let Ok(out) = rule::eval_rule(rules, &content) {
            if !out.trim().is_empty() {
                return out;
            }
        }
        return text.to_string();
    }
    let mut out = text.to_string();
    for line in rules.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let (pattern, repl): (&str, &str) = if let Some(rest) = t.strip_prefix("##") {
            match rest.find("##") {
                Some(j) => {
                    let pattern = &rest[..j];
                    let after = &rest[j + 2..];
                    (pattern, after.split("##").next().unwrap_or(""))
                }
                None => (rest, ""),
            }
        } else if let Some(j) = t.find("##") {
            (&t[..j], t[j + 2..].split("##").next().unwrap_or(""))
        } else {
            (t, "")
        };
        if pattern.is_empty() {
            continue;
        }
        if let Ok(re) = regex::Regex::new(pattern) {
            out = re.replace_all(&out, repl).into_owned();
        }
    }
    out
}

pub fn chapter_content(source: &BookSource, chapter_url: &str) -> Result<String, String> {
    js::begin_session();
    let base = source_base(source);
    js::set_context(None, 1, &base);
    let r = source.content_rule();
    if r.content().is_empty() {
        return Err("该书源没有配置正文规则（ruleContent.content）".into());
    }
    let mut visited: HashSet<String> = HashSet::new();
    let mut next_url = rule::resolve_url(&base, chapter_url);
    let mut parts: Vec<String> = Vec::new();
    let mut page_no = 0u32;
    while page_no < 5 && !next_url.is_empty() && visited.insert(next_url.clone()) {
        page_no += 1;
        js::set_context(None, page_no, &next_url);
        let opts = build_request_options(source, &next_url)?;
        let fetched = http::fetch(&opts)?;
        js::set_context(None, page_no, fetched.url.as_str());
        let content = Content::from_body(&fetched.body, fetched.url.clone());
        let part = rule::eval_string(r.content(), &content);
        if !part.trim().is_empty() {
            parts.push(part);
        }
        if r.next_content_url().is_empty() {
            break;
        }
        let next_raw = rule::eval_string(r.next_content_url(), &content);
        next_url = pick_next_url(&next_raw, fetched.url.as_str(), &visited).unwrap_or_default();
    }
    let mut text = rule::html_to_text(&parts.join("\n"));
    if !r.replace_regex().is_empty() {
        text = apply_replace_regex(r.replace_regex(), &text, chapter_url);
    }
    let text = rule::normalize_lines(&text);
    if text.is_empty() {
        return Err("正文为空（书源规则可能已失效，或该章节需要登录）".into());
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn header_parsing() {
        let hs = parse_headers_text(r#"{"User-Agent":"UA1","Referer":"https://a.com"}"#);
        assert_eq!(hs.len(), 2);
        assert!(hs
            .iter()
            .any(|(k, v)| k == "User-Agent" && v == "UA1"));
        assert!(hs
            .iter()
            .any(|(k, v)| k == "Referer" && v == "https://a.com"));
        let hs = parse_headers_text(r#""User-Agent": "UA2""#);
        assert_eq!(hs.len(), 1);
        assert_eq!(hs[0].0, "User-Agent");
    }

    #[test]
    fn search_url_templates_and_options() {
        let src = BookSource {
            book_source_name: "测试".into(),
            book_source_url: "https://example.com##备注".into(),
            ..Default::default()
        };
        let opts = build_search_options(&src, "https://example.com/s?q={{key}}&p={{page}}", "斗罗", 2).unwrap();
        assert_eq!(opts.url, "https://example.com/s?q=%E6%96%97%E7%BD%97&p=2");
        assert_eq!(opts.method, reqwest::Method::GET);

        let opts = build_search_options(
            &src,
            "/search.php,{\n \"method\": \"POST\",\n \"body\": \"keyword={{key}}&page={{page}}\"\n}",
            "斗罗",
            1,
        )
        .unwrap();
        assert_eq!(opts.url, "https://example.com/search.php");
        assert_eq!(opts.method, reqwest::Method::POST);
        assert_eq!(opts.body.as_deref(), Some("keyword=%E6%96%97%E7%BD%97&page=1"));

        let opts = build_search_options(
            &src,
            "/search.php,{\"charset\":\"gbk\",\"method\":\"POST\",\"body\":\"keyboard={{key}}\"}",
            "斗罗",
            1,
        )
        .unwrap();
        assert_eq!(opts.body.as_deref(), Some("keyboard=%B6%B7%C2%DE"));
        assert_eq!(opts.charset.as_deref(), Some("gbk"));
    }

    fn serve_once(status: &'static str, body: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf);
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.as_bytes().len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        format!("http://{addr}")
    }

    #[test]
    fn end_to_end_with_local_server() {
        let base = serve_once(
            "200 OK",
            r#"<html><body>
              <div class="result">
                <a href="/book/1" title="斗罗大陆">斗罗大陆</a>
                <span class="author">唐家三少</span>
              </div>
              <div class="result">
                <a href="/book/2" title="斗破苍穹">斗破苍穹</a>
                <span class="author">天蚕土豆</span>
              </div>
            </body></html>"#,
        );
        let json = format!(
            r##"{{
              "bookSourceName": "本地测试源",
              "bookSourceUrl": "{base}",
              "searchUrl": "{base}/search?q={{{{key}}}}",
              "ruleSearch": {{
                "bookList": ".result",
                "name": "a@title",
                "author": ".author@text",
                "bookUrl": "a@href"
              }},
              "ruleBookInfo": {{
                "name": "h1@text",
                "author": ".info .author@text",
                "intro": "#intro@text",
                "tocUrl": "a.toc@href"
              }},
              "ruleToc": {{
                "chapterList": "#list dd",
                "chapterName": "a@text",
                "chapterUrl": "a@href"
              }},
              "ruleContent": {{ "content": "#content@html" }}
            }}"##
        );
        let src: BookSource = serde_json::from_str(&json).unwrap();
        let books = search(&src, "斗罗").unwrap();
        assert_eq!(books.len(), 2);
        assert_eq!(books[0].name, "斗罗大陆");
        assert_eq!(books[0].author, "唐家三少");
        assert_eq!(books[0].book_url, format!("{base}/book/1"));
        let _ = &src.rule_book_info;
    }

    /// 真实书源联网冒烟测试（默认忽略）：读取桌面上的 662.json，抽查若干启用书源的搜索、
    /// 详情、目录、正文链路。运行：cargo test --lib -- --ignored live_probe_662 --nocapture
    #[test]
    #[ignore]
    fn live_probe_662() {
        let path = std::env::var("READKING_SOURCES_JSON")
            .unwrap_or_else(|_| r"C:\Users\16515\Desktop\阅读\662.json".to_string());
        let Ok(text) = std::fs::read_to_string(&path) else {
            println!("skip: 找不到 {path}");
            return;
        };
        let report = crate::source::parse_sources(&text).unwrap();
        println!("解析书源: {} 条，无效 {} 条", report.sources.len(), report.invalid);
        let enabled: Vec<&crate::source::ParsedSource> = report
            .sources
            .iter()
            .filter(|s| s.source.is_enabled() && s.source.source_type() == 0)
            .collect();

        // 抽样：JSON 规则 / 模板 / JS 搜索各取几条
        let mut picks: Vec<&crate::source::ParsedSource> = Vec::new();
        let mut pick = |pred: &dyn Fn(&BookSource) -> bool, limit: usize| {
            let mut n = 0;
            for s in &enabled {
                if picks.len() >= 14 {
                    break;
                }
                if pred(&s.source) && !picks.iter().any(|p| p.source.url() == s.source.url()) {
                    picks.push(s);
                    n += 1;
                    if n >= limit {
                        break;
                    }
                }
            }
        };
        pick(&|s| s.search_url().map(|u| u.contains("@js:")).unwrap_or(false), 3);
        pick(&|s| s.search_rule().book_list().starts_with('$'), 4);
        pick(&|s| s.search_url().map(|u| u.contains("{{key}}") && u.contains(",{")).unwrap_or(false), 3);
        pick(&|s| s.search_url().map(|u| u.contains("{{key}}")).unwrap_or(false), 4);

        let keyword = "斗罗大陆";
        let mut ok_sources = 0usize;
        for s in &picks {
            let src = &s.source;
            let t0 = std::time::Instant::now();
            match search(src, keyword) {
                Ok(books) if !books.is_empty() => {
                    ok_sources += 1;
                    let b = &books[0];
                    println!(
                        "[搜索OK] {} | {} 条 | {:.1}s | 首条: {} / {} / {}",
                        src.name(),
                        books.len(),
                        t0.elapsed().as_secs_f32(),
                        b.name,
                        b.author,
                        b.book_url
                    );
                    if ok_sources <= 3 {
                        sample_full_chain(src, &b.book_url);
                    }
                }
                Ok(_) => println!("[搜索空] {} | {:.1}s", src.name(), t0.elapsed().as_secs_f32()),
                Err(e) => println!("[搜索失败] {} | {} | {}", src.name(), e.lines().next().unwrap_or(""), s.source.search_rule().book_list().lines().next().unwrap_or("")),
            }
        }
        println!("搜索成功书源: {ok_sources}/{}", picks.len());
    }

    /// 广度冒烟：等距抽样若干书源并发搜索，统计成功率和失败原因分布。
    #[test]
    #[ignore]
    fn live_probe_broad() {
        let path = std::env::var("READKING_SOURCES_JSON")
            .unwrap_or_else(|_| r"C:\Users\16515\Desktop\阅读\662.json".to_string());
        let Ok(text) = std::fs::read_to_string(&path) else {
            println!("skip: 找不到 {path}");
            return;
        };
        let report = crate::source::parse_sources(&text).unwrap();
        let enabled: Vec<BookSource> = report
            .sources
            .iter()
            .filter(|s| s.source.is_enabled() && s.source.source_type() == 0)
            .map(|s| s.source.clone())
            .collect();
        let n: usize = std::env::var("READKING_PROBE_N")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(36);
        let total = enabled.len();
        let picks: Vec<(usize, BookSource)> = (0..n)
            .filter_map(|i| {
                let idx = i * total / n;
                enabled.get(idx).cloned().map(|s| (idx, s))
            })
            .collect();
        let results: std::sync::Mutex<Vec<(usize, String, Result<usize, String>)>> =
            std::sync::Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for (idx, src) in &picks {
                let results = &results;
                scope.spawn(move || {
                    let r = search(src, "斗罗大陆")
                        .map(|b| b.len())
                        .map_err(|e| e.lines().next().unwrap_or("").chars().take(90).collect::<String>());
                    results.lock().unwrap().push((*idx, src.name(), r));
                });
            }
        });
        let mut list = results.into_inner().unwrap();
        list.sort_by_key(|x| x.0);
        let mut ok = 0;
        let mut empty = 0;
        let mut connect = 0;
        let mut http = 0;
        let mut js = 0;
        let mut other = 0;
        for (_, name, r) in &list {
            match r {
                Ok(n) if *n > 0 => {
                    ok += 1;
                    println!("[OK {n:>3}] {name}");
                }
                Ok(_) => {
                    empty += 1;
                    println!("[空     ] {name}");
                }
                Err(e) => {
                    if e.contains("无法连接网站") || e.contains("超时") {
                        connect += 1;
                        println!("[连接   ] {name} | {e}");
                    } else if e.contains("HTTP") {
                        http += 1;
                        println!("[HTTP   ] {name} | {e}");
                    } else if e.contains("JS") || e.contains("XPath") {
                        js += 1;
                        println!("[JS/XP  ] {name} | {e}");
                    } else {
                        other += 1;
                        println!("[其他   ] {name} | {e}");
                    }
                }
            }
        }
        println!(
            "共 {} 个：成功(有结果) {ok}，空结果 {empty}，连接失败 {connect}，HTTP错误 {http}，JS/XPath {js}，其他 {other}",
            list.len()
        );
    }

    /// XPath 书源联网冒烟（默认忽略）：挑出含 `//` / `@xpath:` 规则的文本源，验证搜索、详情、目录。
    /// 运行：cargo test --lib -- --ignored live_probe_xpath --nocapture
    #[test]
    #[ignore]
    fn live_probe_xpath() {
        let path = std::env::var("READKING_SOURCES_JSON")
            .unwrap_or_else(|_| r"C:\Users\16515\Desktop\阅读\662.json".to_string());
        let Ok(text) = std::fs::read_to_string(&path) else {
            println!("skip: 找不到 {path}");
            return;
        };
        let report = crate::source::parse_sources(&text).unwrap();
        let uses_xpath = |s: &BookSource| {
            let joined = format!(
                "{}\n{}\n{}\n{}\n{}",
                s.search_rule().book_list(),
                s.book_info_rule().name(),
                s.book_info_rule().author(),
                s.book_info_rule().intro(),
                s.toc_rule().chapter_list()
            );
            joined.contains("//") || joined.contains("@xpath:")
        };
        let mut picks: Vec<&BookSource> = Vec::new();
        for s in report.sources.iter().map(|p| &p.source) {
            if !s.is_enabled() || s.source_type() != 0 || !uses_xpath(s) {
                continue;
            }
            if picks.iter().any(|p| p.url() == s.url() || p.name() == s.name()) {
                continue;
            }
            picks.push(s);
            if picks.len() >= 10 {
                break;
            }
        }
        println!("含 XPath 规则的抽样书源: {} 个", picks.len());
        let keyword = "斗罗大陆";
        let mut ok_info = 0usize;
        let mut ok_toc = 0usize;
        for src in &picks {
            let searched = match search(src, keyword) {
                Ok(books) if !books.is_empty() => books[0].book_url.clone(),
                Ok(_) => {
                    println!("[搜索空] {}", src.name());
                    continue;
                }
                Err(e) => {
                    println!("[搜索失败] {} | {}", src.name(), e.lines().next().unwrap_or(""));
                    continue;
                }
            };
            match book_info(src, &searched) {
                Ok(info) => {
                    ok_info += 1;
                    println!("[详情OK] {} | {} / {}", src.name(), info.name, info.author);
                    match toc(src, &info.toc_url) {
                        Ok(chapters) if !chapters.is_empty() => {
                            ok_toc += 1;
                            println!("  [目录OK] {} 章 | 首章: {}", chapters.len(), chapters[0].title);
                        }
                        Ok(_) => println!("  [目录空] {}", src.name()),
                        Err(e) => println!("  [目录失败] {} | {}", src.name(), e.lines().next().unwrap_or("")),
                    }
                }
                Err(e) => println!("[详情失败] {} | {}", src.name(), e.lines().next().unwrap_or("")),
            }
        }
        println!("XPath 冒烟：搜索有结果 {} / 详情成功 {ok_info} / 目录成功 {ok_toc}", picks.len());
    }

    fn sample_full_chain(src: &BookSource, book_url: &str) {
        match book_info(src, book_url) {
            Ok(info) => {
                println!("  [详情OK] {} / {} / 目录: {}", info.name, info.author, info.toc_url);
                match toc(src, &info.toc_url) {
                    Ok(chapters) => {
                        println!("  [目录OK] {} 章 | 首章: {} -> {}", chapters.len(), chapters[0].title, chapters[0].url);
                        let ch = chapters.iter().find(|c| !c.is_volume).unwrap();
                        match chapter_content(src, &ch.url) {
                            Ok(text) => {
                                let preview: String = text.chars().take(80).collect();
                                println!("  [正文OK] {} 字 | {}", text.chars().count(), preview.replace('\n', " "));
                            }
                            Err(e) => println!("  [正文失败] {e}"),
                        }
                    }
                    Err(e) => println!("  [目录失败] {e}"),
                }
            }
            Err(e) => println!("  [详情失败] {e}"),
        }
    }
}