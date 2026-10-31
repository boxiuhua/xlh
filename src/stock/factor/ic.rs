//! 因子检验:截面 Rank IC → IC 均值 / IC_IR → 权重。只用截面日及之前的数据算因子。

use super::compute::bar_factors;
use super::score::{Weights, GROUPS};
use super::FactorId;
use crate::stock::data::StockBar;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct IcStat {
    pub mean: f64,
    pub ir: f64,
    pub n: usize,
}

pub const MIN_CROSS_SECTION: usize = 30;
pub const MIN_SECTIONS: usize = 12;

/// 平均秩(并列取平均)。
fn ranks(x: &[f64]) -> Vec<f64> {
    let mut idx: Vec<usize> = (0..x.len()).collect();
    idx.sort_by(|&a, &b| x[a].total_cmp(&x[b]));
    let mut r = vec![0.0; x.len()];
    let mut i = 0;
    while i < idx.len() {
        let mut j = i;
        while j + 1 < idx.len() && x[idx[j + 1]] == x[idx[i]] {
            j += 1;
        }
        let avg = (i + j) as f64 / 2.0;
        for k in i..=j {
            r[idx[k]] = avg;
        }
        i = j + 1;
    }
    r
}

fn pearson(a: &[f64], b: &[f64]) -> Option<f64> {
    let n = a.len() as f64;
    let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
    let (mut cov, mut va, mut vb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        cov += (x - ma) * (y - mb);
        va += (x - ma).powi(2);
        vb += (y - mb).powi(2);
    }
    (va > 1e-12 && vb > 1e-12).then(|| cov / (va * vb).sqrt())
}

/// Spearman 秩相关;样本 < 30 或任一侧无差异返回 None。
pub fn rank_ic(x: &[f64], y: &[f64]) -> Option<f64> {
    if x.len() != y.len() || x.len() < MIN_CROSS_SECTION {
        return None;
    }
    pearson(&ranks(x), &ranks(y))
}

/// 截面日在参考日历中的下标(降序);保证 `idx + horizon <= len - 1`。
pub fn sections(len: usize, horizon: usize, step: usize, lookback_days: usize) -> Vec<usize> {
    if len <= horizon || step == 0 {
        return Vec::new();
    }
    let first = len - 1 - horizon;
    let floor = first.saturating_sub(lookback_days);
    (floor..=first).rev().step_by(step).collect()
}

/// 面板 IC:参考日历取样本中最长序列的日期;每个截面日 t,因子只用 t 及之前的 K 线,
/// 标签为 t → t+horizon(按各股自身交易日)的收益;t+horizon 不存在的股票不进该截面。
pub fn panel_ic(
    sample: &[(String, Vec<StockBar>)],
    horizon: usize,
    step: usize,
    lookback_days: usize,
) -> BTreeMap<FactorId, IcStat> {
    let Some((_, cal)) = sample.iter().max_by_key(|(_, b)| b.len()) else {
        return BTreeMap::new();
    };
    let mut series: BTreeMap<FactorId, Vec<f64>> = BTreeMap::new();
    for t in sections(cal.len(), horizon, step, lookback_days) {
        let day = cal[t].date;
        let mut xs: BTreeMap<FactorId, (Vec<f64>, Vec<f64>)> = BTreeMap::new();
        for (_, bars) in sample {
            let Ok(i) = bars.binary_search_by_key(&day, |b| b.date) else {
                continue;
            };
            if i + horizon >= bars.len() {
                continue;
            }
            let fwd = bars[i + horizon].adj_close / bars[i].adj_close - 1.0;
            if !fwd.is_finite() {
                continue;
            }
            for (id, v) in bar_factors(&bars[..=i]) {
                let e = xs.entry(id).or_default();
                e.0.push(v);
                e.1.push(fwd);
            }
        }
        for (id, (x, y)) in xs {
            if let Some(ic) = rank_ic(&x, &y) {
                series.entry(id).or_default().push(ic);
            }
        }
    }
    series
        .into_iter()
        .map(|(id, ics)| {
            let n = ics.len();
            let mean = ics.iter().sum::<f64>() / n as f64;
            let sd = if n > 1 {
                (ics.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1) as f64).sqrt()
            } else {
                0.0
            };
            let ir = if sd > 1e-9 {
                mean / sd
            } else if mean.abs() > 1e-9 {
                // 每期 IC 完全一致:信息比无穷大,封顶
                mean.signum() * 10.0
            } else {
                0.0
            };
            (id, IcStat { mean, ir, n })
        })
        .collect()
}

