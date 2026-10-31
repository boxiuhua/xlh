//! 使用帮助页 `/help`:内置手册 `help.md` 编译进二进制,首次访问时渲染并缓存。
//! 公开访问——登录页上也要能看到「登不上」的排查办法。

use axum::response::Html;
use pulldown_cmark::{html, Options, Parser};
use std::sync::OnceLock;

const MANUAL_MD: &str = include_str!("help.md");

const HEAD: &str = r##"<!doctype html>
<html lang="zh"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>xlh · 使用帮助</title>
<style>
:root{--bg:#f7f7f5;--fg:#1f2328;--muted:#59636e;--line:#d8dee4;--card:#fff;--head:#f0f2f4;--accent:#2563eb}
@media (prefers-color-scheme: dark){:root{--bg:#0b1220;--fg:#e5e7eb;--muted:#9ca3af;--line:#374151;--card:#111827;--head:#1f2937;--accent:#93c5fd}}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--fg);font:15px/1.7 system-ui,-apple-system,"PingFang SC","Microsoft YaHei",sans-serif}
.bar{position:sticky;top:0;display:flex;gap:16px;align-items:center;padding:8px 16px;background:#111827;color:#e5e7eb;font-size:13px;z-index:10}
.bar a{color:#93c5fd;text-decoration:none}
.bar .sp{flex:1}
main{max-width:920px;margin:0 auto;padding:24px 16px 64px}
h1{font-size:26px;margin:8px 0 4px}
h2{font-size:20px;margin:36px 0 10px;padding-top:12px;border-top:1px solid var(--line)}
p,li{color:var(--fg)}
a{color:var(--accent)}
table{border-collapse:collapse;width:100%;margin:10px 0 16px;background:var(--card);font-size:14px;display:block;overflow-x:auto}
th,td{border:1px solid var(--line);padding:6px 10px;text-align:left;vertical-align:top}
th{background:var(--head);white-space:nowrap}
code{background:var(--head);padding:1px 5px;border-radius:4px;font-size:13px}
pre{background:var(--head);padding:10px 12px;border-radius:6px;overflow-x:auto}
pre code{padding:0;background:none}
blockquote{margin:12px 0;padding:8px 14px;border-left:4px solid var(--accent);background:var(--card);color:var(--muted)}
nav.toc{background:var(--card);border:1px solid var(--line);border-radius:8px;padding:10px 16px;margin:16px 0}
nav.toc a{margin-right:14px;white-space:nowrap}
</style></head><body>
<div class="bar"><a href="/">返回主页</a><a href="/trade">交易</a><span class="sp"></span><span>使用帮助</span></div>
<main>
"##;

const TAIL: &str = "</main></body></html>";

/// 二级标题的目录:锚点用标题文字本身(浏览器支持中文 id)。
fn toc(md: &str) -> String {
    let links: Vec<String> = md
        .lines()
        .filter_map(|l| l.strip_prefix("## "))
        .map(|t| format!(r##"<a href="#{t}">{t}</a>"##))
        .collect();
    format!(r#"<nav class="toc">{}</nav>"#, links.join(""))
}

/// 渲染手册:给 h2 加上与目录对应的 id。
pub fn render() -> String {
    let mut body = String::new();
    html::push_html(
        &mut body,
        Parser::new_ext(
            MANUAL_MD,
            Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH,
        ),
    );
    for t in MANUAL_MD.lines().filter_map(|l| l.strip_prefix("## ")) {
        body = body.replacen(
            &format!("<h2>{t}</h2>"),
            &format!(r#"<h2 id="{t}">{t}</h2>"#),
            1,
        );
    }
    // 目录插在引言之后、第一节之前
    let toc = toc(MANUAL_MD);
    let body = match body.find("<h2") {
        Some(i) => format!("{}{}{}", &body[..i], toc, &body[i..]),
        None => body,
    };
    format!("{HEAD}{body}{TAIL}")
}

pub async fn help_page() -> Html<&'static str> {
    static PAGE: OnceLock<String> = OnceLock::new();
    Html(PAGE.get_or_init(render).as_str())
}
