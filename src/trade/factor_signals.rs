//! 多因子编排:收盘后对每个用户的核心池打分 → 计划表(次日开盘经 `daily_signals::emit_due`
//! 发出);开盘前 AI 利空复核;月度 IC 定权。所有 IO 经 `FactorData` 注入。
//! 设计见 docs/superpowers/specs/2026-10-31-multi-factor-signal-design.md

use crate::ai::AiConfig;
use crate::event::Direction;
use crate::stock::data::StockBar;
use crate::stock::factor::ai_judge::{self, MarketVerdict, StockVerdict};
use crate::stock::factor::ic::{self, IcStat};
use crate::stock::factor::news::{self, NewsItem};
use crate::stock::factor::regime::{self, RegimeView};
use crate::stock::factor::render::{self, ReasonInput};
use crate::stock::factor::rules::{self, Action, Holding, RuleInput, Veto};
use crate::stock::factor::score::{self, Contribution, FactorStat, Scored, Weights};
use crate::stock::factor::{compute, FactorId, FactorValues};
use crate::trade::config::FactorCfg;
use crate::trade::factor_store::{self, FactorScoreRow};
use crate::trade::model::{Account, StrategyDef, StrategyStatus, DATE_FMT};
use crate::trade::plans::{self, NewPlan, PlanStatus};
use crate::trade::{calendar, store};
use anyhow::{anyhow, Result};
use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct UniverseRow {
    pub code: String,
    pub name: String,
    pub market_cap: Option<f64>,
    pub pe_ttm: Option<f64>,
    pub pb: Option<f64>,
    pub industry: Option<String>,
}

