//! 买卖规则:综合分分位 + 否决 + 大盘档 + 持仓状态 → 动作。纯函数。

use super::regime::Regime;
use super::score::Scored;
use super::FactorId;
use crate::stock::data::StockBar;
use chrono::NaiveDate;

/// 趋势破位:最近 2 根收盘均低于当日 MA20,且 MA20 低于 5 日前。
pub fn trend_break(bars: &[StockBar]) -> bool {
    let c: Vec<f64> = bars.iter().map(|b| b.adj_close).collect();
    let n = c.len();
    if n < 26 {
        return false;
    }
    let ma = |end: usize| c[end + 1 - 20..=end].iter().sum::<f64>() / 20.0;
    c[n - 1] < ma(n - 1) && c[n - 2] < ma(n - 2) && ma(n - 1) < ma(n - 6)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Holding {
    /// 本策略可自动卖出的股数(本策略买入的仓位)
    pub qty: u64,
    /// 实盘持仓股数(AI 重大利空风险卖出的依据,不论是否本策略买入)
    pub real_qty: u64,
    pub last_buy_date: Option<NaiveDate>,
    pub buy_drivers: Vec<FactorId>,
    /// true = 卖出条件成立时可自动生成卖出工单(本策略买入的仓位)
    pub calibrated: bool,
    /// 不能生成工单时,卖出提醒里给用户的说明
    pub hint: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RuleCfg {
    pub buy_pct: f64,
    pub sell_pct: f64,
    pub min_hold_days: i64,
    pub rebuy_cooldown_days: i64,
    pub defense_boost: f64,
}

impl Default for RuleCfg {
    fn default() -> Self {
        Self {
            buy_pct: 0.90,
            sell_pct: 0.40,
            min_hold_days: 5,
            rebuy_cooldown_days: 10,
            defense_boost: 0.5,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Veto {
    pub reasons: Vec<String>,
}

pub struct RuleInput<'a> {
    pub scored: &'a Scored,
    pub pct: f64,
    pub regime: Regime,
    pub sample_sd: f64,
    pub buy_score_th: f64,
    pub held: Option<&'a Holding>,
    pub veto: &'a Veto,
    /// AI 有效的重大利空(事件说明)
    pub ai_force_sell: Option<String>,
    pub trend_break: bool,
    pub today: NaiveDate,
    pub trading_days_held: Option<i64>,
    pub days_since_last_sell: Option<i64>,
    pub cfg: &'a RuleCfg,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Buy { multiplier: f64, why: String },
    Sell { risk: bool, why: String },
    Remind { why: String },
    Hold(String),
    Idle(String),
}

impl Action {
    pub fn key(&self) -> &'static str {
        match self {
            Action::Buy { .. } => "buy",
            Action::Sell { risk: true, .. } => "risk_sell",
            Action::Sell { .. } => "sell",
            Action::Remind { .. } => "remind",
            Action::Hold(_) => "hold",
            Action::Idle(_) => "idle",
        }
    }
}

pub fn decide(input: &RuleInput) -> Action {
    let cfg = input.cfg;
    if let Some(h) = input.held {
        if let Some(event) = &input.ai_force_sell {
            let why = format!("AI 重大利空:{event}");
            // 实盘有仓:风险保护卖出(不论是否本策略买入);只有本策略模拟盘仓位:普通卖出
            return if h.real_qty > 0 {
                Action::Sell { risk: true, why }
            } else if h.calibrated {
                Action::Sell { risk: false, why }
            } else {
                Action::Remind { why }
            };
        }
        let in_min_hold = h.calibrated
            && input
                .trading_days_held
                .is_some_and(|d| d < cfg.min_hold_days);
        let mut why = Vec::new();
        if input.trend_break {
            why.push("趋势破位(连续 2 日收于 MA20 下且 MA20 拐头)".to_string());
        }
        if !in_min_hold {
            if input.pct <= cfg.sell_pct {
                why.push(format!(
                    "综合分走弱(样本分位 {:.0}%,卖出线 {:.0}%)",
                    input.pct * 100.0,
                    cfg.sell_pct * 100.0
                ));
            }
            if h.calibrated && !h.buy_drivers.is_empty() {
                let drivers: Vec<FactorId> = h.buy_drivers.iter().take(2).copied().collect();
                let decayed = drivers.iter().all(|id| {
                    input
                        .scored
                        .contributions
                        .iter()
                        .find(|c| c.id == *id)
                        .is_some_and(|c| c.z * c.weight.signum() < 0.0)
                });
                if decayed {
                    let names: Vec<&str> = drivers.iter().map(|d| d.label_zh()).collect();
                    why.push(format!("买入逻辑失效({} 已转负)", names.join("、")));
                }
            }
        }
        if why.is_empty() {
            return Action::Hold(if in_min_hold {
                format!("持有中(未满最短持有 {} 日)", cfg.min_hold_days)
            } else {
                "持有中,未触发卖出条件".to_string()
            });
        }
        let why = why.join(";");
        return if h.calibrated {
            Action::Sell { risk: false, why }
        } else {
            Action::Remind { why }
        };
    }
    if input
        .days_since_last_sell
        .is_some_and(|d| d < cfg.rebuy_cooldown_days)
    {
        return Action::Idle(format!(
            "卖出后冷却({} 个交易日内不再买入)",
            cfg.rebuy_cooldown_days
        ));
    }
    if !input.veto.reasons.is_empty() {
        return Action::Idle(format!("否决:{}", input.veto.reasons.join(";")));
    }
    if input.pct < cfg.buy_pct {
        return Action::Idle(format!(
            "综合分未达买入线(样本分位 {:.0}%)",
            input.pct * 100.0
        ));
    }
    if input.regime == Regime::Defense
        && input.scored.score < input.buy_score_th + cfg.defense_boost * input.sample_sd
    {
        return Action::Idle("大盘防守档,综合分未达加强阈值".to_string());
    }
    Action::Buy {
        multiplier: input.regime.multiplier(),
        why: format!(
            "综合分进入样本前 {:.0}%",
            ((1.0 - input.pct) * 100.0).max(1.0)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stock::factor::compute::tests::bars_from;
    use crate::stock::factor::score::Contribution;

    fn d() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, 30).unwrap()
    }

    fn scored(score: f64, zs: &[(FactorId, f64)]) -> Scored {
        Scored {
            score,
            contributions: zs
                .iter()
                .map(|(id, z)| Contribution {
                    id: *id,
                    raw: 0.0,
                    z: *z,
                    weight: 0.1,
                    contrib: 0.1 * z,
                })
                .collect(),
            missing: vec![],
        }
    }

    fn holding(calibrated: bool) -> Holding {
        Holding {
            qty: 1000,
            real_qty: if calibrated { 1000 } else { 0 },
            last_buy_date: None,
            buy_drivers: vec![FactorId::Mom60x5, FactorId::Flow10],
            calibrated,
            hint: String::new(),
        }
    }

    struct Case {
        s: Scored,
        pct: f64,
        regime: Regime,
        held: Option<Holding>,
        veto: Veto,
        force: Option<String>,
        tb: bool,
        days_held: Option<i64>,
        since_sell: Option<i64>,
    }

    impl Case {
        fn new(pct: f64) -> Self {
            Case {
                s: scored(1.0, &[(FactorId::Mom60x5, 1.0), (FactorId::Flow10, 1.0)]),
                pct,
                regime: Regime::Neutral,
                held: None,
                veto: Veto::default(),
                force: None,
                tb: false,
                days_held: Some(20),
                since_sell: None,
            }
        }
        fn run(&self) -> Action {
            let cfg = RuleCfg::default();
            decide(&RuleInput {
                scored: &self.s,
                pct: self.pct,
                regime: self.regime,
                sample_sd: 1.0,
                buy_score_th: 1.0,
                held: self.held.as_ref(),
                veto: &self.veto,
                ai_force_sell: self.force.clone(),
                trend_break: self.tb,
                today: d(),
                trading_days_held: self.days_held,
                days_since_last_sell: self.since_sell,
                cfg: &cfg,
            })
        }
    }

    #[test]
    fn trend_break_needs_two_closes() {
        let mut c: Vec<f64> = (0..40).map(|i| 10.0 + i as f64 * 0.1).collect();
        // 先走弱让 MA20 拐头
        for i in 0..10 {
            c.push(13.9 - i as f64 * 0.2);
        }
        let mut last_only = c.clone();
        last_only.push(20.0);
        assert!(trend_break(&bars_from(&c)));
        assert!(!trend_break(&bars_from(&last_only)));
        assert!(!trend_break(&bars_from(&[10.0; 10])));
    }

    #[test]
    fn plain_buy_on_high_pct() {
        match Case::new(0.95).run() {
            Action::Buy { multiplier, .. } => assert_eq!(multiplier, 0.6),
            a => panic!("{a:?}"),
        }
    }

    #[test]
    fn force_sell_on_calibrated_holding_is_risk_sell() {
        let mut c = Case::new(0.95);
        c.held = Some(holding(true));
        c.force = Some("立案调查".into());
        c.days_held = Some(1);
        assert!(matches!(c.run(), Action::Sell { risk: true, .. }));
    }

    #[test]
    fn force_sell_on_real_holding_not_owned_is_risk_sell() {
        let mut c = Case::new(0.95);
        let mut h = holding(false);
        h.real_qty = 500;
        c.held = Some(h);
        c.force = Some("立案调查".into());
        assert!(matches!(c.run(), Action::Sell { risk: true, .. }));
    }

    #[test]
    fn force_sell_on_paper_only_position_is_plain_sell() {
        let mut c = Case::new(0.95);
        let mut h = holding(true);
        h.real_qty = 0;
        c.held = Some(h);
        c.force = Some("立案调查".into());
        assert!(matches!(c.run(), Action::Sell { risk: false, .. }));
    }

    #[test]
    fn force_sell_on_push_only_holding_is_remind() {
        let mut c = Case::new(0.95);
        c.held = Some(holding(false));
        c.force = Some("立案调查".into());
        assert!(matches!(c.run(), Action::Remind { .. }));
    }

    #[test]
    fn min_hold_blocks_score_sell_but_not_trend_break() {
        let mut c = Case::new(0.1);
        c.held = Some(holding(true));
        c.days_held = Some(2);
        assert!(matches!(c.run(), Action::Hold(_)));
        c.tb = true;
        assert!(matches!(c.run(), Action::Sell { risk: false, .. }));
    }

    #[test]
    fn driver_decay_triggers_sell() {
        let mut c = Case::new(0.6);
        c.s = scored(0.2, &[(FactorId::Mom60x5, -0.5), (FactorId::Flow10, -0.1)]);
        c.held = Some(holding(true));
        assert!(matches!(c.run(), Action::Sell { risk: false, .. }));
    }

    #[test]
    fn push_only_holding_ignores_driver_decay() {
        let mut c = Case::new(0.6);
        c.s = scored(0.2, &[(FactorId::Mom60x5, -0.5), (FactorId::Flow10, -0.1)]);
        c.held = Some(holding(false));
        assert!(matches!(c.run(), Action::Hold(_)));
        c.pct = 0.1;
        assert!(matches!(c.run(), Action::Remind { .. }));
    }

    #[test]
    fn hysteresis_band_holds() {
        let mut c = Case::new(0.5);
        c.held = Some(holding(true));
        assert!(matches!(c.run(), Action::Hold(_)));
    }

    #[test]
    fn veto_blocks_buy() {
        let mut c = Case::new(0.99);
        c.veto.reasons.push("ST".into());
        match c.run() {
            Action::Idle(why) => assert!(why.contains("ST")),
            a => panic!("{a:?}"),
        }
    }

    #[test]
    fn rebuy_cooldown_blocks_buy() {
        let mut c = Case::new(0.99);
        c.since_sell = Some(3);
        assert!(matches!(c.run(), Action::Idle(_)));
        c.since_sell = Some(10);
        assert!(matches!(c.run(), Action::Buy { .. }));
    }

    #[test]
    fn defense_requires_boost() {
        let mut c = Case::new(0.95);
        c.regime = Regime::Defense;
        assert!(matches!(c.run(), Action::Idle(_)));
        c.s.score = 1.6;
        assert!(matches!(c.run(), Action::Buy { .. }));
    }
}
