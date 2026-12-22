//! 规则引擎的 JS 运行时：基于 boa_engine（纯 Rust 实现的 JS 引擎），
//! 并提供 Legado 脚本中常用的 `java.*` 兼容函数（ajax / getString / put / get / base64 / md5 等）。
//!
//! 每次 [eval] 都会新建一个 JS Context；`key / page / baseUrl / result / src` 通过全局变量注入，
//! `java.put/get` 的键值保存在线程本地会话中，在一次操作（搜索 / 详情 / 目录 / 正文）内持续有效。

use super::http;
use super::rule::{self, Content};
use base64::Engine as _;
use boa_engine::object::ObjectInitializer;
use boa_engine::{js_string, Context, JsResult, JsString, JsValue, NativeFunction, Source};
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Default)]
struct Session {
    key: String,
    page: u32,
    base_url: String,
    store: HashMap<String, String>,
    content: Option<Content>,
    result: String,
}

thread_local! {
    static SESSION: RefCell<Session> = RefCell::new(Session::default());
}

/// 每次对某个书源发起操作（搜索 / 详情 / 目录 / 正文）前调用，清空 java.put 缓存等会话状态。
pub fn begin_session() {
    SESSION.with(|s| *s.borrow_mut() = Session::default());
}

/// 设置本次操作的上下文变量：`key`（搜索关键字）、`page`（页码）、`baseUrl`。
pub fn set_context(key: Option<&str>, page: u32, base_url: &str) {
    SESSION.with(|s| {
        let mut s = s.borrow_mut();
        if let Some(k) = key {
            s.key = k.to_string();
        }
        if page > 0 {
            s.page = page;
        }
        s.base_url = base_url.to_string();
    });
}

/// 写入 `java.put` 会话存储（部分书源的 `nextTocUrl` 脚本会读取 `java.get('page')` / `java.get('url')`）。
pub fn put_session(key: &str, value: &str) {
    SESSION.with(|s| {
        s.borrow_mut()
            .store
            .insert(key.to_string(), value.to_string());
    });
}

/// 执行一段 JS 代码。`result` 是注入的全局变量（规则链中前一步的结果），
/// 返回值统一转成字符串（对象 / 数组会 JSON.stringify）。
pub fn eval(code: &str, result: &str, content: &Content) -> Result<String, String> {
    let prev = SESSION.with(|s| {
        let mut s = s.borrow_mut();
        let prev_content = s.content.replace(content.clone());
        let prev_result = std::mem::replace(&mut s.result, result.to_string());
        (prev_content, prev_result)
    });
    let out = eval_inner(code, content);
    SESSION.with(|s| {
        let mut s = s.borrow_mut();
        s.content = prev.0;
        s.result = prev.1;
    });
    out
}

/// 把一段 JS 表达式求值（`{{}}` 模板用）。
pub fn eval_expr(expr: &str, content: &Content) -> Result<String, String> {
    let raw = content.raw_string();
    eval(&format!("({expr})"), &raw, content)
}

