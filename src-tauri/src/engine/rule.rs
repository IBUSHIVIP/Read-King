//! Legado 书源规则解析引擎。
//!
//! 支持 Legado 书源里最常见的几类规则写法（直接兼容现有书源，不需要改写）：
//! - 默认规则（Jsoup 风格）：`tag.li.1@text`、`.bookbox`、`#list dd@a@href`、`a.0@href`、`text.下一页@href` 等
//! - CSS 选择器：`@css:...`
//! - JSONPath：`$.data.BookList`、`$.data[:12]||$.data.BookList`、`$.a[?(@.x==1)].b`、`.bookList[*]`
//! - 正则替换：`规则##正则##替换`（末尾 `##` 可省略，没有替换内容表示删除匹配）
//! - 逻辑组合：`&&`（同时满足并换行拼接）、`||`（取第一个非空）、`%%`（交叉合并）
//! - 模板：`{{...}}`（里面可以是 JSONPath 规则或 JS 表达式，如 `{{page}}`、`{{$.name}}`）
//! - JS 脚本：`@js:代码`、`<js>代码</js>`（可调用 `java.*` 兼容函数，见 js.rs）

use super::js;
use ego_tree::NodeId;
use regex::Regex;
use scraper::node::Node;
use scraper::{ElementRef, Html, Selector};
use serde_json::Value;
use std::rc::Rc;
use url::Url;

/// 规则求值面对的“内容”：HTML 文档（整页或某个节点）、JSON、纯文本。
#[derive(Clone)]
pub enum Content {
    Html(Rc<Html>, Option<NodeId>, Url),
    Json(Rc<Value>, Url),
    Text(String, Url),
}

impl Content {
    /// 根据响应体自动判断 JSON / HTML。
    pub fn from_body(body: &str, url: Url) -> Content {
        let t = body.trim_start_matches('\u{feff}').trim_start();
        if (t.starts_with('{') || t.starts_with('[')) && serde_json::from_str::<Value>(t).is_ok() {
            let v: Value = serde_json::from_str(t).unwrap();
            return Content::Json(Rc::new(v), url);
        }
        Content::Html(Rc::new(Html::parse_document(body)), None, url)
    }

    pub fn from_html(body: &str, url: Url) -> Content {
        Content::Html(Rc::new(Html::parse_document(body)), None, url)
    }

    pub fn from_json(v: Value, url: Url) -> Content {
        Content::Json(Rc::new(v), url)
    }

    pub fn text(s: impl Into<String>, url: Url) -> Self {
        Content::Text(s.into(), url)
    }

    pub fn url(&self) -> &Url {
        match self {
            Content::Html(_, _, u) => u,
            Content::Json(_, u) => u,
            Content::Text(_, u) => u,
        }
    }

    /// 取内容的原始文本：HTML 取外层 HTML，JSON 序列化，文本原样。
    pub fn raw_string(&self) -> String {
        match self {
            Content::Html(html, root, _) => match root {
                Some(id) => node_outer_html(html, *id),
                None => html.html(),
            },
            Content::Json(v, _) => serde_json::to_string(v.as_ref()).unwrap_or_default(),
            Content::Text(s, _) => s.clone(),
        }
    }

    }

