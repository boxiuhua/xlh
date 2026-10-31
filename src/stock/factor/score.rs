//! 截尾标准化与线性加权综合分。

use super::{compute, FactorId, FactorValues};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// 样本横截面统计:截尾边界 + 截尾后的均值与标准差。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FactorStat {
    pub lo: f64,
    pub hi: f64,
    pub mean: f64,
    pub sd: f64,
}

/// 带符号权重:负值表示因子值越大越不利。`default_prior` 已乘好先验方向。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Weights(pub BTreeMap<FactorId, f64>);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Contribution {
    pub id: FactorId,
    pub raw: f64,
    pub z: f64,
    pub weight: f64,
    pub contrib: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Scored {
    pub score: f64,
    pub contributions: Vec<Contribution>,
    pub missing: Vec<FactorId>,
}

/// 组定义:(组预算, 组内因子)。IC 定权时按组保持预算。
pub const GROUPS: [(f64, &[FactorId]); 6] = [
    (
        0.25,
        &[FactorId::Mom60x5, FactorId::MaAlign, FactorId::HighDist120],
    ),
    (0.15, &[FactorId::Flow10]),
    (0.20, &[FactorId::IndustryRs, FactorId::Policy]),
    (
        0.15,
        &[
            FactorId::ValuePe,
            FactorId::ValuePb,
            FactorId::Roe,
            FactorId::Growth,
        ],
    ),
    (
        0.10,
        &[
            FactorId::Rev5,
            FactorId::TurnoverHeat,
            FactorId::Vol20,
            FactorId::Max20,
        ],
    ),
    (0.15, &[FactorId::AiSentiment]),
];

impl Weights {
    pub fn default_prior() -> Self {
        let mut m = BTreeMap::new();
        for (budget, ids) in GROUPS {
            for id in ids {
                m.insert(*id, budget / ids.len() as f64 * id.prior_sign());
            }
        }
        Weights(m)
    }
}

/// 样本量下限:不足则该因子不在样本内标准化。
pub const MIN_SAMPLE: usize = 30;

fn quantile(sorted: &[f64], q: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * q).round() as usize]
}

pub fn zscores(sample: &[(String, FactorValues)]) -> HashMap<FactorId, FactorStat> {
    let mut by: HashMap<FactorId, Vec<f64>> = HashMap::new();
    for (_, vals) in sample {
        for (id, v) in vals {
            if v.is_finite() {
                by.entry(*id).or_default().push(*v);
            }
        }
    }
    let mut out = HashMap::new();
    for (id, mut xs) in by {
        if xs.len() < MIN_SAMPLE {
            continue;
        }
        xs.sort_by(|a, b| a.total_cmp(b));
        let (lo, hi) = (quantile(&xs, 0.01), quantile(&xs, 0.99));
        let w: Vec<f64> = xs.iter().map(|x| x.clamp(lo, hi)).collect();
        let mean = w.iter().sum::<f64>() / w.len() as f64;
        let var = w.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (w.len() - 1) as f64;
        out.insert(
            id,
            FactorStat {
                lo,
                hi,
                mean,
                sd: var.sqrt(),
            },
        );
    }
    out
}

/// 单个因子值 → z(样本因子按样本统计;其余固定尺度)。样本因子缺统计时返回 None。
pub fn z_of(id: FactorId, raw: f64, stats: &HashMap<FactorId, FactorStat>) -> Option<f64> {
    if !raw.is_finite() {
        return None;
    }
    if !id.sample_wide() {
        return Some(compute::fixed_scale(id, raw));
    }
    let st = stats.get(&id)?;
    if st.sd <= 0.0 || !st.sd.is_finite() {
        return Some(0.0);
    }
    Some(((raw.clamp(st.lo, st.hi) - st.mean) / st.sd).clamp(-3.0, 3.0))
}

pub fn composite(
    vals: &FactorValues,
    stats: &HashMap<FactorId, FactorStat>,
    w: &Weights,
) -> Scored {
    let mut contributions = Vec::new();
    let mut missing = Vec::new();
    // 归一化分母只取在场的样本口径因子:核心池独有的固定尺度因子(资金、财务、政策、AI)
    // 在样本口径上加减分、缺失即中性,分数才能与样本分数比分位。没有样本因子时退回全体。
    let mut wsum = 0.0;
    let mut wsum_base = 0.0;
    for (id, &weight) in &w.0 {
        if weight == 0.0 {
            continue;
        }
        let Some((raw, z)) = vals
            .get(id)
            .and_then(|&raw| z_of(*id, raw, stats).map(|z| (raw, z)))
        else {
            missing.push(*id);
            continue;
        };
        wsum += weight.abs();
        if id.sample_wide() {
            wsum_base += weight.abs();
        }
        contributions.push(Contribution {
            id: *id,
            raw,
            z,
            weight,
            contrib: weight * z,
        });
    }
    let wsum = if wsum_base > 0.0 { wsum_base } else { wsum };
    let score = if wsum > 0.0 {
        let s: f64 = contributions.iter().map(|c| c.contrib).sum();
        for c in &mut contributions {
            c.contrib /= wsum;
        }
        s / wsum
    } else {
        0.0
    };
    contributions.sort_by(|a, b| b.contrib.abs().total_cmp(&a.contrib.abs()));
    Scored {
        score,
        contributions,
        missing,
    }
}

