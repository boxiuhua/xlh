//! 因子明细渲染:写进计划 reason(随工单推送飞书)与卖出提醒。

use super::ai_judge::StockVerdict;
use super::regime::RegimeView;
use super::rules::Action;
use super::score::{Contribution, Scored};
use super::FactorId;

pub const MAX_REASON_CHARS: usize = 1500;

pub struct ReasonInput<'a> {
    pub action: &'a Action,
    pub scored: &'a Scored,
    pub pct: f64,
    pub regime: &'a RegimeView,
    pub ai: Option<&'a StockVerdict>,
    /// AI 引用证据对应的新闻标题
    pub ai_titles: &'a [String],
    /// AI 未参与的原因(未配置 / 超限 / 调用失败)
    pub ai_note: Option<&'a str>,
    pub risks: &'a [String],
}

/// 因子原值的带单位说明。
pub fn describe(id: FactorId, raw: f64) -> String {
    let pct = raw * 100.0;
    match id {
        FactorId::Mom60x5 => format!("60 日涨幅(剔除近 5 日){pct:+.1}%"),
        FactorId::MaAlign => format!("均线多头排列 {}/3", raw.round() as i64),
        FactorId::HighDist120 => format!("距 120 日高点 {pct:+.1}%"),
        FactorId::Rev5 => format!("近 5 日涨幅 {pct:+.1}%"),
        FactorId::Flow10 => format!("10 日主力净流入占成交额 {pct:+.1}%"),
        FactorId::TurnoverHeat => format!("近 20 日均量为半年均量的 {raw:.1} 倍"),
        FactorId::Vol20 => format!("日波动率 {pct:.1}%"),
        FactorId::Max20 => format!("20 日内最大单日涨幅 {pct:.1}%"),
        FactorId::ValuePe => format!("PE-TTM {:.1}", raw.exp()),
        FactorId::ValuePb => format!("PB {:.2}", raw.exp()),
        FactorId::Roe => format!("ROE {raw:.1}%"),
        FactorId::Growth => format!("归母净利同比 {raw:+.1}%"),
        FactorId::IndustryRs => format!("行业 20 日超额收益 {pct:+.1}%"),
        FactorId::Policy => format!("AI 行业政策评分 {raw:+.1}"),
        FactorId::AiSentiment => format!("AI 时事评分 {raw:+.1}"),
    }
}

/// 因子对综合分的有利程度:z 乘权重方向(负权重因子 z 越大越不利)。
fn favor(c: &Contribution) -> f64 {
    c.z * c.weight.signum()
}

fn factor_line(c: &Contribution) -> String {
    format!(
        "  · {} {:+.1} — {}",
        c.id.label_zh(),
        favor(c),
        describe(c.id, c.raw)
    )
}