/// 全部外部 IO 的注入点。实现负责缓存与限速。
pub trait FactorData {
    fn universe(&mut self) -> Result<Vec<UniverseRow>>;
    /// 后复权日 K(样本与核心池共用)
    fn bars(&mut self, code: &str) -> Result<Vec<StockBar>>;
    /// 指数日 K("000300"、"000852")
    fn index_bars(&mut self, code: &str) -> Result<Vec<StockBar>>;
    /// 10 日主力净流入 / 成交额
    fn flow10(&mut self, code: &str) -> Result<Option<f64>>;
    /// 最近年报 (ROE %, 归母净利同比 %)
    fn fundamentals(&mut self, code: &str) -> Result<(Option<f64>, Option<f64>)>;
    fn announcements(&mut self, code: &str) -> Result<Vec<NewsItem>>;
    fn flash(&mut self) -> Result<Vec<NewsItem>>;
    fn ai(&mut self, cfg: &AiConfig, system: &str, user: &str) -> Result<String>;
    /// 规则否决原因(ST、上市不足 60 日、解禁、减持预披露等)
    fn risk_flags(&mut self, code: &str) -> Result<Vec<String>>;
    /// 当前真实时刻(开盘前复核用来判断截止);None 表示沿用调用方传入的时刻
    fn now(&mut self) -> Option<NaiveDateTime> {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CorePool {
    pub codes: Vec<String>,
    pub held: HashMap<String, Holding>,
}

/// 跨轮次状态(不落库;计划表唯一键与 AI 缓存保证重启后幂等)。
#[derive(Default)]
pub struct FactorState {
    pub done_for: Option<NaiveDate>,
    pub last_attempt: Option<NaiveDateTime>,
    pub(crate) market: Option<MarketCtx>,
}

/// 当日全局市场上下文(与用户无关,各用户共用)。
pub(crate) struct MarketCtx {
    pub day: NaiveDate,
    stats: HashMap<FactorId, FactorStat>,
    /// (指数名, 日 K)
    weights: Weights,
    /// 样本综合分(升序)
    sample_scores: Vec<f64>,
    sample_sd: f64,
    index: Vec<(&'static str, Vec<StockBar>)>,
    breadth: Vec<f64>,
    amount_ratio: Option<f64>,
    base: RegimeView,
    universe: HashMap<String, UniverseRow>,
    industry_rs: HashMap<String, f64>,
    industries: Vec<String>,
    flash: Vec<NewsItem>,
}

/// 入库的权重:带符号权重 + 当时生效的 AI 权重上限。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredWeights {
    pub w: Weights,
    pub ai_cap: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Candidate {
    pub code: String,
    pub name: String,
    pub score: f64,
    pub pct: f64,
    /// 主要入选因子(中文名)
    pub drivers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CloseReport {
    pub skipped_closed: bool,
    /// 没有观察期 / 已准入的多因子策略:什么都没算
    pub no_targets: bool,
    pub planned: usize,
    pub idle: usize,
    pub pending: usize,
    /// (user_id, 标题, 正文)
    pub reminders: Vec<(i64, String, String)>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PreopenReport {
    pub ran: bool,
    pub vetoed: usize,
    pub risk_sells: usize,
    pub reminders: Vec<(i64, String, String)>,
    pub errors: Vec<String>,
}

/// 沪深 A 股 6 位代码(北交所等其余代码排除)。
fn is_a_share(code: &str) -> bool {
    code.len() == 6
        && code.bytes().all(|b| b.is_ascii_digit())
        && matches!(code.as_bytes()[0], b'0' | b'3' | b'6')
}

/// 核心池与持仓。能自动出卖出工单的只有**本策略买入的仓位**(闸门按 `strategy_net_qty`
/// 限制可卖量):观察期看模拟盘、准入后看实盘(模拟盘同样计入)。其余实盘持仓与只在推送设置
/// 登记的持仓卖出条件成立时只发提醒;AI 重大利空对所有实盘持仓走风险卖出。
pub fn core_pool(conn: &Connection, user_id: i64, strategy: &StrategyDef) -> Result<CorePool> {
    use crate::trade::admission::stats::strategy_net_qty;
    let drivers_of = |code: &str| -> Result<Vec<FactorId>> {
        Ok(
            factor_store::latest_buy_drivers(conn, user_id, strategy.id, code)?
                .iter()
                .filter_map(|k| FactorId::from_key(k))
                .collect(),
        )
    };
    let admitted = strategy.status == StrategyStatus::Admitted;
    let mut held: HashMap<String, Holding> = HashMap::new();
    for p in store::list_positions(conn, user_id, Account::Real)? {
        if p.qty == 0 || !is_a_share(&p.code) {
            continue;
        }
        let own = if admitted {
            strategy_net_qty(conn, user_id, strategy.id, Account::Real, &p.code)?
        } else {
            0
        };
        held.insert(
            p.code.clone(),
            Holding {
                qty: own,
                real_qty: p.qty,
                last_buy_date: p.last_buy_date,
                buy_drivers: drivers_of(&p.code)?,
                calibrated: own > 0,
                hint: if own > 0 {
                    String::new()
                } else {
                    render::HINT_NOT_OWNED.to_string()
                },
            },
        );
    }
    for p in store::list_positions(conn, user_id, Account::Paper)? {
        if p.qty == 0 || !is_a_share(&p.code) {
            continue;
        }
        let own = strategy_net_qty(conn, user_id, strategy.id, Account::Paper, &p.code)?;
        if own == 0 {
            continue;
        }
        match held.get_mut(&p.code) {
            Some(h) if h.calibrated => {}
            Some(h) => {
                h.qty = own;
                h.last_buy_date = p.last_buy_date;
                h.calibrated = true;
                h.hint.clear();
            }
            None => {
                held.insert(
                    p.code.clone(),
                    Holding {
                        qty: own,
                        real_qty: 0,
                        last_buy_date: p.last_buy_date,
                        buy_drivers: drivers_of(&p.code)?,
                        calibrated: true,
                        hint: String::new(),
                    },
                );
            }
        }
    }
    let mut codes: Vec<String> = held.keys().cloned().collect();
    if let Some(push) = crate::push::store::get(conn, user_id)? {
        for h in &push.stocks {
            let code = h.code.trim().to_string();
            if !is_a_share(&code) {
                continue;
            }
            held.entry(code.clone()).or_insert(Holding {
                qty: 0,
                real_qty: 0,
                last_buy_date: None,
                buy_drivers: Vec::new(),
                calibrated: false,
                hint: render::HINT_PUSH_ONLY.to_string(),
            });
            codes.push(code);
        }
        codes.extend(
            push.diagnose_stocks
                .iter()
                .chain(push.realtime_watch_stocks.iter())
                .map(|c| c.trim().to_string()),
        );
    }
    codes.extend(strategy.pool.iter().cloned());
    codes.retain(|c| is_a_share(c));
    codes.sort();
    codes.dedup();
    Ok(CorePool { codes, held })
}

fn hm(h: u32, m: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(h, m, 0).expect("配置已校验时刻合法")
}

/// 观察期 / 已准入的多因子策略,按用户分组。
fn factor_strategies(conn: &Connection) -> Result<Vec<(i64, Vec<StrategyDef>)>> {
    let mut out = Vec::new();
    for uid in store::users_with_strategies(conn)? {
        let v: Vec<StrategyDef> = store::list_strategies(conn, uid)?
            .into_iter()
            .filter(|s| {
                s.kind == "factor"
                    && matches!(s.status, StrategyStatus::Paper | StrategyStatus::Admitted)
            })
            .collect();
        if !v.is_empty() {
            out.push((uid, v));
        }
    }
    Ok(out)
}

fn user_ai(conn: &Connection, user_id: i64) -> Result<Option<AiConfig>> {
    Ok(crate::push::store::get(conn, user_id)?
        .and_then(|p| p.ai)
        .filter(|a| a.enabled && !a.api_key.trim().is_empty()))
}

fn load_weights(conn: &Connection, cfg: &FactorCfg) -> Weights {
    let (mut w, cap) = match factor_store::latest_weights(conn)
        .ok()
        .flatten()
        .and_then(|(_, j, _)| serde_json::from_str::<StoredWeights>(&j).ok())
    {
        Some(sw) => (sw.w, sw.ai_cap),
        None => (Weights::default_prior(), cfg.ai_weight_cap),
    };
    ic::cap_ai(&mut w, cap);
    w
}

fn quantile_sorted(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    sorted[((sorted.len() - 1) as f64 * q.clamp(0.0, 1.0)).round() as usize]
}

fn r20(bars: &[StockBar]) -> Option<f64> {
    let n = bars.len();
    (n >= 21).then(|| bars[n - 1].adj_close / bars[n - 21].adj_close - 1.0)
}

/// 全局样本:市值前 N 只、当日已有 K 线的沪深 A 股,打分并定出大盘环境与初筛候选。
fn build_market(
    conn: &Connection,
    data: &mut dyn FactorData,
    cfg: &FactorCfg,
    now: NaiveDateTime,
) -> Result<MarketCtx> {
    let today = now.date();
    // 先看指数:当日 K 线还没出来(休市或行情未落定)就不去逐只抓 800 只样本,
    // 否则每轮重试都要全量联网,有被封风险
    let hs300 = data.index_bars("000300")?;
    if hs300.last().map(|b| b.date) != Some(today) {
        return Err(anyhow!(
            "指数当日 K 线未更新(休市或行情未落定),暂不抓取样本"
        ));
    }
    let universe: HashMap<String, UniverseRow> = data
        .universe()?
        .into_iter()
        .filter(|r| is_a_share(&r.code))
        .map(|r| (r.code.clone(), r))
        .collect();
    let mut ranked: Vec<&UniverseRow> = universe
        .values()
        .filter(|r| !r.name.contains("ST") && r.market_cap.is_some())
        .collect();
    ranked.sort_by(|a, b| {
        b.market_cap
            .unwrap_or(0.0)
            .total_cmp(&a.market_cap.unwrap_or(0.0))
            .then(a.code.cmp(&b.code))
    });
    ranked.truncate(cfg.sample_size);
    let mut sample_bars: Vec<(String, Vec<StockBar>)> = Vec::new();
    for r in &ranked {
        if let Ok(b) = data.bars(&r.code) {
            if b.last().map(|x| x.date) == Some(today) {
                sample_bars.push((r.code.clone(), b));
            }
        }
    }
    if sample_bars.len() < score::MIN_SAMPLE {
        return Err(anyhow!(
            "样本当日 K 线不足({} 只),行情可能尚未更新",
            sample_bars.len()
        ));
    }
    // 行业强度:同业 20 日平均收益 − 样本整体 20 日平均收益
    let mut by_ind: HashMap<String, Vec<f64>> = HashMap::new();
    let mut all = Vec::new();
    for (code, b) in &sample_bars {
        if let (Some(r), Some(ind)) = (r20(b), universe[code].industry.clone()) {
            by_ind.entry(ind).or_default().push(r);
            all.push(r);
        }
    }
    let overall = if all.is_empty() {
        0.0
    } else {
        all.iter().sum::<f64>() / all.len() as f64
    };
    let industry_rs: HashMap<String, f64> = by_ind
        .iter()
        .filter(|(_, v)| v.len() >= 2)
        .map(|(k, v)| (k.clone(), v.iter().sum::<f64>() / v.len() as f64 - overall))
        .collect();
    let mut industries: Vec<String> = by_ind.keys().cloned().collect();
    industries.sort();

    let sample: Vec<(String, FactorValues)> = sample_bars
        .iter()
        .map(|(code, b)| {
            let u = &universe[code];
            let mut v = compute::bar_factors(b);
            v.extend(compute::valuation_factors(u.pe_ttm, u.pb));
            if let Some(x) = u.industry.as_ref().and_then(|i| industry_rs.get(i)) {
                v.insert(FactorId::IndustryRs, *x);
            }
            (code.clone(), v)
        })
        .collect();
    let stats = score::zscores(&sample);
    let weights = load_weights(conn, cfg);
    let scored: Vec<(String, Scored)> = sample
        .iter()
        .map(|(c, v)| (c.clone(), score::composite(v, &stats, &weights)))
        .collect();
    let mut sample_scores: Vec<f64> = scored.iter().map(|(_, s)| s.score).collect();
    sample_scores.sort_by(|a, b| a.total_cmp(b));
    let mean = sample_scores.iter().sum::<f64>() / sample_scores.len() as f64;
    let sample_sd = (sample_scores
        .iter()
        .map(|x| (x - mean).powi(2))
        .sum::<f64>()
        / sample_scores.len() as f64)
        .sqrt();

    // 大盘环境
    let mut notes = Vec::new();
    let mut index = Vec::new();
    index.push(("沪深300", hs300));
    match data.index_bars("000852") {
        Ok(b) => index.push(("中证1000", b)),
        Err(e) => notes.push(format!("指数 000852 行情缺失: {e:#}")),
    }
    let refs: Vec<&[StockBar]> = sample_bars.iter().map(|(_, b)| b.as_slice()).collect();
    let breadth = regime::breadth(&refs);
    let amount_ratio = amount_ratio(&sample_bars, today);
    let idx_refs: Vec<(&str, &[StockBar])> =
        index.iter().map(|(n, b)| (*n, b.as_slice())).collect();
    let mut base = regime::assess(&idx_refs, &breadth, amount_ratio, None);
    base.notes.splice(0..0, notes);
    let flash = data.flash().unwrap_or_else(|e| {
        base.notes.push(format!("快讯抓取失败: {e:#}"));
        Vec::new()
    });

    // 初筛候选:样本内综合分最高、无规则否决的前 N 只
    let mut order: Vec<&(String, Scored)> = scored.iter().collect();
    order.sort_by(|a, b| b.1.score.total_cmp(&a.1.score));
    let mut candidates = Vec::new();
    for (code, sc) in order.into_iter().take(cfg.screen_top_n * 2) {
        if candidates.len() >= cfg.screen_top_n {
            break;
        }
        if !data.risk_flags(code).map(|f| f.is_empty()).unwrap_or(false) {
            continue;
        }
        candidates.push(Candidate {
            code: code.clone(),
            name: universe[code].name.clone(),
            score: sc.score,
            pct: score::percentile(&sample_scores, sc.score),
            drivers: favorable(sc, 2)
                .iter()
                .map(|c| c.id.label_zh().to_string())
                .collect(),
        });
    }
    factor_store::put_market(
        conn,
        &factor_store::MarketRow {
            day: today,
            regime: base.regime.as_str().to_string(),
            notes: serde_json::to_string(&base.notes)?,
            candidates: serde_json::to_string(&candidates)?,
        },
        now,
    )?;
    Ok(MarketCtx {
        day: today,
        stats,
        weights,
        sample_scores,
        sample_sd,
        index,
        breadth,
        amount_ratio,
        base,
        universe,
        industry_rs,
        industries,
        flash,
    })
}

/// 样本当日成交额相对前 20 日均值。
fn amount_ratio(sample: &[(String, Vec<StockBar>)], today: NaiveDate) -> Option<f64> {
    let mut by_day: std::collections::BTreeMap<NaiveDate, f64> = Default::default();
    for (_, b) in sample {
        for x in b.iter().rev().take(21) {
            *by_day.entry(x.date).or_default() += x.volume * x.close;
        }
    }
    let today_amt = *by_day.get(&today)?;
    let prev: Vec<f64> = by_day
        .range(..today)
        .rev()
        .take(20)
        .map(|(_, v)| *v)
        .collect();
    if prev.len() < 10 {
        return None;
    }
    let base = prev.iter().sum::<f64>() / prev.len() as f64;
    (base > 0.0).then(|| today_amt / base)
}

fn favor(c: &Contribution) -> f64 {
    c.z * c.weight.signum()
}

fn favorable(s: &Scored, n: usize) -> Vec<&Contribution> {
    let mut v: Vec<&Contribution> = s.contributions.iter().filter(|c| favor(c) > 0.0).collect();
    v.sort_by(|a, b| b.contrib.abs().total_cmp(&a.contrib.abs()));
    v.truncate(n);
    v
}

/// 当日该用户的市场层 AI 研判(缓存;超限 / 失败返回 None)。
fn market_ai(
    conn: &Connection,
    data: &mut dyn FactorData,
    cfg: &FactorCfg,
    user_id: i64,
    ai: &AiConfig,
    ctx: &MarketCtx,
    now: NaiveDateTime,
) -> Result<Option<MarketVerdict>> {
    let today = now.date();
    if let Some(j) = factor_store::get_ai(conn, user_id, today, "market", "close")? {
        return Ok(serde_json::from_str(&j).unwrap_or(None));
    }
    if ctx.flash.is_empty() || factor_store::ai_calls_on(conn, user_id, today)? >= cfg.ai_daily_cap
    {
        return Ok(None);
    }
    let items: Vec<NewsItem> = ctx.flash.iter().take(80).cloned().collect();
    let (sys, user) = ai_judge::market_prompt(&items, &ctx.industries);
    let v = data
        .ai(ai, &sys, &user)
        .ok()
        .and_then(|reply| ai_judge::parse_market(&reply, &items, &ctx.industries));
    factor_store::put_ai(
        conn,
        user_id,
        today,
        "market",
        "close",
        &serde_json::to_string(&v)?,
        now,
    )?;
    Ok(v)
}

/// 个股 AI 研判:(结论, 未参与原因)。按 (用户, 日, 代码, 阶段) 缓存,失败也落缓存并计入调用数。
#[allow(clippy::too_many_arguments)]
fn stock_ai(
    conn: &Connection,
    data: &mut dyn FactorData,
    cfg: &FactorCfg,
    user_id: i64,
    ai: Option<&AiConfig>,
    code: &str,
    name: &str,
    items: &[NewsItem],
    phase: &str,
    now: NaiveDateTime,
) -> Result<(Option<StockVerdict>, Option<String>)> {
    let Some(ai) = ai else {
        return Ok((None, Some("未配置 AI".into())));
    };
    let today = now.date();
    if let Some(j) = factor_store::get_ai(conn, user_id, today, code, phase)? {
        return Ok((serde_json::from_str(&j).ok(), None));
    }
    if items.is_empty() {
        return Ok((None, Some("近期无相关公告与快讯".into())));
    }
    if factor_store::ai_calls_on(conn, user_id, today)? >= cfg.ai_daily_cap {
        return Ok((None, Some("今日 AI 调用已达上限".into())));
    }
    let (sys, user) = ai_judge::stock_prompt(code, name, items);
    let v = match data.ai(ai, &sys, &user) {
        Ok(reply) => ai_judge::parse_stock(&reply, items),
        Err(e) => StockVerdict::void(&format!("调用失败:{e:#}")),
    };
    factor_store::put_ai(
        conn,
        user_id,
        today,
        code,
        phase,
        &serde_json::to_string(&v)?,
        now,
    )?;
    Ok((Some(v), None))
}

/// 个股新闻:`after` 之后的公告 + 提及该股的快讯,按时间倒序最多 15 条。
fn stock_items(
    data: &mut dyn FactorData,
    flash: &[NewsItem],
    code: &str,
    after: NaiveDateTime,
) -> Vec<NewsItem> {
    let mut items = news::since(&data.announcements(code).unwrap_or_default(), after);
    items.extend(
        flash
            .iter()
            .filter(|n| n.time > after && n.codes.iter().any(|c| c == code))
            .cloned(),
    );
    items.sort_by_key(|n| std::cmp::Reverse(n.time));
    items.truncate(15);
    items
}

fn evidence_titles(v: Option<&StockVerdict>, items: &[NewsItem]) -> Vec<String> {
    v.map(|v| {
        v.evidence
            .iter()
            .filter_map(|id| items.iter().find(|n| &n.id == id).map(|n| n.title.clone()))
            .collect()
    })
    .unwrap_or_default()
}

enum Outcome {
    Planned,
    Idle,
    Pending,
    Remind(String, String),
}

struct UserCtx<'a> {
    user_id: i64,
    strategy: &'a StrategyDef,
    pool: &'a CorePool,
    ai: Option<&'a AiConfig>,
    market: Option<&'a MarketVerdict>,
    regime: &'a RegimeView,
}

fn trading_days_since(conn: &Connection, from: NaiveDate, today: NaiveDate) -> Result<i64> {
    Ok((calendar::trading_days_between(conn, from, today)? - 1).max(0))
}

fn last_real_sell(conn: &Connection, user_id: i64, code: &str) -> Result<Option<NaiveDate>> {
    let s: Option<String> = conn
        .query_row(
            "SELECT MAX(filled_at) FROM trade_fills
             WHERE user_id = ?1 AND account = 'real' AND code = ?2 AND side = 'sell'",
            rusqlite::params![user_id, code],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    Ok(s.and_then(|s| NaiveDate::parse_from_str(s.get(..10)?, DATE_FMT).ok()))
}

#[allow(clippy::too_many_arguments)]
fn score_code(
    conn: &Connection,
    data: &mut dyn FactorData,
    cfg: &FactorCfg,
    ctx: &MarketCtx,
    u: &UserCtx,
    code: &str,
    now: NaiveDateTime,
    errors: &mut Vec<String>,
) -> Result<Outcome> {
    let today = now.date();
    let s = u.strategy;
    let base = |status: PlanStatus, reason: String| NewPlan {
        user_id: u.user_id,
        strategy_id: s.id,
        version_hash: s.version_hash.clone(),
        code: code.to_string(),
        side: None,
        cash: None,
        basis_date: today,
        reason,
        status,
        risk: false,
    };
    // 过了 no_bar_idle_hour 仍没有当日 K 线(停牌、退市、代码有误或交易日历未自证):
    // 记 idle 收掉,不让单只股票把当天卡成永不完成
    let give_up = now.time() >= hm(cfg.no_bar_idle_hour, 0);
    let bars = match data.bars(code) {
        Ok(b) => b,
        Err(e) => {
            if give_up {
                plans::insert_plan(
                    conn,
                    &base(PlanStatus::Idle, format!("K 线加载失败: {e:#}")),
                    now,
                )?;
                return Ok(Outcome::Idle);
            }
            errors.push(format!("{code} K 线加载失败: {e:#}"));
            return Ok(Outcome::Pending);
        }
    };
    if bars.last().map(|b| b.date) != Some(today) {
        if give_up {
            plans::insert_plan(
                conn,
                &base(PlanStatus::Idle, "当日无 K 线(停牌?)".into()),
                now,
            )?;
            return Ok(Outcome::Idle);
        }
        return Ok(Outcome::Pending);
    }
    let uni = ctx.universe.get(code);
    let name = uni
        .map(|u| u.name.clone())
        .unwrap_or_else(|| code.to_string());
    let industry = uni.and_then(|u| u.industry.clone());

    let mut vals = compute::bar_factors(&bars);
    vals.extend(compute::valuation_factors(
        uni.and_then(|u| u.pe_ttm),
        uni.and_then(|u| u.pb),
    ));
    if let Some(x) = industry.as_ref().and_then(|i| ctx.industry_rs.get(i)) {
        vals.insert(FactorId::IndustryRs, *x);
    }
    if let Ok(Some(f)) = data.flow10(code) {
        vals.insert(FactorId::Flow10, f);
    }
    if let Ok((roe, growth)) = data.fundamentals(code) {
        if let Some(x) = roe {
            vals.insert(FactorId::Roe, x);
        }
        if let Some(x) = growth {
            vals.insert(FactorId::Growth, x);
        }
    }
    if let (Some(m), Some(ind)) = (u.market, industry.as_ref()) {
        if let Some((_, sc)) = m.industries.iter().find(|(n, _)| n == ind) {
            vals.insert(FactorId::Policy, *sc);
        }
    }
    let items = stock_items(data, &ctx.flash, code, now - chrono::Duration::days(3));
    let (verdict, ai_note) = stock_ai(
        conn, data, cfg, u.user_id, u.ai, code, &name, &items, "close", now,
    )?;
    let live = verdict.as_ref().filter(|v| !v.is_void());
    if let Some(v) = live {
        vals.insert(FactorId::AiSentiment, v.sentiment);
    }

    let mut veto = Veto {
        reasons: data.risk_flags(code).unwrap_or_else(|e| {
            errors.push(format!("{code} 风险数据加载失败: {e:#}"));
            Vec::new()
        }),
    };
    if let Some(v) = live.filter(|v| v.veto_buy) {
        veto.reasons
            .push(format!("AI 否决({}):{}", v.event_type, v.summary));
    }
    let scored = score::composite(&vals, &ctx.stats, &ctx.weights);
    let pct = score::percentile(&ctx.sample_scores, scored.score);
    let held = u.pool.held.get(code);
    let trading_days_held = match held.and_then(|h| h.last_buy_date) {
        Some(d) => Some(trading_days_since(conn, d, today)?),
        None => None,
    };
    let days_since_last_sell = match last_real_sell(conn, u.user_id, code)? {
        Some(d) => Some(trading_days_since(conn, d, today)?),
        None => None,
    };
    let rule_cfg = cfg.rule_cfg();
    let action = rules::decide(&RuleInput {
        scored: &scored,
        pct,
        regime: u.regime.regime,
        sample_sd: ctx.sample_sd,
        buy_score_th: quantile_sorted(&ctx.sample_scores, cfg.buy_pct),
        held,
        veto: &veto,
        ai_force_sell: live
            .filter(|v| v.force_sell)
            .map(|v| format!("{}:{}", v.event_type, v.summary)),
        trend_break: rules::trend_break(&bars),
        today,
        trading_days_held,
        days_since_last_sell,
        cfg: &rule_cfg,
    });

    let mut risks = Vec::new();
    for c in &scored.contributions {
        match c.id {
            FactorId::ValuePe if favor(c) < -1.0 => {
                risks.push(format!("估值偏高({})", render::describe(c.id, c.raw)))
            }
            FactorId::Vol20 if favor(c) < -1.5 => {
                risks.push(format!("波动偏大({})", render::describe(c.id, c.raw)))
            }
            _ => {}
        }
    }
    risks.extend(u.regime.notes.iter().cloned());
    let titles = evidence_titles(live, &items);
    let reason = render::plan_reason(
        &ReasonInput {
            action: &action,
            scored: &scored,
            pct,
            regime: u.regime,
            ai: verdict.as_ref(),
            ai_titles: &titles,
            ai_note: ai_note.as_deref(),
            risks: &risks,
        },
        render::MAX_REASON_CHARS,
    );
    let drivers: Vec<&str> = favorable(&scored, 2).iter().map(|c| c.id.key()).collect();
    factor_store::put_factor_score(
        conn,
        &FactorScoreRow {
            user_id: u.user_id,
            strategy_id: s.id,
            code: code.to_string(),
            basis_date: today,
            score: scored.score,
            pct,
            regime: u.regime.regime.as_str().to_string(),
            contributions: serde_json::to_string(&scored)?,
            ai: verdict.as_ref().map(serde_json::to_string).transpose()?,
            drivers: serde_json::to_string(&drivers)?,
            action: action.key().to_string(),
        },
        now,
    )?;
    let out = match &action {
        Action::Buy { multiplier, .. } => {
            plans::insert_plan(
                conn,
                &NewPlan {
                    side: Some(Direction::Buy),
                    cash: Some(cfg.base_cash * multiplier),
                    ..base(PlanStatus::Planned, reason)
                },
                now,
            )?;
            Outcome::Planned
        }
        Action::Sell { risk, .. } => {
            plans::insert_plan(
                conn,
                &NewPlan {
                    side: Some(Direction::Sell),
                    risk: *risk,
                    ..base(PlanStatus::Planned, reason)
                },
                now,
            )?;
            Outcome::Planned
        }
        Action::Remind { why } => {
            plans::insert_plan(conn, &base(PlanStatus::Idle, reason.clone()), now)?;
            // 卖出条件持续成立时只在第一次提醒,不每天刷屏
            if factor_store::prev_action(conn, u.user_id, code, today)?.as_deref() == Some("remind")
            {
                return Ok(Outcome::Idle);
            }
            let hint = held.map_or(render::HINT_PUSH_ONLY, |h| h.hint.as_str());
            let (t, md) = render::reminder(code, &name, why, &reason, hint);
            Outcome::Remind(t, md)
        }
        Action::Hold(_) | Action::Idle(_) => {
            plans::insert_plan(conn, &base(PlanStatus::Idle, reason), now)?;
            Outcome::Idle
        }
    };
    Ok(out)
}

pub fn compute_close(
    conn: &mut Connection,
    data: &mut dyn FactorData,
    cfg: &FactorCfg,
    st: &mut FactorState,
    now: NaiveDateTime,
) -> Result<CloseReport> {
    let today = now.date();
    let mut r = CloseReport::default();
    if !calendar::is_trading_day(conn, today)? {
        r.skipped_closed = true;
        return Ok(r);
    }
    let targets = factor_strategies(conn)?;
    if targets.is_empty() {
        r.no_targets = true;
        return Ok(r);
    }
    if st.market.as_ref().map(|m| m.day) != Some(today) {
        match build_market(conn, data, cfg, now) {
            Ok(m) => st.market = Some(m),
            Err(e) => {
                r.pending += 1;
                r.errors.push(format!("多因子样本计算失败: {e:#}"));
                return Ok(r);
            }
        }
    }
    let ctx = st.market.as_ref().expect("刚刚建好");
    let idx_refs: Vec<(&str, &[StockBar])> =
        ctx.index.iter().map(|(n, b)| (*n, b.as_slice())).collect();
    for (uid, strategies) in targets {
        let ai = user_ai(conn, uid)?;
        let market = match &ai {
            Some(a) => market_ai(conn, data, cfg, uid, a, ctx, now)?,
            None => None,
        };
        let regime = match &market {
            Some(m) => {
                let mut v =
                    regime::assess(&idx_refs, &ctx.breadth, ctx.amount_ratio, Some(m.market));
                v.notes.push(format!("AI 宏观:{}", m.summary));
                v
            }
            None => ctx.base.clone(),
        };
        for s in &strategies {
            let pool = core_pool(conn, uid, s)?;
            let u = UserCtx {
                user_id: uid,
                strategy: s,
                pool: &pool,
                ai: ai.as_ref(),
                market: market.as_ref(),
                regime: &regime,
            };
            for code in &pool.codes {
                if plans::has_plan(conn, s.id, code, today)? {
                    continue;
                }
                match score_code(conn, data, cfg, ctx, &u, code, now, &mut r.errors) {
                    Ok(Outcome::Planned) => r.planned += 1,
                    Ok(Outcome::Idle) => r.idle += 1,
                    Ok(Outcome::Pending) => r.pending += 1,
                    Ok(Outcome::Remind(t, md)) => {
                        r.idle += 1;
                        r.reminders.push((uid, t, md));
                    }
                    Err(e) => {
                        r.pending += 1;
                        r.errors.push(format!("用户 {uid} {code} 打分失败: {e:#}"));
                    }
                }
            }
        }
    }
    Ok(r)
}

fn prev_trading_day(conn: &Connection, day: NaiveDate) -> Result<NaiveDate> {
    let mut d = day - chrono::Duration::days(1);
    for _ in 0..60 {
        if calendar::is_trading_day(conn, d)? {
            return Ok(d);
        }
        d -= chrono::Duration::days(1);
    }
    Err(anyhow!("{day} 之前 60 天内找不到交易日"))
}

const PREOPEN_MARKER: &str = "__preopen__";

/// AI 情绪的历史检验 → AI 权重上限。不足 60 个打分日沿用配置上限。
fn ai_cap_from_history(
    conn: &Connection,
    data: &mut dyn FactorData,
    cfg: &FactorCfg,
) -> Result<f64> {
    let mut stmt =
        conn.prepare("SELECT code, basis_date, ai FROM trade_factor_scores WHERE ai IS NOT NULL")?;
    let rows: Vec<(String, String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let days: std::collections::HashSet<&str> = rows.iter().map(|r| r.1.as_str()).collect();
    if days.len() < 60 {
        return Ok(cfg.ai_weight_cap);
    }
    let mut bars_cache: HashMap<String, Vec<StockBar>> = HashMap::new();
    let (mut xs, mut ys) = (Vec::new(), Vec::new());
    for (code, day, ai) in &rows {
        let Ok(v) = serde_json::from_str::<StockVerdict>(ai) else {
            continue;
        };
        let Ok(day) = NaiveDate::parse_from_str(day, DATE_FMT) else {
            continue;
        };
        if v.is_void() {
            continue;
        }
        let b = bars_cache
            .entry(code.clone())
            .or_insert_with(|| data.bars(code).unwrap_or_default());
        if let Ok(i) = b.binary_search_by_key(&day, |x| x.date) {
            if i + 20 < b.len() {
                xs.push(v.sentiment);
                ys.push(b[i + 20].adj_close / b[i].adj_close - 1.0);
            }
        }
    }
    Ok(match ic::rank_ic(&xs, &ys) {
        Some(x) if x > 0.05 => 0.30,
        Some(x) if x < 0.0 => 0.05,
        _ => cfg.ai_weight_cap,
    })
}

pub fn preopen_check(
    conn: &mut Connection,
    data: &mut dyn FactorData,
    cfg: &FactorCfg,
    now: NaiveDateTime,
) -> Result<PreopenReport> {
    let today = now.date();
    let mut r = PreopenReport::default();
    let t = now.time();
    if t < hm(cfg.preopen_hour, cfg.preopen_minute)
        || t >= hm(9, 15)
        || !calendar::is_trading_day(conn, today)?
    {
        return Ok(r);
    }
    let prev = prev_trading_day(conn, today)?;
    let after = prev.and_time(hm(15, 0));
    let mut flash: Option<Vec<NewsItem>> = None;
    let due = plans::due_plans(conn, today)?;
    for (uid, strategies) in factor_strategies(conn)? {
        if factor_store::get_ai(conn, uid, today, PREOPEN_MARKER, "preopen")?.is_some() {
            continue;
        }
        r.ran = true;
        if let Some(ai) = user_ai(conn, uid)? {
            let s0 = &strategies[0];
            let ids: Vec<i64> = strategies.iter().map(|s| s.id).collect();
            let pool = core_pool(conn, uid, s0)?;
            let mut codes: Vec<String> = due
                .iter()
                .filter(|p| p.user_id == uid && ids.contains(&p.strategy_id))
                .map(|p| p.code.clone())
                .chain(pool.held.keys().cloned())
                .collect();
            codes.sort();
            codes.dedup();
            if flash.is_none() && !codes.is_empty() {
                flash = Some(data.flash().unwrap_or_default());
            }
            let fl = flash.clone().unwrap_or_default();
            let total = codes.len();
            for (i, code) in codes.into_iter().enumerate() {
                // 09:25 起计划就会发出:AI 慢 / 超时把复核拖过 09:20 就停,剩下的不复核
                if data.now().unwrap_or(now).time() >= hm(9, 20) {
                    r.errors.push(format!(
                        "用户 {uid} 开盘前复核到 09:20 截止,剩余 {} 只未复核",
                        total - i
                    ));
                    break;
                }
                let items = stock_items(data, &fl, &code, after);
                if items.is_empty() {
                    continue;
                }
                let (v, _) = stock_ai(
                    conn,
                    data,
                    cfg,
                    uid,
                    Some(&ai),
                    &code,
                    &code,
                    &items,
                    "preopen",
                    now,
                )?;
                let Some(v) = v.filter(|v| !v.is_void() && (v.veto_buy || v.force_sell)) else {
                    continue;
                };
                let why = format!(
                    "开盘前 AI {}({}):{}",
                    if v.force_sell {
                        "重大利空"
                    } else {
                        "否决"
                    },
                    v.event_type,
                    v.summary
                );
                for p in due.iter().filter(|p| {
                    p.user_id == uid
                        && ids.contains(&p.strategy_id)
                        && p.code == code
                        && p.side == Some(Direction::Buy)
                }) {
                    if plans::settle_plan(conn, p.id, PlanStatus::Dropped, &why, now)? {
                        r.vetoed += 1;
                    }
                }
                if !v.force_sell {
                    continue;
                }
                let reason = format!(
                    "- 卖出原因:{why}\n- 依据:{}\n- AI 置信度 {:.1}",
                    evidence_titles(Some(&v), &items).join(" / "),
                    v.confidence
                );
                match pool.held.get(&code) {
                    // AI 重大利空:所有实盘持仓走风险卖出(不论是否本策略买入)
                    Some(h) if h.real_qty > 0 => {
                        let p = NewPlan {
                            user_id: uid,
                            strategy_id: s0.id,
                            version_hash: s0.version_hash.clone(),
                            code: code.clone(),
                            side: Some(Direction::Sell),
                            cash: None,
                            basis_date: prev,
                            reason,
                            status: PlanStatus::Planned,
                            risk: true,
                        };
                        if plans::upsert_risk_sell(conn, &p, now)? {
                            r.risk_sells += 1;
                        }
                    }
                    Some(h) if !h.calibrated => {
                        let (t, md) = render::reminder(&code, &code, &why, &reason, &h.hint);
                        r.reminders.push((uid, t, md));
                    }
                    // 只有本策略模拟盘仓位:收盘打分时按普通卖出处理
                    _ => {}
                }
            }
        }
        factor_store::put_ai(conn, uid, today, PREOPEN_MARKER, "preopen", "done", now)?;
    }
    Ok(r)
}

pub fn refresh_weights(
    conn: &Connection,
    data: &mut dyn FactorData,
    cfg: &FactorCfg,
    now: NaiveDateTime,
) -> Result<bool> {
    let today = now.date();
    if let Some((as_of, _, _)) = factor_store::latest_weights(conn)? {
        if (today - as_of).num_days() < 28 {
            return Ok(false);
        }
    }
    let mut rows: Vec<UniverseRow> = data
        .universe()?
        .into_iter()
        .filter(|r| is_a_share(&r.code) && !r.name.contains("ST"))
        .collect();
    rows.sort_by(|a, b| {
        b.market_cap
            .unwrap_or(0.0)
            .total_cmp(&a.market_cap.unwrap_or(0.0))
    });
    // IC 面板只取市值前 300 只,控制计算量
    rows.truncate(cfg.sample_size.min(300));
    let sample: Vec<(String, Vec<StockBar>)> = rows
        .iter()
        .filter_map(|r| data.bars(&r.code).ok().map(|b| (r.code.clone(), b)))
        .collect();
    let stats = ic::panel_ic(&sample, 20, 5, 250);
    let mut w = ic::derive_weights(&Weights::default_prior(), &stats, 0.2);
    let ai_cap = ai_cap_from_history(conn, data, cfg)?;
    // 达标放宽时把 AI 权重提到上限;否则只封顶
    if ai_cap > cfg.ai_weight_cap {
        ic::set_ai(&mut w, ai_cap);
    } else {
        ic::cap_ai(&mut w, ai_cap);
    }
    let stats_json: std::collections::BTreeMap<&str, IcStat> =
        stats.iter().map(|(k, v)| (k.key(), *v)).collect();
    factor_store::put_weights(
        conn,
        today,
        &serde_json::to_string(&StoredWeights { w, ai_cap })?,
        &serde_json::to_string(&stats_json)?,
        now,
    )?;
    Ok(true)
}

/// 收盘计算完成后给用户的「多因子收盘结论」:大盘档位、AI 宏观、次日计划、初筛候选。
/// 当日无全局结论时返回 None。
const DIGEST_MARKER: &str = "__digest__";

/// 取当天的收盘结论并记为已发送;已发送过(含重启前)返回 None。
pub fn take_digest(
    conn: &Connection,
    user_id: i64,
    day: NaiveDate,
    now: NaiveDateTime,
) -> Result<Option<(String, String)>> {
    if factor_store::get_ai(conn, user_id, day, DIGEST_MARKER, "close")?.is_some() {
        return Ok(None);
    }
    let d = digest(conn, user_id, day)?;
    if d.is_some() {
        factor_store::put_ai(conn, user_id, day, DIGEST_MARKER, "close", "sent", now)?;
    }
    Ok(d)
}

pub fn digest(conn: &Connection, user_id: i64, day: NaiveDate) -> Result<Option<(String, String)>> {
    let Some(m) = factor_store::get_market(conn, day)? else {
        return Ok(None);
    };
    let title = format!("多因子收盘结论 {day}");
    let mut md = format!("### {title}\n\n");
    let regime = regime::Regime::parse(&m.regime).unwrap_or(regime::Regime::Neutral);
    md.push_str(&format!(
        "- 大盘:{}(仓位系数 {:.1})\n",
        regime.label_zh(),
        regime.multiplier()
    ));
    let notes: Vec<String> = serde_json::from_str(&m.notes).unwrap_or_default();
    for n in notes.iter().take(5) {
        md.push_str(&format!("  · {n}\n"));
    }
    if let Some(j) = factor_store::get_ai(conn, user_id, day, "market", "close")? {
        if let Ok(Some(v)) = serde_json::from_str::<Option<MarketVerdict>>(&j) {
            md.push_str(&format!(
                "- AI 宏观政策:{}(评分 {:+.1})\n",
                v.summary, v.market
            ));
            if !v.industries.is_empty() {
                let inds: Vec<String> = v
                    .industries
                    .iter()
                    .take(6)
                    .map(|(n, s)| format!("{n} {s:+.1}"))
                    .collect();
                md.push_str(&format!("  · 行业政策:{}\n", inds.join("、")));
            }
        }
    }
    let mut stmt = conn.prepare(
        "SELECT p.code, p.side, p.risk FROM trade_strategy_plans p
         JOIN trade_strategies s ON s.id = p.strategy_id
         WHERE p.user_id = ?1 AND p.basis_date = ?2 AND p.status = 'planned' AND s.kind = 'factor'
         ORDER BY p.side, p.code",
    )?;
    let plans: Vec<(String, Option<String>, bool)> = stmt
        .query_map(
            rusqlite::params![user_id, day.format(DATE_FMT).to_string()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?
        .collect::<rusqlite::Result<_>>()?;
    if plans.is_empty() {
        md.push_str("- 次日计划:无\n");
    } else {
        md.push_str("- 次日计划(开盘后经风控生成工单):\n");
        for (code, side, risk) in &plans {
            let label = match (side.as_deref(), risk) {
                (Some("sell"), true) => "风险卖出",
                (Some("sell"), false) => "卖出",
                _ => "买入",
            };
            md.push_str(&format!("  · {label} {code}\n"));
        }
    }
    let cands: Vec<Candidate> = serde_json::from_str(&m.candidates).unwrap_or_default();
    if !cands.is_empty() {
        md.push_str("- 初筛候选(样本内综合分最高,加入自选后次日进入核心池):\n");
        for c in cands.iter().take(10) {
            md.push_str(&format!(
                "  · {} {}(样本前 {:.0}%;{})\n",
                c.code,
                c.name,
                ((1.0 - c.pct) * 100.0).max(1.0),
                c.drivers.join("、")
            ));
        }
    }
    md.push_str("\n> 以上为多因子模型的打分结果,不构成投资建议。\n");
    Ok(Some((title, md)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Direction;
    use crate::stock::factor::news::NewsKind;
    use crate::trade::admission::state;
    use crate::trade::model::{Account, NewStrategy, Position};
    use crate::trade::plans::{self, PlanStatus};
    use crate::trade::{calendar, factor_store, store};
    use chrono::Datelike;
    use std::collections::HashSet;

    fn d(m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, day).unwrap()
    }
    fn at(m: u32, day: u32, h: u32, mi: u32) -> NaiveDateTime {
        d(m, day).and_hms_opt(h, mi, 0).unwrap()
    }
    /// 周五
    fn today() -> NaiveDate {
        d(10, 30)
    }

    fn db() -> Connection {
        let c = crate::web::auth::store::open_in_memory().unwrap();
        store::migrate(&c).unwrap();
        crate::push::store::migrate(&c).unwrap();
        crate::web::auth::store::create_user(&c, "u", "h", false).unwrap();
        c
    }

    fn weekday_bars(last: NaiveDate, closes: &[f64]) -> Vec<StockBar> {
        let mut dates = Vec::new();
        let mut day = last;
        while dates.len() < closes.len() {
            if !matches!(day.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun) {
                dates.push(day);
            }
            day -= chrono::Duration::days(1);
        }
        dates.reverse();
        dates
            .into_iter()
            .zip(closes)
            .map(|(date, c)| StockBar {
                date,
                open: *c,
                high: *c,
                low: *c,
                close: *c,
                volume: 1e6,
                adj_close: *c,
            })
            .collect()
    }

    fn series(k: usize, n: usize) -> Vec<f64> {
        let g = 1.0 + 0.0004 * (k as f64 - 20.0);
        (0..n)
            .map(|i| 10.0 * g.powi(i as i32) * (1.0 + 0.01 * ((i * (k + 3)) as f64).sin()))
            .collect()
    }

    struct Mock {
        last: NaiveDate,
        bars: HashMap<String, Vec<StockBar>>,
        stale: HashSet<String>,
        ann: HashMap<String, Vec<NewsItem>>,
        ai_reply: String,
        ai_calls: usize,
        bars_calls: usize,
        index_stale: bool,
        /// 脚本化时钟:每次 AI 调用推进 clock_step 分钟
        clock: Option<NaiveDateTime>,
        clock_step: i64,
    }

    impl Mock {
        fn new() -> Self {
            Self::at(today())
        }
        fn at(day: NaiveDate) -> Self {
            let mut bars = HashMap::new();
            for k in 0..40 {
                let code = format!("6000{k:02}");
                bars.insert(code, weekday_bars(day, &series(k, 150)));
            }
            Mock {
                last: day,
                bars,
                stale: HashSet::new(),
                ann: HashMap::new(),
                ai_reply: String::new(),
                ai_calls: 0,
                bars_calls: 0,
                index_stale: false,
                clock: None,
                clock_step: 0,
            }
        }
        /// 先涨后连续下跌:趋势破位
        fn trend_break(&mut self, code: &str) {
            let mut p: Vec<f64> = (0..140).map(|i| 10.0 + i as f64 * 0.05).collect();
            p.extend((0..10).map(|i| 16.9 - i as f64 * 0.4));
            self.bars.insert(code.into(), weekday_bars(self.last, &p));
        }
    }

    impl FactorData for Mock {
        fn universe(&mut self) -> Result<Vec<UniverseRow>> {
            let mut v: Vec<UniverseRow> = (0..40)
                .map(|k| UniverseRow {
                    code: format!("6000{k:02}"),
                    name: format!("股票{k}"),
                    market_cap: Some(1e10 + k as f64),
                    pe_ttm: Some(10.0 + k as f64),
                    pb: Some(1.0 + k as f64 / 10.0),
                    industry: Some(if k % 2 == 0 { "银行" } else { "机器人" }.into()),
                })
                .collect();
            v.push(UniverseRow {
                code: "830001".into(),
                name: "北交所".into(),
                market_cap: Some(9e12),
                pe_ttm: None,
                pb: None,
                industry: None,
            });
            Ok(v)
        }
        fn bars(&mut self, code: &str) -> Result<Vec<StockBar>> {
            self.bars_calls += 1;
            let mut b = self
                .bars
                .get(code)
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("no bars {code}"))?;
            if self.stale.contains(code) {
                b.pop();
            }
            Ok(b)
        }
        fn index_bars(&mut self, _: &str) -> Result<Vec<StockBar>> {
            let last = if self.index_stale {
                self.last - chrono::Duration::days(1)
            } else {
                self.last
            };
            Ok(weekday_bars(
                last,
                &(0..150)
                    .map(|i| 3000.0 + i as f64 * 5.0)
                    .collect::<Vec<_>>(),
            ))
        }
        fn flow10(&mut self, _: &str) -> Result<Option<f64>> {
            Ok(Some(0.03))
        }
        fn fundamentals(&mut self, _: &str) -> Result<(Option<f64>, Option<f64>)> {
            Ok((Some(15.0), Some(20.0)))
        }
        fn announcements(&mut self, code: &str) -> Result<Vec<NewsItem>> {
            Ok(self.ann.get(code).cloned().unwrap_or_default())
        }
        fn flash(&mut self) -> Result<Vec<NewsItem>> {
            Ok(vec![NewsItem {
                id: "flash:1".into(),
                title: "工信部发布机器人产业规划".into(),
                summary: String::new(),
                time: at(10, 30, 10, 0),
                kind: NewsKind::Flash,
                codes: vec![],
            }])
        }
        fn now(&mut self) -> Option<NaiveDateTime> {
            self.clock
        }
        fn ai(&mut self, _: &AiConfig, _: &str, _: &str) -> Result<String> {
            self.ai_calls += 1;
            if let Some(c) = self.clock.as_mut() {
                *c += chrono::Duration::minutes(self.clock_step);
            }
            Ok(self.ai_reply.clone())
        }
        fn risk_flags(&mut self, _: &str) -> Result<Vec<String>> {
            Ok(Vec::new())
        }
    }

    fn ann(code: &str, id: &str, t: NaiveDateTime) -> NewsItem {
        NewsItem {
            id: format!("ann:{id}"),
            title: format!("{code} 关于收到立案告知书的公告"),
            summary: String::new(),
            time: t,
            kind: NewsKind::Announcement,
            codes: vec![code.into()],
        }
    }

    fn push_cfg(c: &Connection, stocks: &[&str], watch: &[&str], ai: bool) {
        let mut p = crate::push::config::default_config();
        p.stocks = stocks
            .iter()
            .map(|s| crate::holdings::Holding {
                code: s.to_string(),
                amount: 10000.0,
                profit: 0.0,
            })
            .collect();
        p.realtime_watch_stocks = watch.iter().map(|s| s.to_string()).collect();
        if ai {
            p.ai = Some(AiConfig {
                enabled: true,
                api_key: "k".into(),
                ..AiConfig::default()
            });
        }
        crate::push::store::upsert(c, 1, &p).unwrap();
    }

    fn factor_strategy(c: &Connection, pool: &[&str]) -> i64 {
        let id = store::create_strategy(
            c,
            &NewStrategy {
                user_id: 1,
                name: "多因子".into(),
                kind: "factor".into(),
                grid_toml: String::new(),
                pool: pool.iter().map(|s| s.to_string()).collect(),
            },
            at(10, 1, 9, 0),
        )
        .unwrap();
        state::submit_for_backtest(c, 1, id, at(10, 1, 9, 1)).unwrap();
        id
    }

    fn real_pos(c: &Connection, code: &str) {
        let mut p = Position::empty(1, Account::Real, code);
        p.qty = 1000;
        p.avg_cost = 10.0;
        p.last_buy_date = Some(d(10, 1));
        store::upsert_position(c, &p, at(10, 1, 10, 0)).unwrap();
    }

    fn cfg_always_buy() -> FactorCfg {
        FactorCfg {
            buy_pct: 0.0,
            ..FactorCfg::default()
        }
    }

    fn plan_rows(c: &Connection) -> Vec<(String, String, Option<String>, String)> {
        let mut s = c
            .prepare("SELECT code, status, side, reason FROM trade_strategy_plans ORDER BY code")
            .unwrap();
        s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap()
    }

    #[test]
    fn core_pool_unions_sources_and_marks_calibration() {
        let c = db();
        let mut p = crate::push::config::default_config();
        p.stocks = ["600010", "600011"]
            .iter()
            .map(|s| crate::holdings::Holding {
                code: s.to_string(),
                amount: 1.0,
                profit: 0.0,
            })
            .collect();
        p.diagnose_stocks = vec!["600012".into()];
        p.realtime_watch_stocks = vec!["600013".into(), "830001".into(), "abc".into()];
        crate::push::store::upsert(&c, 1, &p).unwrap();
        real_pos(&c, "600010");
        let sid = factor_strategy(&c, &["600014"]);
        let s = store::get_strategy(&c, 1, sid).unwrap().unwrap();
        let pool = core_pool(&c, 1, &s).unwrap();
        assert_eq!(
            pool.codes,
            vec!["600010", "600011", "600012", "600013", "600014"]
        );
        // 手动买入的实盘持仓不是本策略的仓位:不能自动出卖单,但 AI 风险卖出看 real_qty
        assert!(!pool.held["600010"].calibrated);
        assert_eq!(pool.held["600010"].real_qty, 1000);
        assert!(pool.held["600010"].hint.contains("不是本策略买入"));
        assert!(!pool.held["600011"].calibrated);
        assert!(!pool.held.contains_key("600012"));
    }

    #[test]
    fn close_compute_plans_buy_with_factor_reason() {
        let mut c = db();
        push_cfg(&c, &[], &["600005"], false);
        factor_strategy(&c, &[]);
        let mut m = Mock::new();
        let r = compute_close(
            &mut c,
            &mut m,
            &cfg_always_buy(),
            &mut FactorState::default(),
            at(10, 30, 15, 45),
        )
        .unwrap();
        assert_eq!(r.planned, 1, "{r:?}");
        let rows = plan_rows(&c);
        assert_eq!(rows[0].1, "planned");
        assert_eq!(rows[0].2.as_deref(), Some("buy"));
        assert!(
            rows[0].3.contains("触发因子") && rows[0].3.contains("综合分"),
            "{}",
            rows[0].3
        );
        let cash: f64 = c
            .query_row("SELECT cash FROM trade_strategy_plans", [], |r| r.get(0))
            .unwrap();
        assert_eq!(cash, 20_000.0, "大盘进攻档系数 1.0");
        assert!(factor_store::get_factor_score(&c, 1, "600005", today())
            .unwrap()
            .is_some());
        assert!(factor_store::get_market(&c, today()).unwrap().is_some());
    }

    #[test]
    fn suspended_stock_is_idle_not_error() {
        let mut c = db();
        push_cfg(&c, &[], &["600006"], false);
        factor_strategy(&c, &[]);
        let mut m = Mock::new();
        m.stale.insert("600006".into());
        let mut st = FactorState::default();
        let r = compute_close(
            &mut c,
            &mut m,
            &cfg_always_buy(),
            &mut st,
            at(10, 30, 15, 45),
        )
        .unwrap();
        assert_eq!((r.pending, r.planned, r.idle), (1, 0, 0), "{r:?}");
        calendar::mark_day(&c, today(), true, at(10, 30, 9, 30)).unwrap();
        let r = compute_close(
            &mut c,
            &mut m,
            &cfg_always_buy(),
            &mut st,
            at(10, 30, 17, 30),
        )
        .unwrap();
        assert_eq!((r.pending, r.idle), (0, 1), "{r:?}");
        assert!(plan_rows(&c)[0].3.contains("当日无 K 线"));
    }

    #[test]
    fn no_ai_config_still_plans_with_note() {
        let mut c = db();
        push_cfg(&c, &[], &["600005"], false);
        factor_strategy(&c, &[]);
        let mut m = Mock::new();
        compute_close(
            &mut c,
            &mut m,
            &cfg_always_buy(),
            &mut FactorState::default(),
            at(10, 30, 15, 45),
        )
        .unwrap();
        assert!(
            plan_rows(&c)[0].3.contains("AI 时事未参与"),
            "{}",
            plan_rows(&c)[0].3
        );
        assert_eq!(m.ai_calls, 0);
    }

    #[test]
    fn ai_daily_cap_respected() {
        let mut c = db();
        push_cfg(&c, &[], &["600005", "600007"], true);
        factor_strategy(&c, &[]);
        let mut m = Mock::new();
        m.ann
            .insert("600005".into(), vec![ann("600005", "A", at(10, 30, 12, 0))]);
        m.ann
            .insert("600007".into(), vec![ann("600007", "B", at(10, 30, 12, 0))]);
        let cfg = FactorCfg {
            ai_daily_cap: 2,
            ..cfg_always_buy()
        };
        compute_close(
            &mut c,
            &mut m,
            &cfg,
            &mut FactorState::default(),
            at(10, 30, 15, 45),
        )
        .unwrap();
        assert_eq!(m.ai_calls, 2, "市场 1 次 + 个股 1 次后封顶");
    }

    #[test]
    fn push_only_holding_sell_becomes_reminder() {
        let mut c = db();
        push_cfg(&c, &["600007"], &[], false);
        factor_strategy(&c, &[]);
        let mut m = Mock::new();
        // 先涨后连续下跌:趋势破位
        let mut p: Vec<f64> = (0..140).map(|i| 10.0 + i as f64 * 0.05).collect();
        p.extend((0..10).map(|i| 16.9 - i as f64 * 0.4));
        m.bars.insert("600007".into(), weekday_bars(today(), &p));
        let r = compute_close(
            &mut c,
            &mut m,
            &FactorCfg::default(),
            &mut FactorState::default(),
            at(10, 30, 15, 45),
        )
        .unwrap();
        assert_eq!(r.reminders.len(), 1, "{r:?}");
        assert!(r.reminders[0].1.contains("卖出提醒"));
        assert_eq!(plan_rows(&c)[0].1, "idle");
    }

    struct Quotes(Vec<crate::trade::model::Quote>);
    impl crate::trade::quotes::QuoteSource for Quotes {
        fn fetch(&self, codes: &[String]) -> Result<Vec<crate::trade::model::Quote>> {
            Ok(self
                .0
                .iter()
                .filter(|q| codes.contains(&q.code))
                .cloned()
                .collect())
        }
    }

    /// 观察期只有模拟盘持仓:策略自己买入的模拟盘仓位必须能卖出,否则观察期永远没有卖出成交、
    /// 永远达不到准入。
    #[test]
    fn paper_strategy_sells_its_own_paper_position() {
        let mut c = db();
        store::set_capital(&c, 1, Account::Real, 1_000_000.0, at(10, 1, 9, 0)).unwrap();
        push_cfg(&c, &[], &["600007"], false);
        factor_strategy(&c, &[]);
        let mut m = Mock::new();
        compute_close(
            &mut c,
            &mut m,
            &cfg_always_buy(),
            &mut FactorState::default(),
            at(10, 30, 15, 45),
        )
        .unwrap();
        let price = m.bars["600007"].last().unwrap().close;
        let q = crate::trade::model::Quote {
            code: "600007".into(),
            price,
            limit_up: Some(price * 1.1),
            limit_down: Some(price * 0.9),
            ts: at(11, 2, 9, 25),
        };
        let r = crate::trade::daily_signals::emit_due(
            &mut c,
            &Quotes(vec![q]),
            &crate::trade::config::SignalCfg::default(),
            at(11, 2, 9, 26),
        )
        .unwrap();
        assert_eq!(r.submitted, 1, "{r:?}");
        assert!(store::get_position(&c, 1, Account::Paper, "600007")
            .unwrap()
            .is_some());
        let mut m = Mock::at(d(11, 2));
        m.trend_break("600007");
        compute_close(
            &mut c,
            &mut m,
            &FactorCfg::default(),
            &mut FactorState::default(),
            at(11, 2, 15, 45),
        )
        .unwrap();
        let (status, side): (String, Option<String>) = c
            .query_row(
                "SELECT status, side FROM trade_strategy_plans WHERE code = '600007' AND basis_date = '2026-11-02'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(
            (status.as_str(), side.as_deref()),
            ("planned", Some("sell"))
        );
    }

    /// 不是本策略买入的实盘持仓:闸门只允许卖本策略的仓位,出计划只会被静默拒绝,改为提醒。
    #[test]
    fn real_holding_not_bought_by_strategy_reminds() {
        let mut c = db();
        push_cfg(&c, &[], &[], false);
        real_pos(&c, "600010");
        factor_strategy(&c, &[]);
        let mut m = Mock::new();
        m.trend_break("600010");
        let r = compute_close(
            &mut c,
            &mut m,
            &FactorCfg::default(),
            &mut FactorState::default(),
            at(10, 30, 15, 45),
        )
        .unwrap();
        assert_eq!(r.reminders.len(), 1, "{r:?}");
        assert!(
            r.reminders[0].2.contains("不是本策略买入"),
            "{}",
            r.reminders[0].2
        );
        assert_eq!(plan_rows(&c)[0].1, "idle");
    }

    #[test]
    fn kline_error_after_idle_hour_is_idle() {
        let mut c = db();
        push_cfg(&c, &[], &["600099", "600006"], false);
        factor_strategy(&c, &[]);
        let mut m = Mock::new();
        m.bars
            .insert("600006".into(), weekday_bars(today(), &series(6, 150)));
        m.stale.insert("600006".into());
        let mut st = FactorState::default();
        let r = compute_close(
            &mut c,
            &mut m,
            &FactorCfg::default(),
            &mut st,
            at(10, 30, 15, 45),
        )
        .unwrap();
        assert_eq!(r.pending, 2, "{r:?}");
        // 交易日历未自证、过了 no_bar_idle_hour:一律收掉,当天能标记完成
        let r = compute_close(
            &mut c,
            &mut m,
            &FactorCfg::default(),
            &mut st,
            at(10, 30, 17, 30),
        )
        .unwrap();
        assert_eq!((r.pending, r.idle), (0, 2), "{r:?}");
        assert!(plan_rows(&c).iter().any(|p| p.3.contains("K 线加载失败")));
    }

    /// 指数当日 K 线没出来(休市或行情未更新):不去逐只抓样本。
    #[test]
    fn stale_index_skips_sample_fetch() {
        let mut c = db();
        push_cfg(&c, &[], &["600005"], false);
        factor_strategy(&c, &[]);
        let mut m = Mock::new();
        m.index_stale = true;
        let r = compute_close(
            &mut c,
            &mut m,
            &FactorCfg::default(),
            &mut FactorState::default(),
            at(10, 30, 15, 45),
        )
        .unwrap();
        assert_eq!(r.pending, 1, "{r:?}");
        assert!(r.errors[0].contains("指数"), "{r:?}");
        assert_eq!(m.bars_calls, 0);
    }

    #[test]
    fn push_only_reminder_sent_once_while_condition_holds() {
        let mut c = db();
        push_cfg(&c, &["600007"], &[], false);
        factor_strategy(&c, &[]);
        let mut m = Mock::new();
        m.trend_break("600007");
        let r = compute_close(
            &mut c,
            &mut m,
            &FactorCfg::default(),
            &mut FactorState::default(),
            at(10, 30, 15, 45),
        )
        .unwrap();
        assert_eq!(r.reminders.len(), 1);
        let mut m = Mock::at(d(11, 2));
        m.trend_break("600007");
        let r = compute_close(
            &mut c,
            &mut m,
            &FactorCfg::default(),
            &mut FactorState::default(),
            at(11, 2, 15, 45),
        )
        .unwrap();
        assert!(r.reminders.is_empty(), "条件持续成立不重复提醒: {r:?}");
    }

    #[test]
    fn preopen_stops_at_deadline() {
        let mut c = db();
        push_cfg(&c, &[], &[], true);
        real_pos(&c, "600010");
        real_pos(&c, "600011");
        factor_strategy(&c, &[]);
        let mut m = Mock::new();
        m.ann
            .insert("600010".into(), vec![ann("600010", "A", at(11, 1, 20, 0))]);
        m.ann
            .insert("600011".into(), vec![ann("600011", "B", at(11, 1, 20, 0))]);
        m.ai_reply = veto_reply("A", false);
        m.clock = Some(at(11, 2, 9, 12));
        m.clock_step = 10;
        let r = preopen_check(&mut c, &mut m, &FactorCfg::default(), at(11, 2, 9, 12)).unwrap();
        assert_eq!(m.ai_calls, 1, "{r:?}");
        assert!(r.errors.iter().any(|e| e.contains("09:20")), "{r:?}");
    }

    #[test]
    fn no_factor_strategy_reports_no_targets() {
        let mut c = db();
        let mut m = Mock::new();
        let r = compute_close(
            &mut c,
            &mut m,
            &FactorCfg::default(),
            &mut FactorState::default(),
            at(10, 30, 15, 45),
        )
        .unwrap();
        assert!(r.no_targets);
    }

    #[test]
    fn digest_sent_once_per_day() {
        let mut c = db();
        push_cfg(&c, &[], &["600005"], false);
        factor_strategy(&c, &[]);
        let mut m = Mock::new();
        compute_close(
            &mut c,
            &mut m,
            &cfg_always_buy(),
            &mut FactorState::default(),
            at(10, 30, 15, 45),
        )
        .unwrap();
        assert!(take_digest(&c, 1, today(), at(10, 30, 16, 0))
            .unwrap()
            .is_some());
        assert!(
            take_digest(&c, 1, today(), at(10, 30, 16, 5))
                .unwrap()
                .is_none(),
            "重启后不重发"
        );
    }

    #[test]
    fn rerun_is_idempotent() {
        let mut c = db();
        push_cfg(&c, &[], &["600005"], true);
        factor_strategy(&c, &[]);
        let mut m = Mock::new();
        m.ann
            .insert("600005".into(), vec![ann("600005", "A", at(10, 30, 12, 0))]);
        let cfg = cfg_always_buy();
        let r1 = compute_close(
            &mut c,
            &mut m,
            &cfg,
            &mut FactorState::default(),
            at(10, 30, 15, 45),
        )
        .unwrap();
        let calls = m.ai_calls;
        let r2 = compute_close(
            &mut c,
            &mut m,
            &cfg,
            &mut FactorState::default(),
            at(10, 30, 16, 45),
        )
        .unwrap();
        assert_eq!(r1.planned, 1);
        assert_eq!((r2.planned, r2.idle), (0, 0));
        assert_eq!(m.ai_calls, calls, "AI 结果走缓存");
    }

    #[test]
    fn non_trading_day_skips() {
        let mut c = db();
        factor_strategy(&c, &[]);
        let mut m = Mock::new();
        let r = compute_close(
            &mut c,
            &mut m,
            &FactorCfg::default(),
            &mut FactorState::default(),
            at(10, 31, 15, 45),
        )
        .unwrap();
        assert!(r.skipped_closed);
    }

    fn veto_reply(id: &str, force: bool) -> String {
        format!(
            r#"{{"sentiment":-2,"confidence":0.9,"veto_buy":true,"force_sell":{force},"event_type":"{}","summary":"收到立案告知书","evidence":["ann:{id}"]}}"#,
            if force { "立案调查" } else { "问询" }
        )
    }

    #[test]
    fn preopen_veto_drops_buy_plan() {
        let mut c = db();
        push_cfg(&c, &[], &["600005"], true);
        factor_strategy(&c, &[]);
        let mut m = Mock::new();
        compute_close(
            &mut c,
            &mut m,
            &cfg_always_buy(),
            &mut FactorState::default(),
            at(10, 30, 15, 45),
        )
        .unwrap();
        assert_eq!(plans::due_plans(&c, d(11, 2)).unwrap().len(), 1);
        m.ann
            .insert("600005".into(), vec![ann("600005", "N", at(11, 1, 20, 0))]);
        m.ai_reply = veto_reply("N", false);
        let r = preopen_check(&mut c, &mut m, &FactorCfg::default(), at(11, 2, 8, 45)).unwrap();
        assert!(r.ran);
        assert_eq!(r.vetoed, 1, "{r:?}");
        assert!(plans::due_plans(&c, d(11, 2)).unwrap().is_empty());
    }

    #[test]
    fn preopen_force_sell_idempotent() {
        let mut c = db();
        push_cfg(&c, &[], &[], true);
        real_pos(&c, "600010");
        factor_strategy(&c, &[]);
        let mut m = Mock::new();
        m.ann
            .insert("600010".into(), vec![ann("600010", "F", at(11, 1, 20, 0))]);
        m.ai_reply = veto_reply("F", true);
        let r = preopen_check(&mut c, &mut m, &FactorCfg::default(), at(11, 2, 8, 45)).unwrap();
        assert_eq!(r.risk_sells, 1, "{r:?}");
        let r2 = preopen_check(&mut c, &mut m, &FactorCfg::default(), at(11, 2, 8, 50)).unwrap();
        assert!(!r2.ran, "当日只跑一次");
        let due = plans::due_plans(&c, d(11, 2)).unwrap();
        assert_eq!(due.len(), 1);
        assert!(due[0].risk);
        assert_eq!(due[0].side, Some(Direction::Sell));
        // 窗口外不跑
        let r3 = preopen_check(&mut c, &mut m, &FactorCfg::default(), at(11, 3, 9, 30)).unwrap();
        assert!(!r3.ran);
    }

    #[test]
    fn digest_lists_regime_candidates_and_plans() {
        let mut c = db();
        push_cfg(&c, &[], &["600005"], false);
        factor_strategy(&c, &[]);
        let mut m = Mock::new();
        compute_close(
            &mut c,
            &mut m,
            &cfg_always_buy(),
            &mut FactorState::default(),
            at(10, 30, 15, 45),
        )
        .unwrap();
        let (title, md) = digest(&c, 1, today()).unwrap().unwrap();
        assert!(title.contains("多因子收盘结论"), "{title}");
        assert!(md.contains("大盘") && md.contains("进攻"), "{md}");
        assert!(
            md.contains("次日计划") && md.contains("买入 600005"),
            "{md}"
        );
        assert!(md.contains("初筛候选"), "{md}");
        assert!(!md.contains("建议买入"), "{md}");
    }

    #[test]
    fn digest_none_without_market() {
        let c = db();
        assert!(digest(&c, 1, today()).unwrap().is_none());
    }

    #[test]
    fn refresh_weights_monthly_only() {
        let c = db();
        let mut m = Mock::new();
        assert!(refresh_weights(&c, &mut m, &FactorCfg::default(), at(10, 30, 17, 0)).unwrap());
        assert!(factor_store::latest_weights(&c).unwrap().is_some());
        assert!(!refresh_weights(&c, &mut m, &FactorCfg::default(), at(11, 2, 17, 0)).unwrap());
        assert!(refresh_weights(&c, &mut m, &FactorCfg::default(), at(11, 30, 17, 0)).unwrap());
        let _ = PlanStatus::Idle;
    }
}