fn eval_inner(code: &str, content: &Content) -> Result<String, String> {
    let (key, page, base_url, result, src_text) = SESSION.with(|s| {
        let s = s.borrow();
        (
            s.key.clone(),
            s.page,
            s.base_url.clone(),
            s.result.clone(),
            content.raw_string(),
        )
    });

    let mut ctx = Context::default();
    ctx.runtime_limits_mut().set_loop_iteration_limit(8_000_000);
    ctx.runtime_limits_mut().set_recursion_limit(200);

    let g = ctx.global_object();
    let _ = g.set(
        js_string!("key"),
        JsValue::from(JsString::from(key)),
        false,
        &mut ctx,
    );
    let _ = g.set(
        js_string!("page"),
        JsValue::from(if page == 0 { 1 } else { page as i32 }),
        false,
        &mut ctx,
    );
    let _ = g.set(
        js_string!("baseUrl"),
        JsValue::from(JsString::from(base_url)),
        false,
        &mut ctx,
    );
    let _ = g.set(
        js_string!("result"),
        JsValue::from(JsString::from(result)),
        false,
        &mut ctx,
    );
    let _ = g.set(
        js_string!("src"),
        JsValue::from(JsString::from(src_text)),
        false,
        &mut ctx,
    );

    let java = ObjectInitializer::new(&mut ctx)
        .function(NativeFunction::from_fn_ptr(js_ajax), js_string!("ajax"), 1)
        .function(
            NativeFunction::from_fn_ptr(js_ajax),
            js_string!("connect"),
            1,
        )
        .function(
            NativeFunction::from_fn_ptr(js_get_string),
            js_string!("getString"),
            1,
        )
        .function(
            NativeFunction::from_fn_ptr(js_get_string_list),
            js_string!("getStringList"),
            1,
        )
        .function(
            NativeFunction::from_fn_ptr(js_put),
            js_string!("put"),
            2,
        )
        .function(
            NativeFunction::from_fn_ptr(js_get),
            js_string!("get"),
            1,
        )
        .function(
            NativeFunction::from_fn_ptr(js_base64_decode),
            js_string!("base64Decode"),
            1,
        )
        .function(
            NativeFunction::from_fn_ptr(js_base64_decode),
            js_string!("base64DecodeToString"),
            1,
        )
        .function(
            NativeFunction::from_fn_ptr(js_base64_encode),
            js_string!("base64Encode"),
            1,
        )
        .function(
            NativeFunction::from_fn_ptr(js_md5),
            js_string!("md5Encode"),
            1,
        )
        .function(
            NativeFunction::from_fn_ptr(js_md5_16),
            js_string!("md5Encode16"),
            1,
        )
        .function(
            NativeFunction::from_fn_ptr(js_url_encode),
            js_string!("urlEncode"),
            2,
        )
        .function(
            NativeFunction::from_fn_ptr(js_time_format),
            js_string!("timeFormat"),
            1,
        )
        .function(NativeFunction::from_fn_ptr(js_log), js_string!("log"), 1)
        .function(
            NativeFunction::from_fn_ptr(js_html_format),
            js_string!("htmlFormat"),
            1,
        )
        .build();
    let _ = g.set(js_string!("java"), java, false, &mut ctx);

    // 兼容旧书源脚本常用、但 boa 默认没有提供的全局函数
    let prelude = r#"
var unescape = (typeof unescape === 'function') ? unescape : function(s){
  s = String(s);
  return s.replace(/%u([0-9a-fA-F]{4})|%([0-9a-fA-F]{2})/g, function(m, a, b){
    return String.fromCharCode(a ? parseInt(a, 16) : parseInt(b, 16));
  });
};
var escape = (typeof escape === 'function') ? escape : function(s){
  s = String(s);
  return s.replace(/[^@*_+\-.\/a-zA-Z0-9]/g, function(c){
    var code = c.charCodeAt(0);
    if (code < 256) { return '%' + ('0' + code.toString(16).toUpperCase()).slice(-2); }
    return '%u' + ('000' + code.toString(16).toUpperCase()).slice(-4);
  });
};
"#;
    let _ = ctx.eval(Source::from_bytes(prelude.as_bytes()));

    let value = ctx
        .eval(Source::from_bytes(code.as_bytes()))
        .map_err(|e| format!("JS 执行失败：{e}"))?;
    Ok(js_to_string(&value, &mut ctx))
}

fn js_to_string(value: &JsValue, ctx: &mut Context) -> String {
    if value.is_null_or_undefined() {
        return String::new();
    }
    if value.is_object() && !value.is_callable() {
        let g = ctx.global_object();
        let _ = g.set(js_string!("__rk_val"), value.clone(), false, ctx);
        if let Ok(out) = ctx.eval(Source::from_bytes(b"JSON.stringify(__rk_val)")) {
            if !out.is_null_or_undefined() {
                if let Ok(s) = out.to_string(ctx) {
                    return s.to_std_string_escaped();
                }
            }
        }
    }
    match value.to_string(ctx) {
        Ok(s) => s.to_std_string_escaped(),
        Err(_) => String::new(),
    }
}

