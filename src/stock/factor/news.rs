//! 时事输入:东财个股公告 + 东财 7×24 快讯。解析为纯函数;抓取走 IPv4 + 超时 + 重试。

use anyhow::{anyhow, Result};
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NewsKind {
    Announcement,
    Flash,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewsItem {
    /// `ann:{art_code}` / `flash:{code}`,AI 引用证据时用
    pub id: String,
    pub title: String,
    /// 公告栏目 / 快讯摘要(截断)
    pub summary: String,
    pub time: NaiveDateTime,
    pub kind: NewsKind,
    /// 涉及的 6 位股票代码
    pub codes: Vec<String>,
}

/// 取前 19 个字符按 `%Y-%m-%d %H:%M:%S` 解析(东财时间带毫秒后缀)。
fn parse_time(s: &str) -> Option<NaiveDateTime> {
    let head: String = s.chars().take(19).collect();
    NaiveDateTime::parse_from_str(&head, "%Y-%m-%d %H:%M:%S").ok()
}

fn is_code(s: &str) -> bool {
    s.len() == 6 && s.bytes().all(|b| b.is_ascii_digit())
}

pub fn parse_announcements(body: &str) -> Result<Vec<NewsItem>> {
    let v: serde_json::Value =
        serde_json::from_str(body).map_err(|e| anyhow!("解析公告JSON失败: {e}"))?;
    let Some(list) = v.pointer("/data/list").and_then(|x| x.as_array()) else {
        return Ok(Vec::new());
    };
    Ok(list
        .iter()
        .filter_map(|a| {
            let art = a["art_code"].as_str()?;
            let title = a["title"].as_str()?.trim().to_string();
            let time = a["display_time"]
                .as_str()
                .and_then(parse_time)
                .or_else(|| a["notice_date"].as_str().and_then(parse_time))?;
            let codes = a["codes"]
                .as_array()
                .map(|cs| {
                    cs.iter()
                        .filter_map(|c| c["stock_code"].as_str())
                        .filter(|c| is_code(c))
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let summary = a["columns"]
                .as_array()
                .and_then(|c| c.first())
                .and_then(|c| c["column_name"].as_str())
                .unwrap_or("")
                .to_string();
            Some(NewsItem {
                id: format!("ann:{art}"),
                title,
                summary,
                time,
                kind: NewsKind::Announcement,
                codes,
            })
        })
        .collect())
}

pub fn parse_flash(body: &str) -> Result<Vec<NewsItem>> {
    let v: serde_json::Value =
        serde_json::from_str(body).map_err(|e| anyhow!("解析快讯JSON失败: {e}"))?;
    let Some(list) = v.pointer("/data/fastNewsList").and_then(|x| x.as_array()) else {
        return Ok(Vec::new());
    };
    Ok(list
        .iter()
        .filter_map(|n| {
            let code = n["code"].as_str()?;
            let title = n["title"].as_str()?.trim().to_string();
            let time = n["showTime"].as_str().and_then(parse_time)?;
            let codes = n["stockList"]
                .as_array()
                .map(|cs| {
                    cs.iter()
                        .filter_map(|c| c.as_str())
                        .filter_map(|c| c.split_once('.').map(|(_, code)| code))
                        .filter(|c| is_code(c))
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let summary: String = n["summary"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take(200)
                .collect();
            Some(NewsItem {
                id: format!("flash:{code}"),
                title,
                summary,
                time,
                kind: NewsKind::Flash,
                codes,
            })
        })
        .collect())
}

/// 只保留 `after` 之后的条目。
pub fn since(items: &[NewsItem], after: NaiveDateTime) -> Vec<NewsItem> {
    items.iter().filter(|n| n.time > after).cloned().collect()
}

fn client() -> Result<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .local_address(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))
        .build()
        .map_err(|e| anyhow!("构建HTTP客户端失败: {e}"))
}

fn get(url: &str, referer: &str) -> Result<String> {
    let c = client()?;
    let mut last = None;
    for attempt in 0..3u32 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(500 * attempt as u64));
        }
        match c
            .get(url)
            .header("Referer", referer)
            .header("User-Agent", "Mozilla/5.0")
            .send()
            .and_then(|r| r.error_for_status())
            .and_then(|r| r.text())
        {
            Ok(b) => return Ok(b),
            Err(e) => last = Some(e),
        }
    }
    Err(anyhow!("请求失败(重试3次): {}", last.unwrap()))
}

pub fn fetch_announcements(code: &str) -> Result<Vec<NewsItem>> {
    let url = format!(
        "https://np-anotice-stock.eastmoney.com/api/security/ann?sr=-1&page_size=30&page_index=1&ann_type=A&client_source=web&stock_list={code}"
    );
    parse_announcements(&get(&url, "https://data.eastmoney.com/")?)
}

pub fn fetch_flash() -> Result<Vec<NewsItem>> {
    let ts = chrono::Local::now().timestamp_millis();
    let url = format!(
        "https://np-weblist.eastmoney.com/comm/web/getFastNewsList?client=web&biz=web_724&fastColumn=102&sortEnd=&pageSize=100&req_trace={ts}"
    );
    parse_flash(&get(&url, "https://kuaixun.eastmoney.com/")?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANN: &str = r#"{"data":{"list":[{"art_code":"AN1","codes":[{"stock_code":"600519","short_name":"贵州茅台"}],"columns":[{"column_code":"001","column_name":"董事会决议公告"}],"display_time":"2026-10-30 18:31:37:235","notice_date":"2026-10-31 00:00:00","title":"贵州茅台:董事会决议公告"}]}}"#;
    const FLASH: &str = r#"{"code":"1","data":{"fastNewsList":[{"summary":"【标题】正文很长","code":"202610313917542480","showTime":"2026-10-31 10:31:00","title":"利元亨设备出机","stockList":["0.300457","1007.BK000386"]},{"summary":"","code":"2","showTime":"2026-10-31 09:00:00","title":"另一条","stockList":[]}]}}"#;

    #[test]
    fn parse_announcements_sample() {
        let v = parse_announcements(ANN).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].id, "ann:AN1");
        assert_eq!(v[0].codes, vec!["600519".to_string()]);
        assert_eq!(v[0].summary, "董事会决议公告");
        assert_eq!(v[0].time.to_string(), "2026-10-30 18:31:37");
        assert_eq!(v[0].kind, NewsKind::Announcement);
    }

    #[test]
    fn parse_flash_sample() {
        let v = parse_flash(FLASH).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].id, "flash:202610313917542480");
        assert_eq!(v[0].codes, vec!["300457".to_string()]);
        assert_eq!(v[0].kind, NewsKind::Flash);
    }

    #[test]
    fn parse_rejects_garbage() {
        assert!(parse_announcements("not json").is_err());
        assert!(parse_flash("{}").unwrap().is_empty());
    }

    #[test]
    fn since_filters_by_time() {
        let v = parse_flash(FLASH).unwrap();
        let t = NaiveDateTime::parse_from_str("2026-10-31 10:00:00", "%Y-%m-%d %H:%M:%S").unwrap();
        assert_eq!(since(&v, t).len(), 1);
    }

    #[test]
    #[ignore]
    fn smoke_fetch_announcements_600519() {
        let v = fetch_announcements("600519").unwrap();
        assert!(!v.is_empty());
        println!("{:?}", v[0]);
    }

    #[test]
    #[ignore]
    fn smoke_fetch_flash() {
        let v = fetch_flash().unwrap();
        assert!(v.len() > 10);
        println!("{:?}", v[0]);
    }
}
