//! 个股数据因子:对后复权 K 线等输入的纯函数。窗口不足的因子不插入(视为缺失)。

use super::{FactorId, FactorValues};
use crate::stock::data::StockBar;

fn mean(xs: &[f64]) -> f64 {
    xs.iter().sum::<f64>() / xs.len() as f64
}

/// 最近 `k` 个日收益(按 adj_close)。
fn daily_returns(c: &[f64], k: usize) -> Vec<f64> {
    c[c.len() - k - 1..]
        .windows(2)
        .map(|w| w[1] / w[0] - 1.0)
        .collect()
}

pub fn bar_factors(bars: &[StockBar]) -> FactorValues {
    let c: Vec<f64> = bars.iter().map(|b| b.adj_close).collect();
    let v: Vec<f64> = bars.iter().map(|b| b.volume).collect();
    let n = c.len();
    let mut f = FactorValues::new();
    if c.iter().any(|x| !x.is_finite() || *x <= 0.0) {
        return f;
    }
    // 60 日动量,剔除最近 5 日(避开 A 股短期反转)
    if n >= 66 {
        f.insert(FactorId::Mom60x5, c[n - 6] / c[n - 66] - 1.0);
    }
    if n >= 6 {
        f.insert(FactorId::Rev5, c[n - 1] / c[n - 6] - 1.0);
    }
    if n >= 60 {
        let ma = |k: usize| mean(&c[n - k..]);
        let (m5, m10, m20, m60) = (ma(5), ma(10), ma(20), ma(60));
        let count = [m5 > m10, m10 > m20, m20 > m60]
            .iter()
            .filter(|b| **b)
            .count();
        f.insert(FactorId::MaAlign, count as f64);
    }
    if n >= 120 {
        let high = c[n - 120..].iter().cloned().fold(f64::MIN, f64::max);
        f.insert(FactorId::HighDist120, c[n - 1] / high - 1.0);
        let base = mean(&v[n - 120..]);
        if base > 0.0 {
            f.insert(FactorId::TurnoverHeat, mean(&v[n - 20..]) / base);
        }
    }
    if n >= 21 {
        let r = daily_returns(&c, 20);
        let m = mean(&r);
        let var = r.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (r.len() - 1) as f64;
        f.insert(FactorId::Vol20, var.sqrt());
        f.insert(
            FactorId::Max20,
            r.iter().cloned().fold(f64::MIN, f64::max),
        );
    }
    f
}

/// 估值因子:取对数(PE/PB 右偏严重);PE ≤ 0(亏损)视为缺失。
pub fn valuation_factors(pe_ttm: Option<f64>, pb: Option<f64>) -> FactorValues {
    let mut f = FactorValues::new();
    if let Some(pe) = pe_ttm.filter(|x| x.is_finite() && *x > 0.0) {
        f.insert(FactorId::ValuePe, pe.ln());
    }
    if let Some(pb) = pb.filter(|x| x.is_finite() && *x > 0.0) {
        f.insert(FactorId::ValuePb, pb.ln());
    }
    f
}

/// 非样本因子的固定尺度 z,clamp 到 [-3, 3]。
pub fn fixed_scale(id: FactorId, raw: f64) -> f64 {
    let z = match id {
        FactorId::Flow10 => raw / 0.05,
        FactorId::Roe => (raw - 10.0) / 8.0,
        FactorId::Growth => raw / 30.0,
        _ => raw,
    };
    z.clamp(-3.0, 3.0)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use chrono::NaiveDate;

    pub fn bars_from(closes: &[f64]) -> Vec<StockBar> {
        let d0 = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        closes
            .iter()
            .enumerate()
            .map(|(i, &c)| StockBar {
                date: d0 + chrono::Duration::days(i as i64),
                open: c,
                high: c,
                low: c,
                close: c,
                volume: 1000.0,
                adj_close: c,
            })
            .collect()
    }

    #[test]
    fn bar_factors_need_enough_history() {
        let f = bar_factors(&bars_from(&[10.0; 59]));
        assert!(!f.contains_key(&FactorId::Mom60x5));
        let f = bar_factors(&bars_from(&[10.0; 130]));
        for id in [FactorId::Mom60x5, FactorId::HighDist120, FactorId::Vol20] {
            assert!(f.contains_key(&id), "{id:?}");
        }
    }

    #[test]
    fn mom60_skips_last5() {
        // 66 根:第 0 根 100,第 60 根(倒数第 6)120,最后一根 132
        let c: Vec<f64> = (0..66)
            .map(|i| {
                if i <= 60 {
                    100.0 + 20.0 * i as f64 / 60.0
                } else {
                    120.0 + 12.0 * (i - 60) as f64 / 5.0
                }
            })
            .collect();
        let f = bar_factors(&bars_from(&c));
        assert!((f[&FactorId::Mom60x5] - 0.20).abs() < 1e-6);
        assert!((f[&FactorId::Rev5] - 0.10).abs() < 1e-6);
    }

    #[test]
    fn ma_align_counts_bull_order() {
        let up: Vec<f64> = (0..70).map(|i| 10.0 + i as f64).collect();
        assert_eq!(bar_factors(&bars_from(&up))[&FactorId::MaAlign], 3.0);
        let down: Vec<f64> = (0..70).map(|i| 100.0 - i as f64).collect();
        assert_eq!(bar_factors(&bars_from(&down))[&FactorId::MaAlign], 0.0);
    }

    #[test]
    fn negative_pe_is_missing() {
        let f = valuation_factors(Some(-5.0), Some(2.0));
        assert!(!f.contains_key(&FactorId::ValuePe));
        assert!(f.contains_key(&FactorId::ValuePb));
    }

    #[test]
    fn fixed_scale_clamps() {
        assert_eq!(fixed_scale(FactorId::Flow10, 0.05), 1.0);
        assert_eq!(fixed_scale(FactorId::Flow10, 1.0), 3.0);
        assert_eq!(fixed_scale(FactorId::Roe, 18.0), 1.0);
        assert_eq!(fixed_scale(FactorId::AiSentiment, -2.0), -2.0);
    }
}