fn arg(args: &[JsValue], i: usize, ctx: &mut Context) -> String {
    match args.get(i) {
        Some(v) if !v.is_null_or_undefined() => v
            .to_string(ctx)
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn sval(s: String) -> JsValue {
    JsValue::from(JsString::from(s))
}

fn js_ajax(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let url = arg(args, 0, ctx);
    if url.trim().is_empty() {
        return Ok(sval(String::new()));
    }
    let absolute = SESSION.with(|s| {
        let s = s.borrow();
        rule::resolve_url(&s.base_url, url.trim())
    });
    match http::fetch(&http::RequestOptions::get(absolute)) {
        Ok(f) => Ok(sval(f.body)),
        Err(_) => Ok(sval(String::new())),
    }
}

fn js_get_string(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let r = arg(args, 0, ctx);
    let content = SESSION.with(|s| s.borrow().content.clone());
    match content {
        Some(c) => Ok(sval(rule::eval_string(&r, &c))),
        None => Ok(sval(String::new())),
    }
}

fn js_get_string_list(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let r = arg(args, 0, ctx);
    let content = SESSION.with(|s| s.borrow().content.clone());
    let list: Vec<String> = match content {
        Some(c) => rule::eval_string(&r, &c)
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect(),
        None => Vec::new(),
    };
    let json = serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_string());
    let g = ctx.global_object();
    let _ = g.set(js_string!("__rk_tmp_list"), sval(json), false, ctx);
    match ctx.eval(Source::from_bytes(b"JSON.parse(__rk_tmp_list)")) {
        Ok(v) => Ok(v),
        Err(_) => Ok(JsValue::undefined()),
    }
}

fn js_put(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let k = arg(args, 0, ctx);
    let v = arg(args, 1, ctx);
    SESSION.with(|s| {
        s.borrow_mut().store.insert(k, v);
    });
    Ok(JsValue::undefined())
}

fn js_get(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let k = arg(args, 0, ctx);
    let v = SESSION.with(|s| s.borrow().store.get(&k).cloned());
    Ok(sval(v.unwrap_or_default()))
}

fn js_base64_decode(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let s: String = arg(args, 0, ctx).chars().filter(|c| !c.is_whitespace()).collect();
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(s.as_bytes())
        .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(s.as_bytes()))
        .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(s.as_bytes()));
    Ok(sval(match decoded {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(_) => String::new(),
    }))
}

fn js_base64_encode(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let s = arg(args, 0, ctx);
    Ok(sval(
        base64::engine::general_purpose::STANDARD.encode(s.as_bytes()),
    ))
}

fn js_md5(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let s = arg(args, 0, ctx);
    Ok(sval(format!("{:x}", md5::compute(s.as_bytes()))))
}

fn js_md5_16(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let s = arg(args, 0, ctx);
    let hex = format!("{:x}", md5::compute(s.as_bytes()));
    Ok(sval(hex[8..24].to_string()))
}

fn js_url_encode(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let s = arg(args, 0, ctx);
    let charset = arg(args, 1, ctx);
    let enc = if charset.trim().is_empty() {
        None
    } else {
        Some(charset.as_str())
    };
    Ok(sval(http::percent_encode(&s, enc)))
}

fn js_time_format(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let raw = arg(args, 0, ctx);
    let mut num: f64 = raw.trim().parse().unwrap_or(0.0);
    if num <= 0.0 {
        return Ok(sval(String::new()));
    }
    if num < 1e11 {
        num *= 1000.0;
    }
    Ok(sval(format_time(num as i64)))
}

fn js_log(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let s = arg(args, 0, ctx);
    eprintln!("[readking-js] {s}");
    Ok(JsValue::undefined())
}

fn js_html_format(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let s = arg(args, 0, ctx);
    Ok(sval(s))
}

fn format_time(ms: i64) -> String {
    // 固定按东八区（北京时间）格式化
    let secs = ms.div_euclid(1000) + 8 * 3600;
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let (y, mo, d) = civil_from_days(days);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{m:02}:{s:02}")
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use url::Url;

    fn dummy() -> Content {
        Content::text(String::new(), Url::parse("https://example.com/").unwrap())
    }

    #[test]
    fn eval_simple_js_and_vars() {
        begin_session();
        set_context(Some("斗罗"), 3, "https://example.com/");
        let out = eval("'搜索:' + key + ' 第' + page + '页'", "", &dummy()).unwrap();
        assert_eq!(out, "搜索:斗罗 第3页");
        let out = eval("({a: 1, b: 'x'})", "", &dummy()).unwrap();
        assert_eq!(out, "{\"a\":1,\"b\":\"x\"}");
    }

    #[test]
    fn java_helpers() {
        begin_session();
        let out = eval("java.base64Decode('aGVsbG8=')", "", &dummy()).unwrap();
        assert_eq!(out, "hello");
        let out = eval("java.md5Encode16('123456')", "", &dummy()).unwrap();
        assert_eq!(out.len(), 16);
        let out = eval("java.put('a', '1'); java.get('a') + '2'", "", &dummy()).unwrap();
        assert_eq!(out, "12");
    }

    #[test]
    fn time_format_works() {
        assert_eq!(format_time(0), "1970-01-01 08:00:00");
        assert_eq!(format_time(1_700_000_000_000), "2023-11-15 06:13:20");
    }
}