//! L0 大盘环境:只决定仓位系数,不选股。

use crate::stock::data::StockBar;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Regime {
    Offense,
    Neutral,
    Defense,
}

impl Regime {
    pub fn multiplier(self) -> f64 {
        match self {
            Regime::Offense => 1.0,
            Regime::Neutral => 0.6,
            Regime::Defense => 0.3,
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            Regime::Offense => "进攻",
            Regime::Neutral => "中性",
            Regime::Defense => "防守",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Regime::Offense => "offense",
            Regime::Neutral => "neutral",
            Regime::Defense => "defense",
        }
    }

    pub fn parse(s: &str) -> Option<Regime> {
        match s {
            "offense" => Some(Regime::Offense),
            "neutral" => Some(Regime::Neutral),
            "defense" => Some(Regime::Defense),
            _ => None,
        }
    }

    fn level(self) -> i32 {
        match self {
            Regime::Defense => 0,
            Regime::Neutral => 1,
            Regime::Offense => 2,
        }
    }

    fn from_level(l: i32) -> Regime {
        match l.clamp(0, 2) {
            0 => Regime::Defense,
            1 => Regime::Neutral,
            _ => Regime::Offense,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegimeView {
    pub regime: Regime,
    pub notes: Vec<String>,
}

/// `index`:(指数名, 日 K)。
pub fn assess(
    index: &[(&str, &[StockBar])],
    breadth_series: &[f64],
    amount_ratio: Option<f64>,
    macro_ai: Option<f64>,
) -> RegimeView {
    let mut notes = Vec::new();
    let mut votes = 0;
    for (name, bars) in index {
        let c: Vec<f64> = bars.iter().map(|b| b.adj_close).collect();
        let n = c.len();
        if n < 80 {
            notes.push(format!("{name} K 线不足 80 根,未计入"));
            continue;
        }
        let ma_now = c[n - 60..].iter().sum::<f64>() / 60.0;
        let ma_prev = c[n - 80..n - 20].iter().sum::<f64>() / 60.0;
        let last = c[n - 1];
        if last > ma_now && ma_now > ma_prev {
            votes += 1;
            notes.push(format!("{name} 站上 MA60 且 MA60 上行"));
        } else if last < ma_now && ma_now < ma_prev {
            votes -= 1;
            notes.push(format!("{name} 跌破 MA60 且 MA60 下行"));
        } else {
            notes.push(format!("{name} 与 MA60 方向不一致,中性"));
        }
    }
    let mut level = match votes {
        v if v >= 1 => 2,
        v if v <= -1 => 0,
        _ => 1,
    };
    if let (Some(&last), true) = (breadth_series.last(), breadth_series.len() >= 6) {
        let before = breadth_series[breadth_series.len() - 6];
        if last < 0.30 && last < before {
            level -= 1;
            notes.push(format!("市场宽度 {:.0}% 且走低,下调一档", last * 100.0));
        }
    }
    if let Some(r) = amount_ratio {
        if r < 0.8 && votes <= 0 {
            level -= 1;
            notes.push(format!("成交额仅为 20 日均值的 {:.0}%,下调一档", r * 100.0));
        }
    }
    if let Some(m) = macro_ai {
        if m >= 1.5 {
            level += 1;
            notes.push("AI 判断宏观政策明显利好,上调一档".to_string());
        } else if m <= -1.5 {
            level -= 1;
            notes.push("AI 判断宏观政策明显利空,下调一档".to_string());
        }
    }
    let regime = Regime::from_level(level);
    debug_assert!((0..=2).contains(&regime.level()));
    RegimeView { regime, notes }
}

/// 最近 10 个交易日每日「收盘 > MA20」的占比;缺当日 K 线或不足 20 根的股票不计入分母。
pub fn breadth(sample: &[&[StockBar]]) -> Vec<f64> {
    let mut dates: Vec<chrono::NaiveDate> = sample
        .iter()
        .flat_map(|b| b.iter().rev().take(10).map(|x| x.date))
        .collect();
    dates.sort();
    dates.dedup();
    let dates = &dates[dates.len().saturating_sub(10)..];
    dates
        .iter()
        .filter_map(|d| {
            let (mut above, mut total) = (0usize, 0usize);
            for bars in sample {
                let Ok(i) = bars.binary_search_by_key(d, |b| b.date) else {
                    continue;
                };
                if i + 1 < 20 {
                    continue;
                }
                let ma = bars[i + 1 - 20..=i]
                    .iter()
                    .map(|b| b.adj_close)
                    .sum::<f64>()
                    / 20.0;
                total += 1;
                if bars[i].adj_close > ma {
                    above += 1;
                }
            }
            (total > 0).then(|| above as f64 / total as f64)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stock::factor::compute::tests::bars_from;

    fn rising() -> Vec<StockBar> {
        bars_from(&(0..100).map(|i| 10.0 + i as f64 * 0.1).collect::<Vec<_>>())
    }
    fn falling() -> Vec<StockBar> {
        bars_from(&(0..100).map(|i| 30.0 - i as f64 * 0.1).collect::<Vec<_>>())
    }

    #[test]
    fn regime_offense_when_both_indices_rising() {
        let (a, b) = (rising(), rising());
        assert_eq!(
            assess(&[("沪深300", &a), ("中证1000", &b)], &[], None, None).regime,
            Regime::Offense
        );
    }

    #[test]
    fn regime_defense_when_both_indices_below_falling_ma60() {
        let (a, b) = (falling(), falling());
        assert_eq!(
            assess(&[("沪深300", &a), ("中证1000", &b)], &[], None, None).regime,
            Regime::Defense
        );
    }

    #[test]
    fn breadth_collapse_downgrades_one_notch() {
        let (a, b) = (rising(), rising());
        let br = [0.5, 0.45, 0.4, 0.35, 0.3, 0.28, 0.25];
        let v = assess(&[("沪深300", &a), ("中证1000", &b)], &br, None, None);
        assert_eq!(v.regime, Regime::Neutral);
        assert!(!v.notes.is_empty());
    }

    #[test]
    fn macro_ai_cannot_exceed_bounds() {
        let (a, b) = (rising(), rising());
        assert_eq!(
            assess(&[("沪深300", &a), ("中证1000", &b)], &[], None, Some(2.0)).regime,
            Regime::Offense
        );
        let (c, d) = (falling(), falling());
        assert_eq!(
            assess(&[("沪深300", &c), ("中证1000", &d)], &[], None, Some(-2.0)).regime,
            Regime::Defense
        );
    }

    #[test]
    fn shrinking_volume_in_weak_market_downgrades() {
        let (a, b) = (rising(), falling());
        assert_eq!(
            assess(&[("沪深300", &a), ("中证1000", &b)], &[], Some(0.7), None).regime,
            Regime::Defense
        );
    }

    #[test]
    fn defense_note_names_weak_index() {
        let (a, b) = (falling(), falling());
        let v = assess(&[("沪深300", &a), ("中证1000", &b)], &[], None, None);
        assert!(
            v.notes
                .iter()
                .any(|n| n.contains("沪深300") && n.contains("MA60")),
            "{v:?}"
        );
        let (c, d) = (rising(), rising());
        let v = assess(&[("沪深300", &c), ("中证1000", &d)], &[], None, None);
        assert!(v.notes.iter().any(|n| n.contains("中证1000")), "{v:?}");
    }

    #[test]
    fn breadth_counts_above_ma20() {
        let up = rising();
        let down = falling();
        let br = breadth(&[&up, &down]);
        assert_eq!(br.len(), 10);
        assert!(br.iter().all(|x| (*x - 0.5).abs() < 1e-9));
    }
}