/// `s` 在样本分数中的分位(≤ s 的占比);空样本返回 0.5。
pub fn percentile(sample_scores: &[f64], s: f64) -> f64 {
    if sample_scores.is_empty() {
        return 0.5;
    }
    sample_scores.iter().filter(|x| **x <= s).count() as f64 / sample_scores.len() as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(id: FactorId, v: f64) -> FactorValues {
        FactorValues::from([(id, v)])
    }

    #[test]
    fn zscores_winsorize_outlier() {
        let mut s: Vec<(String, FactorValues)> = (0..99)
            .map(|i| (i.to_string(), one(FactorId::Rev5, 1.0)))
            .collect();
        s.push(("x".into(), one(FactorId::Rev5, 1e6)));
        let st = zscores(&s);
        assert!(st[&FactorId::Rev5].mean < 10.0);
    }

    #[test]
    fn zscores_skip_small_samples() {
        let s: Vec<(String, FactorValues)> = (0..29)
            .map(|i| (i.to_string(), one(FactorId::Rev5, i as f64)))
            .collect();
        assert!(!zscores(&s).contains_key(&FactorId::Rev5));
    }

    #[test]
    fn composite_renormalizes_missing() {
        let s: Vec<(String, FactorValues)> = (0..100)
            .map(|i| (i.to_string(), one(FactorId::Mom60x5, i as f64 / 100.0)))
            .collect();
        let st = zscores(&s);
        let r = composite(&one(FactorId::Mom60x5, 0.9), &st, &Weights::default_prior());
        let c = &r.contributions[0];
        assert!(c.z > 0.0);
        assert!((r.score - c.z).abs() < 1e-9, "{r:?}");
        assert!(r.missing.contains(&FactorId::AiSentiment));
    }

    #[test]
    fn composite_orders_contributions_by_abs() {
        let mut v = FactorValues::new();
        v.insert(FactorId::Flow10, 0.01); // z 0.2 × 0.15 = 0.03
        v.insert(FactorId::Roe, 34.0); // z 3 × 0.0375
        v.insert(FactorId::Growth, -30.0); // z -1 × 0.0375
        let r = composite(&v, &HashMap::new(), &Weights::default_prior());
        let ids: Vec<FactorId> = r.contributions.iter().map(|c| c.id).collect();
        assert_eq!(ids, vec![FactorId::Roe, FactorId::Growth, FactorId::Flow10]);
    }

    /// 核心池独有的固定尺度因子不能改变样本因子的归一化口径:缺失 = 中性,
    /// 存在时在样本口径上加减分,分数才能与样本分数比分位。
    #[test]
    fn extra_factors_do_not_renormalize_base() {
        let s: Vec<(String, FactorValues)> = (0..100)
            .map(|i| (i.to_string(), one(FactorId::Mom60x5, i as f64 / 100.0)))
            .collect();
        let st = zscores(&s);
        let w = Weights::default_prior();
        let base = composite(&one(FactorId::Mom60x5, 0.9), &st, &w).score;
        let mut neutral = one(FactorId::Mom60x5, 0.9);
        neutral.insert(FactorId::Roe, 10.0); // z = 0
        assert!((composite(&neutral, &st, &w).score - base).abs() < 1e-9);
        let mut good = one(FactorId::Mom60x5, 0.9);
        good.insert(FactorId::Roe, 18.0); // z = 1
        let expect = base + w.0[&FactorId::Roe] / w.0[&FactorId::Mom60x5].abs();
        assert!((composite(&good, &st, &w).score - expect).abs() < 1e-9);
    }

    #[test]
    fn default_prior_sums_to_one_in_abs() {
        let w = Weights::default_prior();
        let s: f64 = w.0.values().map(|v| v.abs()).sum();
        assert!((s - 1.0).abs() < 1e-9);
        for id in [
            FactorId::Rev5,
            FactorId::Vol20,
            FactorId::Max20,
            FactorId::TurnoverHeat,
            FactorId::ValuePe,
            FactorId::ValuePb,
        ] {
            assert!(w.0[&id] < 0.0, "{id:?}");
        }
    }

    #[test]
    fn percentile_basic() {
        let s: Vec<f64> = (1..=10).map(|i| i as f64).collect();
        assert!((percentile(&s, 9.0) - 0.9).abs() < 1e-9);
        assert_eq!(percentile(&[], 1.0), 0.5);
    }
}