/// IC 定权:覆盖到的样本因子(n ≥ 12)按 |IC_IR| 在本组「原先分给它们的预算」内重分,
/// 方向取 IC 均值符号,|IC_IR| < min_ir 置 0;未覆盖因子保持先验;
/// 某组覆盖部分全部归零时,释放的预算按比例分给其余非零权重。
pub fn derive_weights(prior: &Weights, stats: &BTreeMap<FactorId, IcStat>, min_ir: f64) -> Weights {
    let mut out = prior.clone();
    let mut freed = 0.0;
    for (_, ids) in GROUPS {
        let covered: Vec<FactorId> = ids
            .iter()
            .copied()
            .filter(|id| stats.get(id).is_some_and(|s| s.n >= MIN_SECTIONS))
            .collect();
        if covered.is_empty() {
            continue;
        }
        let budget: f64 = covered
            .iter()
            .map(|id| prior.0.get(id).copied().unwrap_or(0.0).abs())
            .sum();
        let strength = |id: &FactorId| {
            let s = stats[id];
            if s.ir.abs() < min_ir {
                0.0
            } else {
                s.ir.abs()
            }
        };
        let total: f64 = covered.iter().map(strength).sum();
        for id in &covered {
            let w = if total > 0.0 {
                budget * strength(id) / total * stats[id].mean.signum()
            } else {
                0.0
            };
            out.0.insert(*id, w);
        }
        if total <= 0.0 {
            freed += budget;
        }
    }
    if freed > 0.0 && freed < 1.0 {
        let rest: f64 = out.0.values().map(|v| v.abs()).sum();
        if rest > 0.0 {
            let k = (rest + freed) / rest;
            for v in out.0.values_mut() {
                *v *= k;
            }
        }
    }
    out
}

/// 把 AI 情绪权重设为 `target`(AI 自身检验达标后放宽用),其余因子按比例缩放,Σ|w| 不变为 1。
pub fn set_ai(w: &mut Weights, target: f64) {
    let sign =
        w.0.get(&FactorId::AiSentiment)
            .map_or(1.0, |v| if *v < 0.0 { -1.0 } else { 1.0 });
    let others: f64 =
        w.0.iter()
            .filter(|(id, _)| **id != FactorId::AiSentiment)
            .map(|(_, v)| v.abs())
            .sum();
    if others > 0.0 {
        let k = (1.0 - target) / others;
        for (id, v) in w.0.iter_mut() {
            if *id != FactorId::AiSentiment {
                *v *= k;
            }
        }
    }
    w.0.insert(FactorId::AiSentiment, sign * target);
}