fn node_outer_html(html: &Html, id: NodeId) -> String {
    html.tree
        .get(id)
        .and_then(ElementRef::wrap)
        .map(|el| el.html())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// 对外入口
// ---------------------------------------------------------------------------

/// 把规则求值为字符串（失败返回空串）。
pub fn eval_string(rule: &str, content: &Content) -> String {
    eval_rule(rule, content).unwrap_or_default()
}

/// 把列表类规则（bookList / chapterList）求值为一组条目。
pub fn eval_items(rule: &str, content: &Content) -> Result<Vec<Content>, String> {
    let rule = rule.trim();
    let rule = rule.strip_prefix('+').map(str::trim_start).unwrap_or(rule);
    if rule.is_empty() {
        return Ok(Vec::new());
    }
    if find_js_marker(rule).is_some() || rule.contains("{{") {
        let s = eval_rule(rule, content)?;
        return Ok(if s.trim().is_empty() {
            Vec::new()
        } else {
            vec![Content::Text(s, content.url().clone())]
        });
    }
    let or_parts = split_outside(rule, "||");
    if or_parts.len() > 1 {
        for p in or_parts {
            if let Ok(v) = eval_items(p.trim(), content) {
                if !v.is_empty() {
                    return Ok(v);
                }
            }
        }
        return Ok(Vec::new());
    }
    let (core, _) = split_regex(rule);
    let core = core.trim();
    if core.is_empty() {
        return Ok(Vec::new());
    }
    if is_xpath_rule(core) {
        return Ok(xpath_items(core, content));
    }
    if let Some(path) = core.strip_prefix("@json:") {
        return json_items(path, content);
    }
    let core = core.strip_prefix("@css:").unwrap_or(core);
    match content {
        Content::Json(_, _) => json_items(core, content),
        Content::Html(html, root, url) => {
            let (nodes, attr) = html_select_nodes(core, html, *root)?;
            if attr.is_some() {
                let s = extract_nodes(html, &nodes, attr.as_deref());
                return Ok(if s.is_empty() {
                    Vec::new()
                } else {
                    vec![Content::Text(s, url.clone())]
                });
            }
            Ok(nodes
                .into_iter()
                .map(|id| Content::Html(html.clone(), Some(id), url.clone()))
                .collect())
        }
        Content::Text(s, url) => {
            if s.trim().is_empty() {
                Ok(Vec::new())
            } else {
                Ok(vec![Content::Text(s.clone(), url.clone())])
            }
        }
    }
}

/// 把 `ruleBookInfo.init` 这类“定位子内容”的规则求值为一个新的内容上下文。
/// 只处理 JSONPath 选择和 HTML 选择器；其余规则返回 `None`（调用方按普通规则执行，保留副作用）。
pub fn select_content(rule: &str, content: &Content) -> Option<Content> {
    let rule = rule.trim();
    if rule.is_empty() {
        return None;
    }
    if is_xpath_rule(rule) {
        if let Content::Html(html, root, url) = content {
            let items = eval_xpath_items(rule, html, *root);
            if let Some(XItem::Node(id)) = items
                .into_iter()
                .find(|it| matches!(it, XItem::Node(_)))
            {
                return Some(Content::Html(html.clone(), Some(id), url.clone()));
            }
        }
        return None;
    }
    if find_js_marker(rule).is_some()
        || rule.contains("{{")
        || rule.contains("##")
        || rule.contains("&&")
        || rule.contains("||")
        || rule.contains("%%")
    {
        return None;
    }
    match content {
        Content::Json(v, url) => {
            let path = rule.strip_prefix("@json:").unwrap_or(rule);
            if !(path.starts_with('$') || path.starts_with('.') || path.starts_with('[')) {
                return None;
            }
            let first = select_json(path, v).into_iter().next()?;
            Some(Content::Json(Rc::new(first.clone()), url.clone()))
        }
        Content::Html(html, root, url) => {
            let selector = rule.strip_prefix("@css:").unwrap_or(rule);
            let selector = selector.strip_prefix('@').unwrap_or(selector).trim();
            if selector.is_empty() {
                return None;
            }
            let (nodes, attr) = html_select_nodes(selector, html, *root).ok()?;
            if attr.is_some() {
                return None;
            }
            let first = nodes.into_iter().next()?;
            Some(Content::Html(html.clone(), Some(first), url.clone()))
        }
        Content::Text(_, _) => None,
    }
}

/// 规则总入口（处理 `@js:` / `<js>`、模板、正则、组合、选择器）。
pub fn eval_rule(rule: &str, content: &Content) -> Result<String, String> {
    let rule = rule.trim_start();
    // Legado 里以 `+` 开头的规则表示“追加”，这里等价于普通规则
    let rule = rule.strip_prefix('+').map(str::trim_start).unwrap_or(rule);
    if rule.trim().is_empty() {
        return Ok(String::new());
    }
    if let Some((pos, kind)) = find_js_marker(rule) {
        return eval_js_rule(rule, pos, kind, content);
    }
    eval_pipeline(rule, content)
}

// ---------------------------------------------------------------------------
// JS 规则
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum JsKind {
    /// `@js:` 前缀
    At,
    /// `<js>...</js>` 标签
    Block,
}

fn find_js_marker(rule: &str) -> Option<(usize, JsKind)> {
    let at = rule.find("@js:").map(|p| (p, JsKind::At));
    let block = rule.find("<js>").map(|p| (p, JsKind::Block));
    match (at, block) {
        (Some(a), Some(b)) => Some(if a.0 <= b.0 { a } else { b }),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

fn eval_js_rule(rule: &str, pos: usize, kind: JsKind, content: &Content) -> Result<String, String> {
    let prefix = rule[..pos].trim();
    let mut result = if prefix.is_empty() {
        content.raw_string()
    } else {
        eval_pipeline(prefix, content)?
    };
    match kind {
        JsKind::At => {
            let mut rest = &rule[pos + 4..];
            loop {
                if let Some(idx) = rest.find("@js:") {
                    let code = render_templates(rest[..idx].trim(), content);
                    result = js::eval(&code, &result, content)?;
                    rest = &rest[idx + 4..];
                } else {
                    let code = render_templates(rest.trim(), content);
                    result = js::eval(&code, &result, content)?;
                    break;
                }
            }
            let mut out = result.trim().to_string();
            // 有的书源在 JS 字符串里写 `{\{...}\}`，JS 求值后变成 `{{...}}`，需要再渲染一次模板
            if out.contains("{{") {
                out = render_templates(&out, content);
            }
            Ok(out.trim().to_string())
        }
        JsKind::Block => {
            let mut cursor = pos;
            while cursor < rule.len() {
                let Some(start_rel) = rule[cursor..].find("<js>") else {
                    let trailing = rule[cursor..].trim();
                    if !trailing.is_empty() {
                        let text_content = Content::Text(result, content.url().clone());
                        result = eval_pipeline(trailing, &text_content)?;
                    }
                    break;
                };
                let start = cursor + start_rel;
                let between = rule[cursor..start].trim();
                if !between.is_empty() {
                    let text_content = Content::Text(result, content.url().clone());
                    result = eval_pipeline(between, &text_content)?;
                }
                let code_start = start + 4;
                match rule[code_start..].find("</js>") {
                    Some(end_rel) => {
                        let code = render_templates(rule[code_start..code_start + end_rel].trim(), content);
                        result = js::eval(&code, &result, content)?;
                        cursor = code_start + end_rel + 5;
                        if cursor >= rule.len() {
                            break;
                        }
                    }
                    None => {
                        let code = render_templates(rule[code_start..].trim(), content);
                        result = js::eval(&code, &result, content)?;
                        break;
                    }
                }
            }
            Ok(result.trim().to_string())
        }
    }
}

// ---------------------------------------------------------------------------
// 模板 / 正则 / 组合
// ---------------------------------------------------------------------------

fn eval_pipeline(rule: &str, content: &Content) -> Result<String, String> {
    let trimmed = rule.trim_start();
    if trimmed.trim().is_empty() {
        return Ok(String::new());
    }
    if trimmed.contains("{{") {
        return Ok(render_templates(trimmed, content).trim().to_string());
    }
    let (core, regex_part) = split_regex(trimmed);
    let core = core.trim();
    let text = if core.is_empty() {
        content.raw_string()
    } else {
        eval_combinators(core, content)?
    };
    Ok(apply_rule_regex(&text, regex_part))
}

/// 把规则里的 `{{...}}` 模板展开。
pub fn render_templates(input: &str, content: &Content) -> String {
    let mut out = String::new();
    let mut rest = input;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("}}") {
            Some(end) => {
                let expr = after[..end].trim();
                out.push_str(&eval_template_expr(expr, content));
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

fn eval_template_expr(expr: &str, content: &Content) -> String {
    let t = expr.trim();
    if t.is_empty() {
        return String::new();
    }
    if t.starts_with('$')
        || t.starts_with("@json:")
        || t.starts_with("@css:")
        || is_xpath_rule(t)
    {
        return eval_rule(t, content).unwrap_or_default();
    }
    match js::eval_expr(t, content) {
        Ok(s) => s,
        Err(_) => eval_rule(t, content).unwrap_or_default(),
    }
}

struct RegexSpec<'a> {
    pattern: &'a str,
    replacement: Option<&'a str>,
}

fn split_regex(s: &str) -> (&str, Option<RegexSpec<'_>>) {
    let Some(idx) = s.find("##") else {
        return (s, None);
    };
    let core = &s[..idx];
    let rest = &s[idx + 2..];
    match rest.find("##") {
        Some(j) => {
            let pattern = &rest[..j];
            let after = &rest[j + 2..];
            let replacement = after.split("##").next().unwrap_or("");
            (
                core,
                Some(RegexSpec {
                    pattern,
                    replacement: Some(replacement),
                }),
            )
        }
        None => (
            core,
            Some(RegexSpec {
                pattern: rest,
                replacement: None,
            }),
        ),
    }
}

fn apply_rule_regex(text: &str, spec: Option<RegexSpec<'_>>) -> String {
    let Some(spec) = spec else {
        return text.to_string();
    };
    let Ok(re) = Regex::new(spec.pattern) else {
        return text.to_string();
    };
    match spec.replacement {
        Some(repl) => re.replace_all(text, repl).into_owned(),
        None => re.replace_all(text, "").into_owned(),
    }
}

fn eval_combinators(rule: &str, content: &Content) -> Result<String, String> {
    let rule = rule.trim();
    if let Some(rest) = rule.strip_prefix("@@") {
        return eval_combinators(rest.trim(), content);
    }
    let and_parts = split_outside(rule, "&&");
    if and_parts.len() > 1 {
        let mut out = Vec::new();
        for p in and_parts {
            let v = eval_rule(p.trim(), content).unwrap_or_default();
            if v.trim().is_empty() {
                return Ok(String::new());
            }
            out.push(v.trim().to_string());
        }
        return Ok(out.join("\n"));
    }
    let or_parts = split_outside(rule, "||");
    if or_parts.len() > 1 {
        for p in or_parts {
            let v = eval_rule(p.trim(), content).unwrap_or_default();
            if !v.trim().is_empty() {
                return Ok(v);
            }
        }
        return Ok(String::new());
    }
    let pct_parts = split_outside(rule, "%%");
    if pct_parts.len() == 2 {
        let a = eval_rule(pct_parts[0].trim(), content).unwrap_or_default();
        let b = eval_rule(pct_parts[1].trim(), content).unwrap_or_default();
        return Ok(interleave(&a, &b));
    }
    eval_atom(rule, content)
}

fn interleave(a: &str, b: &str) -> String {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let mut out = String::with_capacity(a.len() + b.len());
    let mut i = 0;
    while i < ac.len() || i < bc.len() {
        if i < ac.len() {
            out.push(ac[i]);
        }
        if i < bc.len() {
            out.push(bc[i]);
        }
        i += 1;
    }
    out
}

fn eval_atom(rule: &str, content: &Content) -> Result<String, String> {
    let rule = rule.trim();
    if rule.is_empty() {
        return Ok(String::new());
    }
    if is_xpath_rule(rule) {
        return Ok(eval_xpath_string(rule, content));
    }
    if let Some(path) = rule.strip_prefix("@json:") {
        return Ok(json_string_from_content(path, content));
    }
    if let Some(sel) = rule.strip_prefix("@css:") {
        return eval_html_string(sel, content);
    }
    match content {
        Content::Json(v, _) => {
            let vals = select_json(rule, v);
            Ok(join_json_values(&vals))
        }
        Content::Html(_, _, _) => eval_html_string(rule, content),
        Content::Text(s, url) => {
            if matches!(rule, "text" | "textNodes" | "all" | "html") {
                return Ok(s.clone());
            }
            if rule.starts_with('$') || rule.starts_with('.') || rule.starts_with('[') {
                if let Ok(v) = serde_json::from_str::<Value>(s) {
                    let vals = select_json(rule, &v);
                    return Ok(join_json_values(&vals));
                }
            }
            let doc = Rc::new(Html::parse_fragment(s));
            let c = Content::Html(doc, None, url.clone());
            eval_html_string(rule, &c)
        }
    }
}

fn eval_html_string(rule: &str, content: &Content) -> Result<String, String> {
    match content {
        Content::Html(html, root, _) => {
            let (nodes, attr) = html_select_nodes(rule, html, *root)?;
            Ok(extract_nodes(html, &nodes, attr.as_deref()))
        }
        _ => {
            let doc = Rc::new(Html::parse_document(&content.raw_string()));
            let (nodes, attr) = html_select_nodes(rule, &doc, None)?;
            Ok(extract_nodes(&doc, &nodes, attr.as_deref()))
        }
    }
}

fn json_string_from_content(path: &str, content: &Content) -> String {
    match content {
        Content::Json(v, _) => join_json_values(&select_json(path, v)),
        _ => match serde_json::from_str::<Value>(&content.raw_string()) {
            Ok(v) => join_json_values(&select_json(path, &v)),
            Err(_) => String::new(),
        },
    }
}

// ---------------------------------------------------------------------------
// XPath 子集（直接运行在 scraper 的 HTML 树上，兼容 Legado 书源里的常见写法）
// 支持：//、/、following-sibling::、preceding-sibling::、child::、descendant::、
// self::、parent::、*、tag、[@attr="v"]、[@attr!="v"]、[contains(@attr,"v")]、
// [text()="v"]、[n]、[last()]、[tag]；结尾 text() / @attr / html() / allText()
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum XItem {
    Node(NodeId),
    Str(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum XPathStepAxis {
    Child,
    Descendant,
}

fn is_xpath_rule(rule: &str) -> bool {
    let r = rule.trim_start();
    r.starts_with("@xpath:") || r.starts_with("//") || r.starts_with("///") || r.starts_with(".//")
}

fn xpath_normalize(raw: &str) -> (String, Option<String>) {
    let mut s = raw.trim();
    if let Some(rest) = s.strip_prefix("@xpath:") {
        s = rest.trim();
    }
    while s.starts_with("///") {
        s = &s[1..];
    }
    s = s.trim();
    if let Some((path, attr)) = split_xpath_trailing_attr(s) {
        return (path.trim().to_string(), Some(attr));
    }
    (s.to_string(), None)
}

/// 处理 Legado 里的 `//*[@id="content"]@html` 这类结尾属性后缀（`@` 前不是 `/` 且不在括号内）。
fn split_xpath_trailing_attr(s: &str) -> Option<(String, String)> {
    let bytes = s.as_bytes();
    let mut quote: Option<u8> = None;
    let mut depth = 0i32;
    let mut last_at: Option<usize> = None;
    for (i, &b) in bytes.iter().enumerate() {
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
            continue;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b'[' => depth += 1,
            b']' => depth -= 1,
            b'@' if depth == 0 => {
                let prev = s[..i].trim_end().as_bytes().last().copied();
                if prev != Some(b'/') {
                    last_at = Some(i);
                }
            }
            _ => {}
        }
    }
    let pos = last_at?;
    let attr = s[pos + 1..].trim();
    if attr.is_empty()
        || !attr
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    let path = s[..pos].trim();
    if path.is_empty() {
        return None;
    }
    Some((path.to_string(), attr.to_string()))
}

fn split_xpath_steps(expr: &str) -> Vec<(XPathStepAxis, String)> {
    let s = expr.trim();
    let mut steps: Vec<(XPathStepAxis, String)> = Vec::new();
    let bytes = s.as_bytes();
    let (mut axis, mut i) = if s.starts_with(".//") {
        (XPathStepAxis::Descendant, 3usize)
    } else if s.starts_with("//") {
        (XPathStepAxis::Descendant, 2usize)
    } else if s.starts_with('/') {
        (XPathStepAxis::Child, 1usize)
    } else {
        (XPathStepAxis::Child, 0usize)
    };
    let mut start = i;
    let mut quote: Option<u8> = None;
    let mut depth = 0i32;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b'[' => depth += 1,
            b']' => depth -= 1,
            b'/' if depth == 0 => {
                let step = s[start..i].trim();
                if !step.is_empty() {
                    steps.push((axis, step.to_string()));
                }
                let mut next_axis = XPathStepAxis::Child;
                i += 1;
                if i < bytes.len() && bytes[i] == b'/' {
                    next_axis = XPathStepAxis::Descendant;
                    i += 1;
                }
                axis = next_axis;
                start = i;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    let tail = s[start..].trim();
    if !tail.is_empty() {
        steps.push((axis, tail.to_string()));
    }
    steps
}

fn xpath_is_element(html: &Html, id: NodeId) -> bool {
    matches!(
        html.tree.get(id).map(|n| n.value()),
        Some(Node::Element(_))
    )
}

fn xpath_child_elements(html: &Html, id: NodeId) -> Vec<NodeId> {
    let Some(node) = html.tree.get(id) else {
        return Vec::new();
    };
    node.children()
        .filter(|c| matches!(c.value(), Node::Element(_)))
        .map(|c| c.id())
        .collect()
}

/// 自身（如果本身是元素）+ 全部后代元素（文档顺序）。
fn xpath_descendant_elements(html: &Html, id: NodeId) -> Vec<NodeId> {
    let Some(node) = html.tree.get(id) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if matches!(node.value(), Node::Element(_)) {
        out.push(id);
    }
    for d in node.descendants() {
        if d.id() == id {
            continue;
        }
        if matches!(d.value(), Node::Element(_)) {
            out.push(d.id());
        }
    }
    out
}

fn xpath_following_siblings(html: &Html, id: NodeId) -> Vec<NodeId> {
    let Some(node) = html.tree.get(id) else {
        return Vec::new();
    };
    node.next_siblings()
        .filter(|s| matches!(s.value(), Node::Element(_)))
        .map(|s| s.id())
        .collect()
}

fn xpath_preceding_siblings(html: &Html, id: NodeId) -> Vec<NodeId> {
    let Some(node) = html.tree.get(id) else {
        return Vec::new();
    };
    let mut out: Vec<NodeId> = node
        .prev_siblings()
        .filter(|s| matches!(s.value(), Node::Element(_)))
        .map(|s| s.id())
        .collect();
    out.reverse();
    out
}

fn xpath_parent_element(html: &Html, id: NodeId) -> Option<NodeId> {
    let node = html.tree.get(id)?;
    let parent = node.parent()?;
    if matches!(parent.value(), Node::Element(_)) {
        Some(parent.id())
    } else {
        None
    }
}

fn xpath_text_nodes_child(html: &Html, id: NodeId) -> Vec<String> {
    let Some(node) = html.tree.get(id) else {
        return Vec::new();
    };
    node.children()
        .filter_map(|c| match c.value() {
            Node::Text(t) => Some(t.text.to_string()),
            _ => None,
        })
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn xpath_text_nodes_desc(html: &Html, id: NodeId) -> Vec<String> {
    let Some(node) = html.tree.get(id) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for d in node.descendants() {
        if let Node::Text(t) = d.value() {
            let s = t.text.trim();
            if !s.is_empty() {
                out.push(s.to_string());
            }
        }
    }
    out
}

fn xpath_all_text(html: &Html, id: NodeId) -> String {
    let Some(node) = html.tree.get(id) else {
        return String::new();
    };
    let mut out = String::new();
    for d in node.descendants() {
        if let Node::Text(t) = d.value() {
            out.push_str(&t.text);
        }
    }
    out
}

fn xpath_attr_value(el: &ElementRef<'_>, attr: &str) -> String {
    let a = attr.trim();
    match a.to_ascii_lowercase().as_str() {
        "html" => el.inner_html(),
        "outerhtml" | "all" => el.html(),
        "text" | "alltext" => el.text().collect::<String>(),
        _ => el.attr(a).unwrap_or("").to_string(),
    }
}

fn parse_xpath_step(step: &str) -> (String, Vec<String>) {
    let chars: Vec<char> = step.chars().collect();
    let mut i = 0usize;
    let mut base = String::new();
    while i < chars.len() && chars[i] != '[' {
        base.push(chars[i]);
        i += 1;
    }
    let mut preds = Vec::new();
    while i < chars.len() {
        if chars[i] == '[' {
            let start = i + 1;
            let mut j = start;
            let mut quote: Option<char> = None;
            let mut depth = 1i32;
            while j < chars.len() {
                let ch = chars[j];
                if let Some(q) = quote {
                    if ch == q {
                        quote = None;
                    }
                } else if ch == '"' || ch == '\'' {
                    quote = Some(ch);
                } else if ch == '[' {
                    depth += 1;
                } else if ch == ']' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                j += 1;
            }
            let end = j.min(chars.len());
            preds.push(chars[start..end].iter().collect());
            i = if j < chars.len() { j + 1 } else { j };
        } else {
            i += 1;
        }
    }
    (base.trim().to_string(), preds)
}

fn xpath_unquote(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 2 {
        let b = t.as_bytes();
        if (b[0] == b'"' && b[t.len() - 1] == b'"')
            || (b[0] == b'\'' && b[t.len() - 1] == b'\'')
        {
            return t[1..t.len() - 1].to_string();
        }
    }
    t.to_string()
}

fn xpath_split_args(inner: &str) -> Option<(&str, &str)> {
    let bytes = inner.as_bytes();
    let mut quote: Option<u8> = None;
    for (i, &b) in bytes.iter().enumerate() {
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
            continue;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b',' => return Some((inner[..i].trim(), inner[i + 1..].trim())),
            _ => {}
        }
    }
    None
}

fn xpath_predicate_matches(html: &Html, id: NodeId, pred: &str) -> bool {
    let Some(el) = html.tree.get(id).and_then(ElementRef::wrap) else {
        return false;
    };
    let p = pred.trim();
    if p.is_empty() {
        return false;
    }
    // contains(lhs, "needle")
    if let Some(inner) = p.strip_prefix("contains(").and_then(|s| s.strip_suffix(')')) {
        if let Some((lhs, rhs)) = xpath_split_args(inner) {
            let needle = xpath_unquote(rhs);
            let lhs = lhs.trim();
            if let Some(attr) = lhs.strip_prefix('@') {
                return el
                    .attr(attr.trim())
                    .map(|v| v.contains(&needle))
                    .unwrap_or(false);
            }
            if lhs == "text()" {
                return xpath_text_nodes_child(html, id)
                    .iter()
                    .any(|t| t.contains(&needle));
            }
            if lhs == "." {
                return xpath_all_text(html, id).contains(&needle);
            }
            return false;
        }
        return false;
    }
    // text() = "value"
    if let Some(rest) = p.strip_prefix("text()") {
        let rest = rest.trim_start();
        if let Some(rhs) = rest.strip_prefix('=') {
            let want = xpath_unquote(rhs);
            let direct = xpath_text_nodes_child(html, id).join(" ");
            let all = xpath_all_text(html, id);
            return clean_inline(&direct) == want || clean_inline(&all) == want;
        }
        return false;
    }
    // @attr / @attr="v" / @attr!="v"
    if let Some(rest) = p.strip_prefix('@') {
        let rest = rest.trim();
        let bytes = rest.as_bytes();
        let mut quote: Option<u8> = None;
        let mut eq_pos: Option<usize> = None;
        for (i, &b) in bytes.iter().enumerate() {
            if let Some(q) = quote {
                if b == q {
                    quote = None;
                }
                continue;
            }
            match b {
                b'"' | b'\'' => quote = Some(b),
                b'=' => {
                    eq_pos = Some(i);
                    break;
                }
                _ => {}
            }
        }
        match eq_pos {
            Some(pos) => {
                let (name, negate) = if pos > 0 && bytes[pos - 1] == b'!' {
                    (rest[..pos - 1].trim(), true)
                } else {
                    (rest[..pos].trim(), false)
                };
                let want = xpath_unquote(&rest[pos + 1..]);
                let val = el.attr(name).unwrap_or("");
                if negate {
                    return val != want;
                }
                return val == want;
            }
            None => {
                return el.attr(rest).is_some();
            }
        }
    }
    // [tag] 或 [*]：是否存在该子元素
    if !p.contains('(')
        && !p.contains('=')
        && p.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '*')
    {
        let tag = p.to_ascii_lowercase();
        let Some(node) = html.tree.get(id) else {
            return false;
        };
        return node.children().any(|c| match c.value() {
            Node::Element(e) => tag == "*" || e.name().eq_ignore_ascii_case(&tag),
            _ => false,
        });
    }
    false
}

fn xpath_select_step(
    html: &Html,
    ctx: NodeId,
    step: &str,
    axis: XPathStepAxis,
) -> Vec<NodeId> {
    let (explicit, rest) = match step.split_once("::") {
        Some((a, r)) if !a.contains('[') => (Some(a.trim().to_ascii_lowercase()), r.trim()),
        _ => (None, step),
    };
    let (base, preds) = parse_xpath_step(rest);
    let base = base.trim();
    if base.is_empty() {
        return Vec::new();
    }
    let tag = if base == "*" {
        None
    } else {
        Some(base.to_ascii_lowercase())
    };
    let mut list: Vec<NodeId> = match explicit.as_deref() {
        Some("following-sibling") => xpath_following_siblings(html, ctx),
        Some("preceding-sibling") => xpath_preceding_siblings(html, ctx),
        Some("child") => xpath_child_elements(html, ctx),
        Some("descendant") | Some("descendant-or-self") => xpath_descendant_elements(html, ctx),
        Some("self") => {
            if xpath_is_element(html, ctx) {
                vec![ctx]
            } else {
                Vec::new()
            }
        }
        Some("parent") => xpath_parent_element(html, ctx).into_iter().collect(),
        _ => match axis {
            XPathStepAxis::Child => xpath_child_elements(html, ctx),
            XPathStepAxis::Descendant => xpath_descendant_elements(html, ctx),
        },
    };
    if let Some(t) = &tag {
        list.retain(|id| {
            html.tree
                .get(*id)
                .map(|n| match n.value() {
                    Node::Element(e) => e.name().eq_ignore_ascii_case(t),
                    _ => false,
                })
                .unwrap_or(false)
        });
    }
    for pred in &preds {
        let p = pred.trim();
        if p.is_empty() {
            continue;
        }
        if let Ok(idx) = p.parse::<usize>() {
            list = if idx >= 1 {
                list.get(idx - 1).copied().into_iter().collect()
            } else {
                Vec::new()
            };
        } else if p == "last()" {
            list = list.last().copied().into_iter().collect();
        } else {
            list.retain(|id| xpath_predicate_matches(html, *id, p));
        }
    }
    list
}

fn eval_xpath_items(raw: &str, html: &Html, root: Option<NodeId>) -> Vec<XItem> {
    let (expr, post_attr) = xpath_normalize(raw);
    if expr.is_empty() {
        return Vec::new();
    }
    let steps = split_xpath_steps(&expr);
    let start_id = root.unwrap_or_else(|| html.tree.root().id());
    let mut current: Vec<XItem> = vec![XItem::Node(start_id)];

    for (axis, step) in &steps {
        let step = step.trim();
        if step.is_empty() || current.is_empty() {
            continue;
        }
        if step == "text()" {
            let mut outs: Vec<String> = Vec::new();
            for item in &current {
                if let XItem::Node(id) = item {
                    let chunks = if *axis == XPathStepAxis::Descendant {
                        xpath_text_nodes_desc(html, *id)
                    } else {
                        xpath_text_nodes_child(html, *id)
                    };
                    outs.extend(chunks);
                }
            }
            current = outs.into_iter().map(XItem::Str).collect();
            continue;
        }
        if let Some(rest) = step.strip_prefix('@') {
            let attr = rest.trim();
            let mut outs: Vec<String> = Vec::new();
            for item in &current {
                if let XItem::Node(id) = item {
                    let ids = if *axis == XPathStepAxis::Descendant {
                        xpath_descendant_elements(html, *id)
                    } else {
                        vec![*id]
                    };
                    for nid in ids {
                        if let Some(el) = html.tree.get(nid).and_then(ElementRef::wrap) {
                            let val = xpath_attr_value(&el, attr);
                            if !val.trim().is_empty() {
                                outs.push(val.trim().to_string());
                            }
                        }
                    }
                }
            }
            let joined = outs.join("\n");
            current = if joined.is_empty() {
                Vec::new()
            } else {
                vec![XItem::Str(joined)]
            };
            continue;
        }
        if matches!(step, "html()" | "innerHtml()" | "outerHtml()") {
            let outer = step == "outerHtml()";
            let mut outs: Vec<String> = Vec::new();
            for item in &current {
                if let XItem::Node(id) = item {
                    let ids = if *axis == XPathStepAxis::Descendant {
                        xpath_descendant_elements(html, *id)
                    } else {
                        vec![*id]
                    };
                    for nid in ids {
                        if let Some(el) = html.tree.get(nid).and_then(ElementRef::wrap) {
                            let val = if outer { el.html() } else { el.inner_html() };
                            if !val.trim().is_empty() {
                                outs.push(val);
                            }
                        }
                    }
                }
            }
            let joined = outs.join("\n");
            current = if joined.is_empty() {
                Vec::new()
            } else {
                vec![XItem::Str(joined)]
            };
            continue;
        }
        if matches!(step, "allText()" | "string()") {
            let mut outs: Vec<String> = Vec::new();
            for item in &current {
                if let XItem::Node(id) = item {
                    let ids = if *axis == XPathStepAxis::Descendant {
                        xpath_descendant_elements(html, *id)
                    } else {
                        vec![*id]
                    };
                    for nid in ids {
                        let t = xpath_all_text(html, nid);
                        let t = t.trim();
                        if !t.is_empty() {
                            outs.push(t.to_string());
                        }
                    }
                }
            }
            current = outs.into_iter().map(XItem::Str).collect();
            continue;
        }
        let mut next: Vec<XItem> = Vec::new();
        let mut seen: std::collections::HashSet<NodeId> = std::collections::HashSet::new();
        for item in &current {
            if let XItem::Node(id) = item {
                for nid in xpath_select_step(html, *id, step, *axis) {
                    if seen.insert(nid) {
                        next.push(XItem::Node(nid));
                    }
                }
            }
        }
        current = next;
    }

    if let Some(attr) = post_attr {
        let ids: Vec<NodeId> = current
            .into_iter()
            .filter_map(|it| match it {
                XItem::Node(id) => Some(id),
                XItem::Str(_) => None,
            })
            .collect();
        let s = extract_nodes(html, &ids, Some(attr.as_str()));
        return if s.is_empty() {
            Vec::new()
        } else {
            vec![XItem::Str(s)]
        };
    }
    current
}

fn xpath_items_to_string(html: &Html, items: Vec<XItem>) -> String {
    let mut outs: Vec<String> = Vec::new();
    for it in items {
        match it {
            XItem::Str(s) => {
                let t = s.trim();
                if !t.is_empty() {
                    outs.push(t.to_string());
                }
            }
            XItem::Node(id) => {
                let t = clean_inline(&xpath_all_text(html, id));
                if !t.is_empty() {
                    outs.push(t);
                }
            }
        }
    }
    outs.join("\n")
}

fn eval_xpath_string(rule: &str, content: &Content) -> String {
    match content {
        Content::Html(html, root, _) => {
            let items = eval_xpath_items(rule, html, *root);
            xpath_items_to_string(html, items)
        }
        Content::Text(s, _) => {
            let doc = Html::parse_document(s);
            let items = eval_xpath_items(rule, &doc, None);
            xpath_items_to_string(&doc, items)
        }
        Content::Json(_, _) => String::new(),
    }
}

fn xpath_items(rule: &str, content: &Content) -> Vec<Content> {
    match content {
        Content::Html(html, root, url) => {
            let items = eval_xpath_items(rule, html, *root);
            let mut out = Vec::new();
            for it in items {
                match it {
                    XItem::Node(id) => out.push(Content::Html(html.clone(), Some(id), url.clone())),
                    XItem::Str(s) => {
                        if !s.trim().is_empty() {
                            out.push(Content::Text(s, url.clone()));
                        }
                    }
                }
            }
            out
        }
        Content::Text(s, url) => {
            let doc = Rc::new(Html::parse_document(s));
            let items = eval_xpath_items(rule, &doc, None);
            let mut out = Vec::new();
            for it in items {
                match it {
                    XItem::Node(id) => out.push(Content::Html(doc.clone(), Some(id), url.clone())),
                    XItem::Str(s) => {
                        if !s.trim().is_empty() {
                            out.push(Content::Text(s, url.clone()));
                        }
                    }
                }
            }
            out
        }
        Content::Json(_, _) => Vec::new(),
    }
}

fn json_items(path: &str, content: &Content) -> Result<Vec<Content>, String> {
    let owned: Vec<Value> = match content {
        Content::Json(v, _) => select_json(path, v).into_iter().cloned().collect(),
        _ => match serde_json::from_str::<Value>(&content.raw_string()) {
            Ok(v) => select_json(path, &v).into_iter().cloned().collect(),
            Err(_) => Vec::new(),
        },
    };
    let mut items = Vec::new();
    for v in owned {
        match v {
            Value::Array(arr) => {
                for x in arr {
                    items.push(Content::Json(Rc::new(x), content.url().clone()));
                }
            }
            Value::Object(_) => items.push(Content::Json(Rc::new(v), content.url().clone())),
            other => items.push(Content::Json(Rc::new(other), content.url().clone())),
        }
    }
    Ok(items)
}

fn join_json_values(vals: &[&Value]) -> String {
    vals.iter()
        .map(|v| json_to_text(v))
        .filter(|s| !s.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn json_to_text(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(u) = n.as_u64() {
                u.to_string()
            } else {
                n.to_string()
            }
        }
        Value::Array(arr) => arr
            .iter()
            .map(json_to_text)
            .filter(|s| !s.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Object(_) => v.to_string(),
    }
}

// ---------------------------------------------------------------------------
// JSONPath（Legado 方言的一个实用子集）
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum JTok {
    Key(String),
    RecursiveKey(String),
    Wildcard,
    Index(i64),
    Union(Vec<i64>),
    Slice(Option<i64>, Option<i64>),
    Filter(FilterCond),
}

#[derive(Debug, Clone)]
struct FilterCond {
    field: String,
    op: String,
    value: Option<FilterValue>,
}

#[derive(Debug, Clone)]
enum FilterValue {
    Num(f64),
    Str(String),
    Bool(bool),
}

fn parse_json_path(path: &str) -> Vec<JTok> {
    let chars: Vec<char> = path.trim().chars().collect();
    let n = chars.len();
    let mut i = 0;
    let mut toks = Vec::new();
    if i < n && chars[i] == '$' {
        i += 1;
    }
    while i < n {
        let c = chars[i];
        if c == '.' {
            if i + 1 < n && chars[i + 1] == '.' {
                i += 2;
                let mut key = String::new();
                while i < n && chars[i] != '.' && chars[i] != '[' {
                    key.push(chars[i]);
                    i += 1;
                }
                let key = key.trim().to_string();
                if key == "*" {
                    toks.push(JTok::Wildcard);
                } else if !key.is_empty() {
                    toks.push(JTok::RecursiveKey(key));
                }
            } else {
                i += 1;
                let mut key = String::new();
                while i < n && chars[i] != '.' && chars[i] != '[' {
                    key.push(chars[i]);
                    i += 1;
                }
                let key = key.trim().to_string();
                if key == "*" {
                    toks.push(JTok::Wildcard);
                } else if !key.is_empty() {
                    toks.push(JTok::Key(key));
                }
            }
        } else if c == '[' {
            let start = i + 1;
            let mut j = start;
            let mut quote: Option<char> = None;
            while j < n {
                let ch = chars[j];
                if let Some(q) = quote {
                    if ch == q {
                        quote = None;
                    }
                } else if ch == '\'' || ch == '"' {
                    quote = Some(ch);
                } else if ch == ']' {
                    break;
                }
                j += 1;
            }
            let inner: String = chars[start..j.min(n)].iter().collect();
            i = if j < n { j + 1 } else { n };
            let inner = inner.trim();
            if inner == "*" {
                toks.push(JTok::Wildcard);
            } else if inner.starts_with("?(") {
                if let Some(f) = parse_filter(inner) {
                    toks.push(JTok::Filter(f));
                }
            } else if inner.contains(':') {
                let mut it = inner.splitn(2, ':');
                let a = it.next().unwrap_or("").trim();
                let b = it.next().unwrap_or("").trim();
                let a = if a.is_empty() { None } else { a.parse::<i64>().ok() };
                let b = if b.is_empty() { None } else { b.parse::<i64>().ok() };
                toks.push(JTok::Slice(a, b));
            } else if inner.starts_with('\'') || inner.starts_with('"') {
                toks.push(JTok::Key(
                    inner
                        .trim_matches(|c| c == '\'' || c == '"')
                        .to_string(),
                ));
            } else if let Ok(idx) = inner.parse::<i64>() {
                toks.push(JTok::Index(idx));
            } else if inner.contains(',') {
                let list: Vec<i64> = inner
                    .split(',')
                    .filter_map(|s| s.trim().parse().ok())
                    .collect();
                if !list.is_empty() {
                    toks.push(JTok::Union(list));
                }
            } else if !inner.is_empty() {
                toks.push(JTok::Key(inner.to_string()));
            }
        } else {
            let mut key = String::new();
            while i < n && chars[i] != '.' && chars[i] != '[' {
                key.push(chars[i]);
                i += 1;
            }
            let key = key.trim().to_string();
            if key == "*" {
                toks.push(JTok::Wildcard);
            } else if !key.is_empty() {
                toks.push(JTok::Key(key));
            }
        }
    }
    toks
}

fn parse_filter(inner: &str) -> Option<FilterCond> {
    let s = inner
        .strip_prefix("?(")
        .and_then(|x| x.strip_suffix(')'))
        .unwrap_or(inner)
        .trim();
    let s = s.strip_prefix('@').unwrap_or(s).trim();
    let s = s.strip_prefix('.').unwrap_or(s).trim();
    for op in ["==", "!=", ">=", "<=", ">", "<"] {
        if let Some(pos) = s.find(op) {
            let field = s[..pos]
                .trim()
                .trim_matches(|c| c == '\'' || c == '"' || c == '[' || c == ']')
                .to_string();
            let raw = s[pos + op.len()..]
                .trim()
                .trim_matches(|c| c == '\'' || c == '"' || c == ')' || c == '(');
            let value = if let Ok(num) = raw.parse::<f64>() {
                FilterValue::Num(num)
            } else if raw == "true" {
                FilterValue::Bool(true)
            } else if raw == "false" {
                FilterValue::Bool(false)
            } else {
                FilterValue::Str(raw.to_string())
            };
            return Some(FilterCond {
                field,
                op: op.to_string(),
                value: Some(value),
            });
        }
    }
    if !s.is_empty() {
        return Some(FilterCond {
            field: s.to_string(),
            op: "exists".to_string(),
            value: None,
        });
    }
    None
}

impl FilterCond {
    fn matches(&self, v: &Value) -> bool {
        let Value::Object(map) = v else {
            return false;
        };
        let field_val = match map.get(&self.field) {
            Some(x) => x,
            None => return self.op == "!=" || self.op == "exists" && false,
        };
        if self.op == "exists" {
            return !field_val.is_null();
        }
        let Some(expected) = &self.value else {
            return false;
        };
        let as_num = |v: &Value| -> Option<f64> {
            match v {
                Value::Number(n) => n.as_f64(),
                Value::String(s) => s.trim().parse::<f64>().ok(),
                _ => None,
            }
        };
        let as_str = |v: &Value| -> String {
            match v {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                Value::Bool(b) => b.to_string(),
                Value::Null => String::new(),
                other => other.to_string(),
            }
        };
        match expected {
            FilterValue::Num(n) => {
                let Some(l) = as_num(field_val) else {
                    return false;
                };
                match self.op.as_str() {
                    "==" => (l - n).abs() < f64::EPSILON,
                    "!=" => (l - n).abs() >= f64::EPSILON,
                    ">" => l > *n,
                    "<" => l < *n,
                    ">=" => l >= *n,
                    "<=" => l <= *n,
                    _ => false,
                }
            }
            FilterValue::Bool(b) => {
                let l = matches!(field_val, Value::Bool(true));
                match self.op.as_str() {
                    "==" => l == *b,
                    "!=" => l != *b,
                    _ => false,
                }
            }
            FilterValue::Str(s) => {
                let l = as_str(field_val);
                match self.op.as_str() {
                    "==" => l == *s,
                    "!=" => l != *s,
                    _ => false,
                }
            }
        }
    }
}

fn select_json<'a>(path: &str, root: &'a Value) -> Vec<&'a Value> {
    let toks = parse_json_path(path);
    let mut cur: Vec<&Value> = vec![root];
    for tok in &toks {
        let mut next: Vec<&Value> = Vec::new();
        match tok {
            JTok::Key(k) => {
                for v in &cur {
                    match v {
                        Value::Object(map) => {
                            if let Some(x) = map.get(k) {
                                next.push(x);
                            }
                        }
                        Value::Array(arr) => {
                            for item in arr {
                                if let Value::Object(map) = item {
                                    if let Some(x) = map.get(k) {
                                        next.push(x);
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            JTok::RecursiveKey(k) => {
                for v in &cur {
                    collect_recursive(v, k, &mut next);
                }
            }
            JTok::Wildcard => {
                for v in &cur {
                    match v {
                        Value::Object(map) => next.extend(map.values()),
                        Value::Array(arr) => next.extend(arr.iter()),
                        _ => {}
                    }
                }
            }
            JTok::Index(idx) => {
                for v in &cur {
                    if let Value::Array(arr) = v {
                        let len = arr.len() as i64;
                        let k = if *idx < 0 { len + *idx } else { *idx };
                        if k >= 0 && k < len {
                            next.push(&arr[k as usize]);
                        }
                    } else if *idx == 0 {
                        next.push(v);
                    }
                }
            }
            JTok::Union(ids) => {
                for v in &cur {
                    if let Value::Array(arr) = v {
                        let len = arr.len() as i64;
                        for idx in ids {
                            let k = if *idx < 0 { len + *idx } else { *idx };
                            if k >= 0 && k < len {
                                next.push(&arr[k as usize]);
                            }
                        }
                    }
                }
            }
            JTok::Slice(a, b) => {
                for v in &cur {
                    if let Value::Array(arr) = v {
                        let len = arr.len() as i64;
                        let s = slice_idx(a.unwrap_or(0), len);
                        let e = slice_idx(b.unwrap_or(len), len);
                        if s < e {
                            for k in s..e.min(len) {
                                next.push(&arr[k as usize]);
                            }
                        }
                    }
                }
            }
            JTok::Filter(f) => {
                for v in &cur {
                    if let Value::Array(arr) = v {
                        for item in arr {
                            if f.matches(item) {
                                next.push(item);
                            }
                        }
                    } else if f.matches(v) {
                        next.push(v);
                    }
                }
            }
        }
        cur = next;
        if cur.is_empty() {
            break;
        }
    }
    cur
}

fn slice_idx(i: i64, len: i64) -> i64 {
    if i < 0 {
        (len + i).max(0)
    } else {
        i.min(len)
    }
}

fn collect_recursive<'a>(v: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(map) => {
            if let Some(x) = map.get(key) {
                out.push(x);
            }
            for (_, child) in map {
                collect_recursive(child, key, out);
            }
        }
        Value::Array(arr) => {
            for child in arr {
                collect_recursive(child, key, out);
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// HTML 默认规则（Jsoup 风格）
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum StepFilter {
    All,
    Index(i64),
    ExcludeIndex(i64),
    Lt(usize),
    Gt(usize),
}

fn split_attr(rule: &str) -> (Vec<String>, Option<String>) {
    let parts: Vec<String> = rule
        .split('@')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        return (Vec::new(), None);
    }
    if parts.len() == 1 {
        let only = &parts[0];
        if is_text_attr(only) {
            return (Vec::new(), Some(only.clone()));
        }
        // 列表项内容本身就是元素时，书源常直接写 `@href` / `@title` 取当前节点属性
        if rule.trim_start().starts_with('@')
            && is_attr_name(only)
            && only
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return (Vec::new(), Some(only.clone()));
        }
        return (parts, None);
    }
    let last = parts.last().unwrap().clone();
    if is_attr_name(&last) {
        (parts[..parts.len() - 1].to_vec(), Some(last))
    } else {
        (parts, None)
    }
}

fn is_text_attr(s: &str) -> bool {
    matches!(s, "text" | "textNodes" | "ownText" | "html" | "all" | "outerHtml")
}

fn is_attr_name(s: &str) -> bool {
    if is_text_attr(s) {
        return true;
    }
    let lower = s.to_ascii_lowercase();
    const COMMON: &[&str] = &[
        "href", "src", "value", "title", "alt", "content", "id", "class", "name", "rel", "type",
        "action", "style", "onclick", "target", "lang", "datetime", "data-src", "data-original",
        "data-url", "data-id", "data-href", "data-value", "srcset", "poster", "placeholder",
    ];
    if COMMON.contains(&lower.as_str()) {
        return true;
    }
    lower.starts_with("data-") || lower.starts_with("aria-")
}

fn parse_step_filter(step: &str) -> (String, StepFilter) {
    let mut s = step.trim().to_string();
    let mut filter = StepFilter::All;

    let re_pseudo = Regex::new(r":(eq|lt|gt)\((-?\d+)\)$").unwrap();
    if let Some(cap) = re_pseudo.captures(&s) {
        let kind = cap.get(1).map(|m| m.as_str()).unwrap_or("eq");
        let num: i64 = cap
            .get(2)
            .and_then(|m| m.as_str().parse().ok())
            .unwrap_or(0);
        filter = match kind {
            "lt" => StepFilter::Lt(num.max(0) as usize),
            "gt" => StepFilter::Gt(num.max(0) as usize),
            _ => StepFilter::Index(num),
        };
        let end = cap.get(0).unwrap().start();
        s.truncate(end);
    }

    if matches!(filter, StepFilter::All) {
        let re_idx = Regex::new(r"\.(-?\d+)$").unwrap();
        if let Some(cap) = re_idx.captures(&s) {
            if let Ok(idx) = cap.get(1).unwrap().as_str().parse::<i64>() {
                filter = StepFilter::Index(idx);
            }
            let end = cap.get(0).unwrap().start();
            s.truncate(end);
        }
    }
    if matches!(filter, StepFilter::All) {
        // Jsoup 的排除写法：span!0 表示排除第 0 个
        let re_ex = Regex::new(r"!(-?\d+)$").unwrap();
        if let Some(cap) = re_ex.captures(&s) {
            if let Ok(idx) = cap.get(1).unwrap().as_str().parse::<i64>() {
                filter = StepFilter::ExcludeIndex(idx);
            }
            let end = cap.get(0).unwrap().start();
            s.truncate(end);
        }
    }

    let s = s.trim().trim_end_matches('@').trim().to_string();
    let css = if let Some(rest) = s.strip_prefix("tag.") {
        rest.to_string()
    } else if let Some(rest) = s.strip_prefix("class.") {
        format!(".{rest}")
    } else if let Some(rest) = s.strip_prefix("id.") {
        format!("#{rest}")
    } else {
        s
    };
    (css.trim().to_string(), filter)
}

fn parse_css(css: &str) -> Result<Selector, String> {
    if let Ok(s) = Selector::parse(css) {
        return Ok(s);
    }
    // Jsoup 允许 div[style=text-indent: 2em;] 这种不带引号的属性值，给属性值补上引号后再试
    let re = Regex::new(r#"\[([\w-]+)=([^\]"'][^\]]*)\]"#).unwrap();
    let fixed = re
        .replace_all(css, |caps: &regex::Captures| {
            format!("[{}=\"{}\"]", &caps[1], caps[2].trim())
        })
        .into_owned();
    Selector::parse(&fixed).map_err(|_| format!("无法解析选择器：{css}"))
}

fn apply_step_filter(matches: Vec<NodeId>, filter: &StepFilter) -> Vec<NodeId> {
    match filter {
        StepFilter::All => matches,
        StepFilter::Index(i) => {
            let len = matches.len() as i64;
            let k = if *i < 0 { len + *i } else { *i };
            if k >= 0 && k < len {
                vec![matches[k as usize]]
            } else {
                Vec::new()
            }
        }
        StepFilter::ExcludeIndex(i) => {
            let len = matches.len() as i64;
            let k = if *i < 0 { len + *i } else { *i };
            matches
                .into_iter()
                .enumerate()
                .filter(|(idx, _)| *idx as i64 != k)
                .map(|(_, id)| id)
                .collect()
        }
        StepFilter::Lt(n) => matches.into_iter().take(*n).collect(),
        StepFilter::Gt(n) => matches.into_iter().skip(*n).collect(),
    }
}

fn scope_elements(html: &Html, scope: Option<&[NodeId]>) -> Vec<NodeId> {
    match scope {
        None => html.select(&Selector::parse("*").unwrap()).map(|e| e.id()).collect(),
        Some(ids) => {
            let mut out = Vec::new();
            for id in ids {
                if let Some(node) = html.tree.get(*id) {
                    if let Some(el) = ElementRef::wrap(node) {
                        out.push(el.id());
                        for d in el.descendent_elements() {
                            out.push(d.id());
                        }
                    }
                }
            }
            out
        }
    }
}

fn select_matches(html: &Html, scope: Option<&[NodeId]>, sel: &Selector) -> Vec<NodeId> {
    match scope {
        None => html.select(sel).map(|e| e.id()).collect(),
        Some(ids) => {
            let mut out: Vec<NodeId> = Vec::new();
            for id in ids {
                if let Some(node) = html.tree.get(*id) {
                    if let Some(el) = ElementRef::wrap(node) {
                        if sel.matches(&el) && !out.contains(&el.id()) {
                            out.push(el.id());
                        }
                        for m in el.select(sel) {
                            let mid = m.id();
                            if !out.contains(&mid) {
                                out.push(mid);
                            }
                        }
                    }
                }
            }
            out
        }
    }
}

fn html_select_nodes(
    rule: &str,
    html: &Rc<Html>,
    root: Option<NodeId>,
) -> Result<(Vec<NodeId>, Option<String>), String> {
    let (steps, attr) = split_attr(rule);
    let mut scope: Option<Vec<NodeId>> = root.map(|r| vec![r]);

    for step in &steps {
        let step = step.trim();
        if step.is_empty() {
            continue;
        }
        if step == "children" {
            let mut out = Vec::new();
            match &scope {
                Some(ids) => {
                    for id in ids {
                        if let Some(node) = html.tree.get(*id) {
                            if let Some(el) = ElementRef::wrap(node) {
                                for c in el.child_elements() {
                                    out.push(c.id());
                                }
                            }
                        }
                    }
                }
                None => {
                    for c in html.root_element().child_elements() {
                        out.push(c.id());
                    }
                }
            }
            scope = Some(out);
            continue;
        }
        if let Some(needle) = step.strip_prefix("text.") {
            // 文本匹配：选出文本包含 needle 的元素，优先最深的（叶子）匹配
            let candidates = scope_elements(html, scope.as_deref());
            let mut hits: Vec<NodeId> = Vec::new();
            for id in candidates {
                if let Some(node) = html.tree.get(id) {
                    if let Some(el) = ElementRef::wrap(node) {
                        let text: String = el.text().collect();
                        if text.contains(needle) {
                            hits.push(id);
                        }
                    }
                }
            }
            // 只保留没有子元素也命中的“最内层”元素
            let hit_set: std::collections::HashSet<NodeId> = hits.iter().copied().collect();
            let leaves: Vec<NodeId> = hits
                .iter()
                .copied()
                .filter(|id| {
                    if let Some(node) = html.tree.get(*id) {
                        if let Some(el) = ElementRef::wrap(node) {
                            return !el.child_elements().any(|c| hit_set.contains(&c.id()));
                        }
                    }
                    true
                })
                .collect();
            scope = Some(if leaves.is_empty() { hits } else { leaves });
            continue;
        }

        let (css, filter) = parse_step_filter(step);
        if css.is_empty() {
            continue;
        }
        let sel = parse_css(&css)?;
        let mut matches = select_matches(html, scope.as_deref(), &sel);
        matches = apply_step_filter(matches, &filter);
        scope = Some(matches);
    }

    Ok((scope.unwrap_or_default(), attr))
}

fn extract_nodes(html: &Html, nodes: &[NodeId], attr: Option<&str>) -> String {
    let mut out: Vec<String> = Vec::new();
    for id in nodes {
        let Some(node_ref) = html.tree.get(*id) else {
            continue;
        };
        let Some(el) = ElementRef::wrap(node_ref) else {
            continue;
        };
        let val = match attr {
            None | Some("text") => clean_inline(&el.text().collect::<String>()),
            Some("textNodes") => {
                let mut t = String::new();
                for d in node_ref.descendants() {
                    if let Node::Text(txt) = d.value() {
                        t.push_str(&txt.text);
                        t.push('\n');
                    }
                }
                normalize_lines(&t)
            }
            Some("ownText") => {
                let mut t = String::new();
                for c in node_ref.children() {
                    if let Node::Text(txt) = c.value() {
                        t.push_str(&txt.text);
                    }
                }
                clean_inline(&t)
            }
            Some("html") => el.inner_html(),
            Some("all") | Some("outerHtml") => el.html(),
            Some(a) => el.attr(a).unwrap_or("").trim().to_string(),
        };
        let val = val.trim().to_string();
        if !val.is_empty() {
            out.push(val);
        }
    }
    out.join("\n")
}

// ---------------------------------------------------------------------------
// 通用工具
// ---------------------------------------------------------------------------

/// 合并连续空白为单个空格并去掉首尾空白。
pub fn clean_inline(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;
    for ch in s.chars() {
        if ch.is_whitespace() || ch == '\u{00a0}' || ch == '\u{3000}' {
            if !prev_space && !out.is_empty() {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

/// 逐行去首尾空白并去掉空行。
pub fn normalize_lines(s: &str) -> String {
    s.lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// 把相对地址解析为绝对地址（基于 base）。
pub fn resolve_url(base: &str, raw: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() {
        return String::new();
    }
    let lower = raw.to_ascii_lowercase();
    if lower.starts_with("javascript:")
        || lower.starts_with("mailto:")
        || lower.starts_with("tel:")
        || raw.starts_with('#')
    {
        return String::new();
    }
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return raw.to_string();
    }
    if raw.starts_with("//") {
        let scheme = base.split(':').next().unwrap_or("https");
        return format!("{scheme}:{raw}");
    }
    if let Ok(b) = Url::parse(base) {
        if let Ok(u) = b.join(raw) {
            return u.to_string();
        }
        let encoded = encode_url_chars(raw);
        if let Ok(u) = b.join(&encoded) {
            return u.to_string();
        }
        return raw.to_string();
    }
    if raw.starts_with('/') {
        if let Some(pos) = base.find("://") {
            let rest = &base[pos + 3..];
            let host_end = rest.find('/').unwrap_or(rest.len());
            return format!("{}{}", &base[..pos + 3 + host_end], raw);
        }
    }
    raw.to_string()
}

fn encode_url_chars(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' | b'?'
            | b'&' | b'=' | b'%' | b':' | b'#' | b'@' | b'!' | b'$' | b'\'' | b'(' | b')'
            | b'*' | b'+' | b',' | b';' => out.push(*b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// 把一段 HTML（或带标签的文本）转成干净的纯文本正文，每个非空行一段。
pub fn html_to_text(input: &str) -> String {
    let re_script = Regex::new(r"(?is)<script[^>]*>.*?</script>").unwrap();
    let re_style = Regex::new(r"(?is)<style[^>]*>.*?</style>").unwrap();
    let re_br = Regex::new(r"(?i)<br\s*/?>").unwrap();
    let re_block = Regex::new(
        r"(?i)</(p|div|section|article|h[1-6]|li|tr|dd|dt|blockquote|pre|table|ul|ol)\s*>",
    )
    .unwrap();
    let re_tag = Regex::new(r"(?s)<[^>]+>").unwrap();

    let t = re_script.replace_all(input, "");
    let t = re_style.replace_all(&t, "");
    let t = re_br.replace_all(&t, "\n");
    let t = re_block.replace_all(&t, "\n");
    let t = re_tag.replace_all(&t, "");
    let t = decode_entities(&t);
    normalize_lines(&t)
}

fn decode_entities(s: &str) -> String {
    let re_num = Regex::new(r"&#(x?)([0-9a-fA-F]+);").unwrap();
    let t = re_num
        .replace_all(s, |caps: &regex::Captures| {
            let hex = caps.get(1).map(|m| m.as_str().len()).unwrap_or(0) > 0;
            let num_str = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let code = if hex {
                u32::from_str_radix(num_str, 16).ok()
            } else {
                num_str.parse::<u32>().ok()
            };
            code.and_then(char::from_u32)
                .map(|c| c.to_string())
                .unwrap_or_default()
        })
        .into_owned();
    t.replace("&nbsp;", " ")
        .replace("&ensp;", " ")
        .replace("&emsp;", " ")
        .replace("&thinsp;", " ")
        .replace("&lrm;", "")
        .replace("&rlm;", "")
        .replace("&zwnj;", "")
        .replace("&zwj;", "")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&ldquo;", "“")
        .replace("&rdquo;", "”")
        .replace("&lsquo;", "‘")
        .replace("&rsquo;", "’")
        .replace("&mdash;", "—")
        .replace("&ndash;", "–")
        .replace("&hellip;", "…")
        .replace("&middot;", "·")
        .replace("&copy;", "©")
        .replace("&times;", "×")
        .replace("&amp;", "&")
}

/// 在忽略引号和括号的前提下按分隔符切分。
fn split_outside<'a>(s: &'a str, sep: &str) -> Vec<&'a str> {
    if sep.is_empty() {
        return vec![s];
    }
    let bytes = s.as_bytes();
    let sep_bytes = sep.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    let mut quote: Option<u8> = None;
    let mut depth: i32 = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'\'' | b'"' => {
                quote = Some(b);
                i += 1;
                continue;
            }
            b'(' | b'[' | b'{' => {
                depth += 1;
                i += 1;
                continue;
            }
            b')' | b']' | b'}' => {
                depth -= 1;
                i += 1;
                continue;
            }
            _ => {}
        }
        if depth <= 0 && i + sep_bytes.len() <= bytes.len() && &bytes[i..i + sep_bytes.len()] == sep_bytes {
            parts.push(&s[start..i]);
            i += sep_bytes.len();
            start = i;
        } else {
            i += 1;
        }
    }
    parts.push(&s[start..]);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn html(body: &str) -> Content {
        Content::from_html(body, Url::parse("https://example.com/list/1.html").unwrap())
    }

    fn json(v: &str) -> Content {
        Content::from_json(serde_json::from_str(v).unwrap(), Url::parse("https://example.com/api").unwrap())
    }

    #[test]
    fn default_html_rules() {
        let c = html(
            r#"<div class="bookbox">
                 <h4><a href="/book/1.html" title="T">斗罗大陆</a></h4>
                 <span class="author">唐家三少</span>
                 <a class="cat" href="/cat/1">玄幻</a>
               </div>"#,
        );
        assert_eq!(eval_string("h4@text", &c), "斗罗大陆");
        assert_eq!(eval_string("h4@a@href", &c).trim(), "/book/1.html");
        assert_eq!(eval_string("a.0@href", &c).trim(), "/book/1.html");
        assert_eq!(eval_string(".author@text", &c), "唐家三少");
        assert_eq!(eval_string(".cat@a@text", &c), "玄幻");
        assert_eq!(eval_string("tag.a.0@text", &c), "斗罗大陆");
        assert_eq!(eval_string("class.author@text", &c), "唐家三少");
        assert_eq!(eval_string(".bookbox@tag.a.-1@href", &c).trim(), "/cat/1");
        assert_eq!(eval_string("@css:.author", &c), "唐家三少");
        assert_eq!(eval_string("text.玄幻@href", &c).trim(), "/cat/1");
    }

    #[test]
    fn html_list_and_regex() {
        let c = html(
            r#"<div id="list"><dl>
                 <dd><a href="/c/1">第一章 起点</a></dd>
                 <dd><a href="/c/2">第二章 风云</a></dd>
               </dl></div>"#,
        );
        let items = eval_items("#list dd", &c).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(eval_string("a@text", &items[0]), "第一章 起点");
        assert_eq!(eval_string("a@href", &items[1]).trim(), "/c/2");
        assert_eq!(eval_string("a@text##第.章 ", &items[1]), "风云");
        assert_eq!(eval_string("a@text##风##雨##", &items[1]), "第二章 雨云");
    }

    #[test]
    fn json_rules() {
        let c = json(
            r#"{"code":0,"data":{"BookList":[
                {"Name":"书A","Author":"作者A","Id":101,"CName":"玄幻"},
                {"Name":"书B","Author":"作者B","Id":102,"CName":"都市"}
            ]}}"#,
        );
        let items = eval_items("$.data.BookList", &c).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(eval_string("$.Name", &items[0]), "书A");
        assert_eq!(eval_string(".Name", &items[1]), "书B");
        assert_eq!(eval_string("$.Name||$.Title", &items[0]), "书A");
        assert_eq!(eval_string("$.CName&&$.Name", &items[0]), "玄幻\n书A");
        assert_eq!(eval_string("$.Name##^书##书!", &items[0]), "书!A");

        let c2 = json(r#"{"data":[{"name":"x","n":1},{"name":"y","n":2}]}"#);
        let items = eval_items("$.data[:1]", &c2).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(eval_string("$.name", &items[0]), "x");
        let c3 = json(r#"{"data":[{"name":"x","n":1},{"name":"y","n":2}]}"#);
        let items = eval_items("$.data[?(@.n==2)].name", &c3).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(eval_string("$", &items[0]), "y");
    }

    #[test]
    fn templates_and_js() {
        let c = json(r#"{"name":"书名","id":42}"#);
        assert_eq!(eval_string("{{$.name}}", &c), "书名");
        assert_eq!(eval_string("{{$.name}}({{$.id}})", &c), "书名(42)");
        assert_eq!(
            eval_string("<js>'https://x.com/' + {{$.id}} + '/index.html'</js>", &c),
            "https://x.com/42/index.html"
        );
        assert_eq!(eval_string("$.name@js:result + '!'", &c), "书名!");
        assert_eq!(
            eval_string("$.id@js:'v' + result@js:result + '0'", &c),
            "v420"
        );
    }

    #[test]
    fn xpath_rules() {
        let c = html(
            r#"<html><head>
                 <meta property="og:novel:book_name" content="斗罗大陆">
                 <meta property="og:novel:author" content="唐家三少">
                 <meta property="og:description" content="简介内容">
               </head><body>
                 <div id="list"><dl>
                   <dt>第一卷</dt><dd><a href="/c/1">第一章</a></dd>
                   <dt>第二卷</dt><dd><a href="/c/2">第二章</a></dd>
                 </dl></div>
                 <div id="content"><p>第一段</p><p>第二段</p></div>
                 <div class="note">这是一段<i>简介</i></div>
                 <h4><a href="/b/1">最新章</a></h4>
                 <ul><li><span>VIP</span><a href="/v/1" title="卷一">卷一</a></li></ul>
                 <div class="total"><span>总字数</span><span>123万</span></div>
               </body></html>"#,
        );
        assert_eq!(
            eval_string("//meta[@property=\"og:novel:book_name\"]/@content", &c),
            "斗罗大陆"
        );
        assert_eq!(
            eval_string("//meta[@property='og:novel:author']/@content", &c),
            "唐家三少"
        );
        assert_eq!(eval_string("//div[@id=\"content\"]/p/text()", &c), "第一段\n第二段");
        assert_eq!(
            eval_string("//*[@id=\"content\"]@html", &c),
            "<p>第一段</p><p>第二段</p>"
        );
        assert_eq!(
            eval_string("//div[contains(@class,\"note\")]//text()", &c),
            "这是一段\n简介"
        );
        assert_eq!(
            eval_string("//div[@class=\"total\"]/span[2]/text()", &c),
            "123万"
        );
        assert_eq!(
            eval_string("//*[@property=\"og:description\"]/@ content", &c),
            "简介内容"
        );
        assert_eq!(eval_string("///h4[1]/a/text()", &c), "最新章");
        assert_eq!(eval_string("//h4[1]/a/text()<js>result + '!'</js>", &c), "最新章!");
        assert_eq!(
            eval_string("//div[@id=\"content\"]/allText()", &c),
            "第一段第二段"
        );
        assert_eq!(
            eval_string("//*[text()=\"总字数\"]//text()##总字数##字", &c),
            "字"
        );

        let dd = eval_items("//*[@id=\"list\"]//dt[2]/following-sibling::dd/a", &c).unwrap();
        assert_eq!(dd.len(), 1);
        assert_eq!(eval_string("//a/text()", &dd[0]), "第二章");
        assert_eq!(eval_string("@href", &dd[0]), "/c/2");

        let lis = eval_items("//li[span]/a", &c).unwrap();
        assert_eq!(lis.len(), 1);
        assert_eq!(eval_string("//a/@title", &lis[0]), "卷一");
        assert_eq!(eval_string("//@href", &lis[0]), "/v/1");
    }

    #[test]
    fn resolve_and_clean() {
        assert_eq!(
            resolve_url("https://a.com/book/1.html", "chapter/2.html"),
            "https://a.com/book/chapter/2.html"
        );
        assert_eq!(resolve_url("https://a.com/x", "//cdn.b.com/a.jpg"), "https://cdn.b.com/a.jpg");
        assert_eq!(resolve_url("https://a.com/x", "javascript:;"), "");
        let text = html_to_text("<p>第一段&nbsp;内容</p><p>第二段<br>换行&amp;更多</p>");
        assert_eq!(text, "第一段 内容\n第二段\n换行&更多");
    }
}