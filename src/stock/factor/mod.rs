//! 多因子打分:数据因子 + AI 时事。纯计算为主,不 use 基金模块、不 use trade。
//! 设计见 docs/superpowers/specs/2026-10-31-multi-factor-signal-design.md

pub mod ai_judge;
pub mod compute;
pub mod ic;
pub mod news;
pub mod regime;
pub mod render;
pub mod rules;
pub mod score;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactorId {
    Mom60x5,
    MaAlign,
    HighDist120,
    Rev5,
    Flow10,
    TurnoverHeat,
    Vol20,
    Max20,
    ValuePe,
    ValuePb,
    Roe,
    Growth,
    IndustryRs,
    Policy,
    AiSentiment,
}

pub const ALL_FACTORS: [FactorId; 15] = [
    FactorId::Mom60x5,
    FactorId::MaAlign,
    FactorId::HighDist120,
    FactorId::Rev5,
    FactorId::Flow10,
    FactorId::TurnoverHeat,
    FactorId::Vol20,
    FactorId::Max20,
    FactorId::ValuePe,
    FactorId::ValuePb,
    FactorId::Roe,
    FactorId::Growth,
    FactorId::IndustryRs,
    FactorId::Policy,
    FactorId::AiSentiment,
];

impl FactorId {
    pub fn key(&self) -> &'static str {
        match self {
            FactorId::Mom60x5 => "mom60x5",
            FactorId::MaAlign => "ma_align",
            FactorId::HighDist120 => "high_dist120",
            FactorId::Rev5 => "rev5",
            FactorId::Flow10 => "flow10",
            FactorId::TurnoverHeat => "turnover_heat",
            FactorId::Vol20 => "vol20",
            FactorId::Max20 => "max20",
            FactorId::ValuePe => "value_pe",
            FactorId::ValuePb => "value_pb",
            FactorId::Roe => "roe",
            FactorId::Growth => "growth",
            FactorId::IndustryRs => "industry_rs",
            FactorId::Policy => "policy",
            FactorId::AiSentiment => "ai_sentiment",
        }
    }

    pub fn from_key(k: &str) -> Option<FactorId> {
        ALL_FACTORS.iter().copied().find(|f| f.key() == k)
    }

    pub fn label_zh(&self) -> &'static str {
        match self {
            FactorId::Mom60x5 => "中期动量",
            FactorId::MaAlign => "均线结构",
            FactorId::HighDist120 => "距半年高点",
            FactorId::Rev5 => "短期涨幅",
            FactorId::Flow10 => "主力资金",
            FactorId::TurnoverHeat => "量能热度",
            FactorId::Vol20 => "波动率",
            FactorId::Max20 => "单日最大涨幅",
            FactorId::ValuePe => "市盈率",
            FactorId::ValuePb => "市净率",
            FactorId::Roe => "ROE",
            FactorId::Growth => "利润增速",
            FactorId::IndustryRs => "行业强度",
            FactorId::Policy => "行业政策",
            FactorId::AiSentiment => "AI 时事",
        }
    }

    /// 在样本横截面标准化的因子;其余用 `compute::fixed_scale` 固定尺度。
    pub fn sample_wide(&self) -> bool {
        matches!(
            self,
            FactorId::Mom60x5
                | FactorId::MaAlign
                | FactorId::HighDist120
                | FactorId::Rev5
                | FactorId::TurnoverHeat
                | FactorId::Vol20
                | FactorId::Max20
                | FactorId::ValuePe
                | FactorId::ValuePb
                | FactorId::IndustryRs
        )
    }

    /// 先验方向(以 IC 检验为准)。
    pub fn prior_sign(&self) -> f64 {
        match self {
            FactorId::Rev5
            | FactorId::TurnoverHeat
            | FactorId::Vol20
            | FactorId::Max20
            | FactorId::ValuePe
            | FactorId::ValuePb => -1.0,
            _ => 1.0,
        }
    }
}

pub type FactorValues = BTreeMap<FactorId, f64>;
