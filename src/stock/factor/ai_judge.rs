//! AI 时事研判:构造提示词、解析并**在代码里**校验 AI 输出(证据必须引用输入、
//! 强制卖出限白名单、否决需置信度)。不依赖提示词约束。

use super::news::NewsItem;
use serde::{Deserialize, Serialize};

pub const FORCE_SELL_EVENTS: [&str; 6] = [
    "立案调查",
    "退市风险警示",
    "重大财务造假",
    "实控人被采取强制措施",
    "重大违规处罚",
    "主要业务被禁",
];

pub const VETO_MIN_CONFIDENCE: f64 = 0.6;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StockVerdict {
    pub sentiment: f64,
    pub confidence: f64,
    pub veto_buy: bool,
    pub force_sell: bool,
    pub event_type: String,
    pub summary: String,
    pub evidence: Vec<String>,
}

impl StockVerdict {
    pub fn void(reason: &str) -> Self {
        StockVerdict {
            sentiment: 0.0,
            confidence: 0.0,
            veto_buy: false,
            force_sell: false,
            event_type: String::new(),
            summary: format!("AI 结果无效:{reason}"),
            evidence: Vec::new(),
        }
    }

    pub fn is_void(&self) -> bool {
        self.evidence.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarketVerdict {
    pub market: f64,
    pub summary: String,
    pub industries: Vec<(String, f64)>,
    pub evidence: Vec<String>,
}

fn list_items(items: &[NewsItem]) -> String {
    items
        .iter()
        .map(|n| {
            let mut s = format!("[{}] {} {}", n.id, n.time.format("%m-%d %H:%M"), n.title);
            if !n.summary.is_empty() && n.summary != n.title {
                let sum: String = n.summary.chars().take(120).collect();
                s.push_str(&format!(" ({sum})"));
            }
            s
        })
        .collect::<Vec<_>>()
        .join("\n")
}

const SYSTEM_BASE: &str = "你是严谨的 A 股事件研究员。只能依据用户给出的新闻/公告列表判断,不得使用列表外的信息,不得编造;每个结论必须引用列表中方括号里的 id 作为证据。只输出一个 JSON 对象,不要任何解释或 markdown。";

pub fn stock_prompt(code: &str, name: &str, items: &[NewsItem]) -> (String, String) {
    let sys = format!(
        "{SYSTEM_BASE}\nJSON 字段:sentiment(-2..2,对该股票中期股价的影响)、confidence(0..1)、veto_buy(是否存在不宜买入的风险)、force_sell(是否属于必须立即卖出的重大利空,仅限:{})、event_type(事件类型,简短中文)、summary(一句话)、evidence(引用的 id 数组,至少 1 个)。",
        FORCE_SELL_EVENTS.join("、")
    );
    let user = format!(
        "股票:{name}({code})\n近期相关新闻与公告:\n{}",
        list_items(items)
    );
    (sys, user)
}

pub fn market_prompt(items: &[NewsItem], industries: &[String]) -> (String, String) {
    let sys = format!(
        "{SYSTEM_BASE}\nJSON 字段:market(-2..2,对 A 股整体未来几周的政策与宏观影响)、summary(一句话)、industries(数组,元素为 {{\"name\":行业名,\"score\":-2..2}},只评价受到明确政策或事件影响的行业,行业名必须取自给定列表)、evidence(引用的 id 数组,至少 1 个)。"
    );
    let user = format!(
        "可选行业列表:{}\n今日快讯:\n{}",
        industries.join("、"),
        list_items(items)
    );
    (sys, user)
}

/// 剥掉 ```json 代码块壳,取第一个 `{` 到最后一个 `}`。
fn json_body(reply: &str) -> Option<serde_json::Value> {
    let (a, b) = (reply.find('{')?, reply.rfind('}')?);
    (a < b).then(|| serde_json::from_str(&reply[a..=b]).ok())?
}

fn evidence_ok(v: &serde_json::Value, items: &[NewsItem]) -> Result<Vec<String>, &'static str> {
    let ev: Vec<String> = v["evidence"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    if ev.is_empty() {
        return Err("未引用证据");
    }
    if !ev.iter().all(|e| items.iter().any(|n| &n.id == e)) {
        return Err("引用了不存在的新闻");
    }
    Ok(ev)
}

fn num(v: &serde_json::Value, k: &str) -> f64 {
    v[k].as_f64().filter(|x| x.is_finite()).unwrap_or(0.0)
}

pub fn parse_stock(reply: &str, items: &[NewsItem]) -> StockVerdict {
    let Some(v) = json_body(reply) else {
        return StockVerdict::void("输出不是 JSON");
    };
    let evidence = match evidence_ok(&v, items) {
        Ok(e) => e,
        Err(why) => return StockVerdict::void(why),
    };
    let mut out = StockVerdict {
        sentiment: num(&v, "sentiment").clamp(-2.0, 2.0),
        confidence: num(&v, "confidence").clamp(0.0, 1.0),
        veto_buy: v["veto_buy"].as_bool().unwrap_or(false),
        force_sell: v["force_sell"].as_bool().unwrap_or(false),
        event_type: v["event_type"].as_str().unwrap_or("").trim().to_string(),
        summary: v["summary"].as_str().unwrap_or("").trim().to_string(),
        evidence,
    };
    if out.force_sell && !FORCE_SELL_EVENTS.iter().any(|e| out.event_type.contains(e)) {
        out.force_sell = false;
        out.veto_buy = true;
        out.sentiment = -2.0;
        // 降级后的否决仍受置信度门槛约束
    }
    if out.veto_buy && out.confidence < VETO_MIN_CONFIDENCE {
        out.veto_buy = false;
    }
    if out.force_sell && out.confidence < VETO_MIN_CONFIDENCE {
        out.force_sell = false;
    }
    out
}

pub fn parse_market(
    reply: &str,
    items: &[NewsItem],
    industries: &[String],
) -> Option<MarketVerdict> {
    let v = json_body(reply)?;
    let evidence = evidence_ok(&v, items).ok()?;
    let inds = v["industries"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    let name = x["name"].as_str()?.trim().to_string();
                    let score = x["score"].as_f64()?.clamp(-2.0, 2.0);
                    industries.contains(&name).then_some((name, score))
                })
                .collect()
        })
        .unwrap_or_default();
    Some(MarketVerdict {
        market: num(&v, "market").clamp(-2.0, 2.0),
        summary: v["summary"].as_str().unwrap_or("").trim().to_string(),
        industries: inds,
        evidence,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stock::factor::news::NewsKind;

    fn items() -> Vec<NewsItem> {
        let t = chrono::NaiveDateTime::parse_from_str("2026-10-30 18:00:00", "%Y-%m-%d %H:%M:%S")
            .unwrap();
        vec![
            NewsItem {
                id: "ann:A1".into(),
                title: "某公司:关于收到立案告知书的公告".into(),
                summary: String::new(),
                time: t,
                kind: NewsKind::Announcement,
                codes: vec!["600000".into()],
            },
            NewsItem {
                id: "flash:9".into(),
                title: "工信部发布机器人产业规划".into(),
                summary: String::new(),
                time: t,
                kind: NewsKind::Flash,
                codes: vec![],
            },
        ]
    }

    #[test]
    fn stock_prompt_lists_ids() {
        let (sys, user) = stock_prompt("600000", "浦发银行", &items());
        assert!(sys.contains("JSON"));
        assert!(user.contains("[ann:A1]") && user.contains("600000"));
    }

    #[test]
    fn parse_stock_strips_code_fence() {
        let r = "```json\n{\"sentiment\":-2,\"confidence\":0.9,\"veto_buy\":true,\"force_sell\":true,\"event_type\":\"立案调查\",\"summary\":\"收到立案告知书\",\"evidence\":[\"ann:A1\"]}\n```";
        let v = parse_stock(r, &items());
        assert!(v.force_sell && v.veto_buy);
        assert_eq!(v.sentiment, -2.0);
    }

    #[test]
    fn parse_stock_rejects_unknown_evidence() {
        let r = r#"{"sentiment":-2,"confidence":0.9,"veto_buy":true,"force_sell":true,"event_type":"立案调查","summary":"x","evidence":["ann:NOPE"]}"#;
        let v = parse_stock(r, &items());
        assert!(!v.force_sell && !v.veto_buy && v.sentiment == 0.0 && v.is_void());
    }

    #[test]
    fn parse_stock_rejects_empty_evidence() {
        let r = r#"{"sentiment":1.5,"confidence":0.9,"veto_buy":false,"force_sell":false,"event_type":"政策利好","summary":"x","evidence":[]}"#;
        assert!(parse_stock(r, &items()).is_void());
        assert!(parse_stock("我无法判断", &items()).is_void());
    }

    #[test]
    fn force_sell_outside_whitelist_downgrades() {
        let r = r#"{"sentiment":-1,"confidence":0.9,"veto_buy":false,"force_sell":true,"event_type":"业绩预亏","summary":"x","evidence":["ann:A1"]}"#;
        let v = parse_stock(r, &items());
        assert!(!v.force_sell && v.veto_buy);
        assert_eq!(v.sentiment, -2.0);
    }

    #[test]
    fn low_confidence_veto_ignored() {
        let r = r#"{"sentiment":-1,"confidence":0.4,"veto_buy":true,"force_sell":false,"event_type":"问询","summary":"x","evidence":["ann:A1"]}"#;
        assert!(!parse_stock(r, &items()).veto_buy);
    }

    #[test]
    fn sentiment_is_clamped() {
        let r = r#"{"sentiment":9,"confidence":3,"veto_buy":false,"force_sell":false,"event_type":"x","summary":"x","evidence":["flash:9"]}"#;
        let v = parse_stock(r, &items());
        assert_eq!((v.sentiment, v.confidence), (2.0, 1.0));
    }

    #[test]
    fn parse_market_drops_unknown_industry() {
        let inds = vec!["机器人".to_string(), "银行".to_string()];
        let r = r#"{"market":0.5,"summary":"偏暖","industries":[{"name":"机器人","score":1.5},{"name":"火星矿业","score":2}],"evidence":["flash:9"]}"#;
        let v = parse_market(r, &items(), &inds).unwrap();
        assert_eq!(v.industries, vec![("机器人".to_string(), 1.5)]);
        let bad = r#"{"market":0.5,"summary":"x","industries":[],"evidence":["flash:404"]}"#;
        assert!(parse_market(bad, &items(), &inds).is_none());
    }
}