/// AI 情绪权重封顶,超出部分按比例分给其余因子。
pub fn cap_ai(w: &mut Weights, cap: f64) {
    let Some(&ai) = w.0.get(&FactorId::AiSentiment) else {
        return;
    };
    if ai.abs() <= cap {
        return;
    }
    let excess = ai.abs() - cap;
    w.0.insert(FactorId::AiSentiment, ai.signum() * cap);
    let others: f64 =
        w.0.iter()
            .filter(|(id, _)| **id != FactorId::AiSentiment)
            .map(|(_, v)| v.abs())
            .sum();
    if others <= 0.0 {
        return;
    }
    let k = (others + excess) / others;
    for (id, v) in w.0.iter_mut() {
        if *id != FactorId::AiSentiment {
            *v *= k;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stock::factor::compute::tests::bars_from;

    fn st(mean: f64, ir: f64) -> IcStat {
        IcStat { mean, ir, n: 40 }
    }

    #[test]
    fn rank_ic_perfect_monotone_is_one() {
        let x: Vec<f64> = (0..40).map(|i| i as f64).collect();
        let y: Vec<f64> = x.iter().map(|v| v * v).collect();
        assert!((rank_ic(&x, &y).unwrap() - 1.0).abs() < 1e-9);
        let yr: Vec<f64> = x.iter().map(|v| -v).collect();
        assert!((rank_ic(&x, &yr).unwrap() + 1.0).abs() < 1e-9);
        assert!(rank_ic(&x[..10], &y[..10]).is_none());
    }

    #[test]
    fn rank_ic_handles_ties() {
        let x: Vec<f64> = (0..40).map(|i| (i / 2) as f64).collect();
        let y: Vec<f64> = (0..40).map(|i| i as f64).collect();
        let ic = rank_ic(&x, &y).unwrap();
        assert!(ic > 0.99 && ic <= 1.0);
        assert!(rank_ic(&[1.0; 40], &y).is_none());
    }

    #[test]
    fn panel_ic_uses_no_future_bars() {
        let s = sections(300, 20, 5, 100);
        assert_eq!(s[0], 279);
        assert!(s.iter().all(|i| i + 20 <= 299));
        assert_eq!(s.len(), 21);
    }

    #[test]
    fn panel_ic_detects_momentum_continuation() {
        // 40 只股票,每只日收益恒定(不同股票不同),过去涨得多的未来也涨得多 → 动量 IC = 1
        let sample: Vec<(String, Vec<StockBar>)> = (0..40)
            .map(|k| {
                let g = 1.0 + 0.0005 * k as f64;
                let c: Vec<f64> = (0..300).map(|i| 10.0 * g.powi(i)).collect();
                (k.to_string(), bars_from(&c))
            })
            .collect();
        let ic = panel_ic(&sample, 20, 5, 100);
        let m = ic[&FactorId::Mom60x5];
        assert!(m.mean > 0.99, "{m:?}");
        assert!(m.n >= MIN_SECTIONS);
    }

    #[test]
    fn derive_weights_flips_sign_by_ic() {
        let stats = BTreeMap::from([(FactorId::Rev5, st(0.05, 0.5))]);
        let w = derive_weights(&Weights::default_prior(), &stats, 0.2);
        assert!(w.0[&FactorId::Rev5] > 0.0);
    }

    #[test]
    fn derive_weights_zeroes_weak_factor() {
        let stats = BTreeMap::from([
            (FactorId::Vol20, st(-0.01, -0.05)),
            (FactorId::Rev5, st(-0.05, -0.6)),
        ]);
        let w = derive_weights(&Weights::default_prior(), &stats, 0.2);
        assert_eq!(w.0[&FactorId::Vol20], 0.0);
        let s: f64 = w.0.values().map(|v| v.abs()).sum();
        assert!((s - 1.0).abs() < 1e-9);
    }

    #[test]
    fn derive_weights_keeps_group_budget() {
        let stats = BTreeMap::from([
            (FactorId::Mom60x5, st(0.04, 0.6)),
            (FactorId::MaAlign, st(0.02, 0.3)),
            (FactorId::HighDist120, st(0.03, 0.3)),
        ]);
        let w = derive_weights(&Weights::default_prior(), &stats, 0.2);
        let g: f64 = [FactorId::Mom60x5, FactorId::MaAlign, FactorId::HighDist120]
            .iter()
            .map(|id| w.0[id].abs())
            .sum();
        assert!((g - 0.25).abs() < 1e-9);
        assert!((w.0[&FactorId::Mom60x5] - 0.125).abs() < 1e-9);
        // 未覆盖因子保持先验
        assert_eq!(
            w.0[&FactorId::Flow10],
            Weights::default_prior().0[&FactorId::Flow10]
        );
    }

    #[test]
    fn derive_weights_redistributes_empty_group() {
        let stats = BTreeMap::from([
            (FactorId::Rev5, st(0.0, 0.0)),
            (FactorId::TurnoverHeat, st(0.0, 0.0)),
            (FactorId::Vol20, st(0.0, 0.0)),
            (FactorId::Max20, st(0.0, 0.0)),
        ]);
        let w = derive_weights(&Weights::default_prior(), &stats, 0.2);
        let s: f64 = w.0.values().map(|v| v.abs()).sum();
        assert!((s - 1.0).abs() < 1e-9);
        assert!(w.0[&FactorId::Flow10].abs() > 0.15);
    }

    #[test]
    fn set_ai_raises_and_renormalizes() {
        let mut w = Weights::default_prior();
        set_ai(&mut w, 0.30);
        assert!((w.0[&FactorId::AiSentiment] - 0.30).abs() < 1e-12);
        let s: f64 = w.0.values().map(|v| v.abs()).sum();
        assert!((s - 1.0).abs() < 1e-9);
        assert!(w.0[&FactorId::Flow10] < Weights::default_prior().0[&FactorId::Flow10]);
    }

    #[test]
    fn cap_ai_redistributes() {
        let mut w = Weights::default_prior();
        w.0.insert(FactorId::AiSentiment, 0.15);
        cap_ai(&mut w, 0.05);
        assert!((w.0[&FactorId::AiSentiment] - 0.05).abs() < 1e-12);
        let s: f64 = w.0.values().map(|v| v.abs()).sum();
        assert!((s - 1.0).abs() < 1e-9);
    }
}