fn truncate_chars(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    let mut out: String = s.chars().take(n.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn build(inp: &ReasonInput, n_factors: usize, ai_len: usize, n_titles: usize) -> String {
    let mut lines = Vec::new();
    let (head, buying) = match inp.action {
        Action::Buy { why, .. } => (format!("- 买入理由:{why}"), true),
        Action::Sell { why, .. } => (format!("- 卖出原因:{why}"), false),
        Action::Remind { why } => (format!("- 卖出原因:{why}"), false),
        Action::Hold(why) | Action::Idle(why) => (format!("- 结论:{why}"), true),
    };
    lines.push(head);
    lines.push(format!(
        "- 综合分 {:+.2}(样本分位 {:.0}%)· 大盘 {}(仓位系数 {:.1})",
        inp.scored.score,
        inp.pct * 100.0,
        inp.regime.regime.label_zh(),
        inp.regime.regime.multiplier()
    ));
    // 买入列有利因子,卖出列不利因子,各取贡献最大的前 n 个
    let picked: Vec<&Contribution> = inp
        .scored
        .contributions
        .iter()
        .filter(|c| {
            if buying {
                favor(c) > 0.0
            } else {
                favor(c) < 0.0
            }
        })
        .take(n_factors)
        .collect();
    if !picked.is_empty() {
        lines.push(
            if buying {
                "- 触发因子:"
            } else {
                "- 转弱因子:"
            }
            .to_string(),
        );
        lines.extend(picked.iter().map(|c| factor_line(c)));
    }
    if !inp.risks.is_empty() {
        lines.push(format!("- 风险提示:{}", inp.risks.join(";")));
    }
    match (inp.ai, inp.ai_note) {
        (Some(v), _) if !v.is_void() => {
            let mut s = format!(
                "- AI 时事:{}(评分 {:+.1},置信度 {:.1})",
                truncate_chars(&v.summary, ai_len),
                v.sentiment,
                v.confidence
            );
            let titles: Vec<&String> = inp.ai_titles.iter().take(n_titles).collect();
            if !titles.is_empty() {
                s.push_str(&format!(
                    ";依据:{}",
                    titles
                        .iter()
                        .map(|t| truncate_chars(t, 40))
                        .collect::<Vec<_>>()
                        .join(" / ")
                ));
            }
            lines.push(s);
        }
        (_, Some(note)) => lines.push(format!("- AI 时事未参与:{note}")),
        (Some(v), None) => lines.push(format!("- AI 时事未参与:{}", v.summary)),
        (None, None) => {}
    }
    lines.join("\n")
}

/// 计划 reason:超长时依次减少因子行、引用标题、AI 摘要,最后硬截断。
pub fn plan_reason(inp: &ReasonInput, max_chars: usize) -> String {
    let fits = |s: &String| s.chars().count() <= max_chars;
    for (n_factors, ai_len, n_titles) in [
        (3, 120, 3),
        (3, 120, 1),
        (2, 60, 1),
        (1, 60, 1),
        (1, 30, 0),
        (0, 30, 0),
    ] {
        let s = build(inp, n_factors, ai_len, n_titles);
        if fits(&s) {
            return s;
        }
    }
    truncate_chars(&build(inp, 0, 20, 0), max_chars)
}

/// 只在推送设置里登记的持仓的说明。
pub const HINT_PUSH_ONLY: &str = "该持仓只在推送设置里登记,未在「交易」页校准持仓(缺股数与买入日期),所以只提醒、不生成工单。校准后才会自动生成卖出工单。";
/// 实盘有仓但不是本策略买入的说明。
pub const HINT_NOT_OWNED: &str =
    "该持仓不是本策略买入的,多因子只自动卖出自己买入的部分(AI 重大利空除外),是否卖出请自行决定。";

pub fn reminder(code: &str, name: &str, why: &str, detail: &str, hint: &str) -> (String, String) {
    let title = format!("卖出提醒:{name} {code}");
    let md = format!("### {title}\n\n- 原因:{why}\n\n{detail}\n\n{hint}");
    (title, md)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stock::factor::regime::Regime;

    fn c(id: FactorId, raw: f64, z: f64, w: f64) -> Contribution {
        Contribution {
            id,
            raw,
            z,
            weight: w,
            contrib: w * z,
        }
    }

    fn scored() -> Scored {
        let mut cs = vec![
            c(FactorId::Policy, 1.5, 1.5, 0.1),
            c(FactorId::Flow10, 0.062, 1.24, 0.15),
            c(FactorId::Mom60x5, 0.18, 0.9, 0.083),
            c(FactorId::Vol20, 0.03, 1.2, -0.025), // 不利
            c(FactorId::Roe, 12.0, 0.25, 0.0375),
        ];
        cs.sort_by(|a, b| b.contrib.abs().total_cmp(&a.contrib.abs()));
        Scored {
            score: 1.42,
            contributions: cs,
            missing: vec![],
        }
    }

    fn view() -> RegimeView {
        RegimeView {
            regime: Regime::Neutral,
            notes: vec![],
        }
    }

    fn verdict() -> StockVerdict {
        StockVerdict {
            sentiment: -2.0,
            confidence: 0.9,
            veto_buy: true,
            force_sell: true,
            event_type: "立案调查".into(),
            summary: "公司收到证监会立案告知书".into(),
            evidence: vec!["ann:1".into()],
        }
    }

    #[test]
    fn buy_reason_lists_top3_same_sign() {
        let a = Action::Buy {
            multiplier: 0.6,
            why: "综合分进入样本前 4%".into(),
        };
        let s = scored();
        let r = plan_reason(
            &ReasonInput {
                action: &a,
                scored: &s,
                pct: 0.96,
                regime: &view(),
                ai: None,
                ai_titles: &[],
                ai_note: None,
                risks: &["估值分位 82%".to_string()],
            },
            MAX_REASON_CHARS,
        );
        assert!(r.contains("综合分 +1.42"), "{r}");
        assert!(r.contains("中性") && r.contains("0.6"), "{r}");
        assert!(r.contains("触发因子"), "{r}");
        assert!(
            r.contains("行业政策") && r.contains("主力资金") && r.contains("中期动量"),
            "{r}"
        );
        assert!(!r.contains("波动率 "), "不利因子不列入触发因子: {r}");
        assert!(r.contains("6.2%"), "资金说明带单位: {r}");
        assert!(r.contains("估值分位 82%"));
    }

    #[test]
    fn sell_reason_names_trigger() {
        let a = Action::Sell {
            risk: true,
            why: "AI 重大利空:立案调查".into(),
        };
        let s = scored();
        let v = verdict();
        let titles = vec!["关于收到立案告知书的公告".to_string()];
        let r = plan_reason(
            &ReasonInput {
                action: &a,
                scored: &s,
                pct: 0.3,
                regime: &view(),
                ai: Some(&v),
                ai_titles: &titles,
                ai_note: None,
                risks: &[],
            },
            MAX_REASON_CHARS,
        );
        assert!(r.contains("卖出原因") && r.contains("立案调查"), "{r}");
        assert!(r.contains("关于收到立案告知书的公告"), "{r}");
        assert!(r.contains("置信度 0.9"), "{r}");
    }

    #[test]
    fn no_ai_note_rendered() {
        let a = Action::Buy {
            multiplier: 1.0,
            why: "x".into(),
        };
        let s = scored();
        let r = plan_reason(
            &ReasonInput {
                action: &a,
                scored: &s,
                pct: 0.95,
                regime: &view(),
                ai: None,
                ai_titles: &[],
                ai_note: Some("未配置 AI"),
                risks: &[],
            },
            MAX_REASON_CHARS,
        );
        assert!(r.contains("AI 时事未参与:未配置 AI"), "{r}");
    }

    #[test]
    fn long_breakdown_is_truncated() {
        let a = Action::Sell {
            risk: true,
            why: "AI 重大利空".into(),
        };
        let s = scored();
        let mut v = verdict();
        v.summary = "很长的摘要".repeat(200);
        let titles: Vec<String> = (0..30)
            .map(|i| format!("标题{i}{}", "长".repeat(30)))
            .collect();
        let r = plan_reason(
            &ReasonInput {
                action: &a,
                scored: &s,
                pct: 0.3,
                regime: &view(),
                ai: Some(&v),
                ai_titles: &titles,
                ai_note: None,
                risks: &[],
            },
            400,
        );
        assert!(r.chars().count() <= 400, "{}", r.chars().count());
        assert!(r.contains("综合分"));
        assert!(r.contains("卖出原因"));
    }

    #[test]
    fn describe_has_units() {
        assert_eq!(
            describe(FactorId::Mom60x5, 0.18),
            "60 日涨幅(剔除近 5 日)+18.0%"
        );
        assert_eq!(describe(FactorId::ValuePe, 20f64.ln()), "PE-TTM 20.0");
        assert_eq!(describe(FactorId::MaAlign, 3.0), "均线多头排列 3/3");
    }

    #[test]
    fn reminder_mentions_calibration() {
        let (t, md) = reminder("600000", "浦发银行", "趋势破位", "明细", HINT_PUSH_ONLY);
        assert!(t.contains("卖出提醒") && t.contains("600000"));
        assert!(md.contains("校准持仓") && md.contains("明细") && md.contains("趋势破位"));
    }
}
