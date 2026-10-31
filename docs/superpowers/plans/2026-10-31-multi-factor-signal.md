# 多因子信号 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 新增 `kind="factor"` 多因子策略:收盘后对每个用户的核心池做 数据因子 + AI 时事 打分,写入现有计划表,次日开盘经现有闸门生成工单并推送飞书(带触发因子明细);开盘前 AI 利空复核;全市场初筛候选进交易日报。

**Architecture:** 纯计算放 `src/stock/factor/`(不 use 基金模块、不 use trade);交易接入放 `src/trade/factor_signals.rs`(编排,所有 IO 以闭包/trait 注入)+ `src/trade/factor_thread.rs`(独立 `trade-factor` 线程,真实数据加载)。复用 `trade_strategy_plans` 计划表与 `daily_signals::emit_due` 发出链路;AI 重大利空卖出走新增 `SignalSource::FactorRisk`,闸门待遇同 `Exit`。

**Tech Stack:** Rust、rusqlite、reqwest blocking、serde_json、chrono;无新增依赖。

**Spec:** `docs/superpowers/specs/2026-10-31-multi-factor-signal-design.md`

## Global Constraints

- 只做 A 股;北交所沿用现有拒绝规则
- 后台工作用 `std::thread`,不引入 tokio
- 新网络客户端一律 `.local_address(IpAddr::V4(Ipv4Addr::UNSPECIFIED))` + 超时 + 重试;样本 K 线走腾讯(`tencent::fetch`),逐只间隔 ≥ 300ms
- 禁止对全市场逐只调东财接口;东财逐只调用只允许核心池(每用户几十只)
- 所有交易数据按 `user_id` 隔离;AI 用各用户 `PushConfig.ai`,结果按 (用户, 日期, 代码或 "market") 缓存,不跨用户
- T 日打分只用 T 日收盘时已公开数据;财报按公告日对齐
- 基金回测、现有股票策略、现有止盈止损行为不得改变(现有测试全绿)
- AI 情绪权重在 AI 自身 IC 检验(≥60 交易日)达标前 ≤ 0.15
- `force_sell` 白名单:立案调查、退市风险警示、重大财务造假、实控人被采取强制措施、重大违规处罚、主要业务被禁
- 默认值:buy_pct 0.90、sell_pct 0.40、min_hold_days 5、rebuy_cooldown_days 10、AI veto 需 confidence ≥ 0.6、screen_top_n 20、ai_daily_cap 60、sample_size 800、L0 系数 进攻 1.0/中性 0.6/防守 0.3、防守加强阈值 +0.5(σ)

## 相对 spec 的实现取舍(计划阶段裁定)

- L1「行业资金」不单独接口:行业强度由样本内同业 20 日收益计算;资金因子只在个股层(核心池)
- 个股「资讯」暂不接:AI 输入 = 个股公告 + 提及该股的 7×24 快讯;市场/行业层用 7×24 快讯
- 资金、ROE、成长、政策、AI 为核心池专属因子,用固定尺度标准化(`fixed_scale`),不做样本横截面
- 样本 = 全 A 市值前 800(中证800 的近似,免成分股接口)
- 成交额比 = 样本 Σ(volume×close) 相对 20 日均值

## Review Focus

1. 核心池某只股票停牌/当日无 K 线:应记 idle「当日无 K 线」,不出信号、不 panic、不阻塞其他股票 → Task 7 测试 `suspended_stock_is_idle_not_error`
2. AI 返回非 JSON / 被 markdown 代码块包裹 / 引用不存在的新闻 id:前者能剥壳解析,后者整条作废、不否决不卖出 → Task 4 测试
3. 用户未配置 AI 或 AI 超时:其余因子照常出计划,明细注明「AI 时事未参与」→ Task 7 测试 `no_ai_config_still_plans_with_note`
4. 同一只股票同一天被重复计算(线程重启):计划表唯一键保证不重复出信号;开盘前复核重复执行不重复追加卖出 → Task 7 测试 `rerun_is_idempotent`、`preopen_force_sell_idempotent`
5. 推送消息超长(因子多、AI 摘要长):按贡献从小到大截因子,总长 ≤ 现有日报上限 → Task 6 测试 `long_breakdown_is_truncated`

---

### Task 1: 因子计算与打分(纯函数)

**Files:**
- Create: `src/stock/factor/mod.rs`, `src/stock/factor/compute.rs`, `src/stock/factor/score.rs`
- Modify: `src/stock/mod.rs`(加 `pub mod factor;`)

**Interfaces:**
- Produces:
  - `pub enum FactorId { Mom60x5, MaAlign, HighDist120, Rev5, Flow10, TurnoverHeat, Vol20, Max20, ValuePe, ValuePb, Roe, Growth, IndustryRs, Policy, AiSentiment }`,`fn key(&self)->&'static str`(snake_case,入库用)、`fn label_zh(&self)->&'static str`、`fn sample_wide(&self)->bool`(在样本横截面标准化的因子:Mom60x5/MaAlign/HighDist120/Rev5/TurnoverHeat/Vol20/Max20/ValuePe/ValuePb/IndustryRs)、`fn prior_sign(&self)->f64`(+1/-1,见 spec §2.3)
  - `pub type FactorValues = BTreeMap<FactorId, f64>`
  - `compute::bar_factors(bars:&[StockBar]) -> FactorValues`(用 adj_close;不足窗口的因子缺省不插入)
  - `compute::valuation_factors(pe_ttm:Option<f64>, pb:Option<f64>) -> FactorValues`(PE≤0 视为缺失)
  - `compute::fixed_scale(id:FactorId, raw:f64) -> f64`:非样本因子的固定尺度 z:Flow10 `raw/0.05`、Roe `(raw-10)/8`、Growth `raw/30`、Policy/AiSentiment `raw`(−2..2 原样),统一 clamp 到 [−3,3]
  - `score::zscores(sample:&[(String,FactorValues)]) -> HashMap<FactorId,(f64,f64)>`(截尾 1%/99% 后的 均值、标准差;样本<30 的因子不产出)
  - `score::Weights(BTreeMap<FactorId,f64>)`,`Weights::default_prior()`:组权重 动量与趋势(Mom60x5,MaAlign,HighDist120)0.25、资金 Flow10 0.15、行业与政策(IndustryRs,Policy)0.20、质量与估值(ValuePe,ValuePb,Roe,Growth)0.15、反转与波动(Rev5,TurnoverHeat,Vol20,Max20)0.10、AiSentiment 0.15,组内均分
  - `score::composite(vals:&FactorValues, stats:&HashMap<FactorId,(f64,f64)>, w:&Weights) -> Scored`,`pub struct Scored{ pub score:f64, pub contributions:Vec<Contribution>, pub missing:Vec<FactorId> }`,`pub struct Contribution{ pub id:FactorId, pub raw:f64, pub z:f64, pub weight:f64, pub contrib:f64 }`;z = sample_wide ? 截尾后 (x-μ)/σ 再 clamp[−3,3] : fixed_scale;方向乘 `prior_sign`(权重可被 IC 覆盖符号,见 Task 3 —— `Weights` 的值可为负,此时不再乘 prior_sign:约定 `Weights` 存「带符号权重」,`default_prior()` 已乘好 prior_sign);缺失因子不参与,有效权重按绝对值和重新归一化;contributions 按 |contrib| 降序
  - `score::percentile(sample_scores:&[f64], s:f64) -> f64`(0..1)

- [ ] **Step 1: 写失败测试**(`compute.rs` / `score.rs` 内 `#[cfg(test)]`)
  - `bar_factors_need_enough_history`:59 根 K 线 → 不含 Mom60x5;130 根 → 含 Mom60x5/HighDist120/Vol20
  - `mom60_skips_last5`:构造前 60 日涨 20%、最后 5 日涨 10% 的序列,`Mom60x5` ≈ 0.20(容差 1e-6),`Rev5` ≈ 0.10
  - `ma_align_counts_bull_order`:严格上涨序列 → MaAlign = 3(MA5>MA10>MA20>MA60 三个比较全满足);严格下跌 → 0
  - `negative_pe_is_missing`:`valuation_factors(Some(-5.0),Some(2.0))` 不含 ValuePe
  - `zscores_winsorize_outlier`:99 个 1.0 + 1 个 1e6 → 均值 < 10
  - `composite_renormalizes_missing`:只有 Mom60x5 一个因子有值 → score == 该因子 z × sign(权重)
  - `composite_orders_contributions_by_abs`
  - `default_prior_sums_to_one_in_abs`:Σ|w| == 1 ± 1e-9;Rev5/Vol20/Max20/TurnoverHeat/ValuePe/ValuePb 权重为负
- [ ] **Step 2:** `cargo test --lib stock::factor` → 编译失败/FAIL
- [ ] **Step 3:** 实现上述接口。复用 `crate::stock::indicators::sma`
- [ ] **Step 4:** `cargo test --lib stock::factor` → PASS
- [ ] **Step 5:** commit `feat(factor): 个股数据因子与截尾标准化综合打分`

### Task 2: 大盘环境、趋势破位与买卖规则(纯函数)

**Files:**
- Create: `src/stock/factor/regime.rs`, `src/stock/factor/rules.rs`

**Interfaces:**
- Consumes: Task 1 `Scored`, `Contribution`, `FactorId`
- Produces:
  - `pub enum Regime { Offense, Neutral, Defense }`,`fn multiplier(self)->f64`(1.0/0.6/0.3)、`fn label_zh`
  - `regime::assess(index_bars:&[&[StockBar]], breadth_series:&[f64], amount_ratio:Option<f64>, macro_ai:Option<f64>) -> RegimeView`,`pub struct RegimeView{ pub regime:Regime, pub notes:Vec<String> }`。规则:每个指数「收盘>MA60 且 MA60 20 日斜率>0」记 +1、「收盘<MA60 且斜率<0」记 −1;合计 ≥1 → Offense,≤−1 → Defense,否则 Neutral;宽度(最后值)<0.30 且低于 5 日前 → 下调一档;amount_ratio<0.8 且指数合计≤0 → 下调一档;macro_ai ≥ 1.5 上调一档、≤ −1.5 下调一档;不越界
  - `regime::breadth(sample:&[&[StockBar]]) -> Vec<f64>`:最近 10 个交易日每日「收盘>MA20」占比(按日期对齐,缺当日 K 线的股票不计入分母)
  - `rules::trend_break(bars:&[StockBar]) -> bool`:最近 2 根收盘均 < 当日 MA20,且 MA20 今日 < 5 日前
  - `pub struct Holding{ pub qty:u64, pub last_buy_date:Option<NaiveDate>, pub buy_drivers:Vec<FactorId>, pub calibrated:bool }`(`calibrated=false` 表示只在推送配置里)
  - `pub struct RuleCfg{ pub buy_pct:f64, pub sell_pct:f64, pub min_hold_days:i64, pub defense_boost:f64 }`
  - `pub struct Veto{ pub reasons:Vec<String> }`(规则否决 + AI 否决合并后传入)
  - `rules::decide(input:&RuleInput) -> Action`;`pub struct RuleInput<'a>{ pub scored:&'a Scored, pub pct:f64, pub regime:Regime, pub sample_sd:f64, pub buy_score_th:f64, pub held:Option<&'a Holding>, pub veto:&'a Veto, pub ai_force_sell:Option<String>, pub trend_break:bool, pub today:NaiveDate, pub trading_days_held:Option<i64>, pub days_since_last_sell:Option<i64>, pub cfg:&'a RuleCfg }`(`RuleCfg` 另含 `rebuy_cooldown_days:i64`)
  - `pub enum Action { Buy{ multiplier:f64, why:String }, Sell{ risk:bool, why:String }, Remind{ why:String }, Hold(String), Idle(String) }`
  - 规则(按序):
    1. 持有且 `ai_force_sell` 为 Some → calibrated ? `Sell{risk:true}` : `Remind`
    2. 持有:卖出条件 = `pct ≤ sell_pct` | `trend_break` | 买入驱动因子(`buy_drivers` 前 2 个)在当前 contributions 中 z 均 < 0。`trading_days_held < min_hold_days` 时只认 `trend_break`。calibrated ? `Sell{risk:false}` : `Remind`(未校准持仓不看 min_hold 与驱动失效)。否则 `Hold`
    3. 未持有:`days_since_last_sell < rebuy_cooldown_days` → `Idle("卖出后冷却")`;`veto` 非空 → `Idle(否决原因)`;`pct ≥ buy_pct` 且(regime≠Defense 或 score ≥ buy_score_th + defense_boost × sample_sd)→ `Buy{multiplier:regime.multiplier()}`;否则 `Idle`

- [ ] **Step 1: 写失败测试**
  - `regime_defense_when_both_indices_below_falling_ma60`
  - `breadth_collapse_downgrades_one_notch`(Offense → Neutral)
  - `macro_ai_cannot_exceed_bounds`(Offense + macro 2.0 仍 Offense)
  - `trend_break_needs_two_closes`(仅最后 1 根跌破 → false)
  - `force_sell_on_calibrated_holding_is_risk_sell`、`force_sell_on_push_only_holding_is_remind`
  - `min_hold_blocks_score_sell_but_not_trend_break`
  - `driver_decay_triggers_sell`
  - `rebuy_cooldown_blocks_buy`、`veto_blocks_buy`、`defense_requires_boost`(pct 0.95,score 未达加强阈值 → Idle)
  - `hysteresis_band_holds`(持有,pct 0.5 → Hold)
- [ ] **Step 2:** `cargo test --lib stock::factor` → FAIL
- [ ] **Step 3:** 实现
- [ ] **Step 4:** PASS
- [ ] **Step 5:** commit `feat(factor): 大盘环境分档与买卖规则(滞回、最短持有、驱动失效)`

### Task 3: IC 检验与权重(纯函数)

**Files:**
- Create: `src/stock/factor/ic.rs`

**Interfaces:**
- Consumes: Task 1 `FactorId`, `FactorValues`, `compute::bar_factors`, `Weights`
- Produces:
  - `ic::rank_ic(x:&[f64], y:&[f64]) -> Option<f64>`(Spearman,样本<30 → None)
  - `ic::panel_ic(sample:&[(String, Vec<StockBar>)], horizon:usize, step:usize, lookback_days:usize) -> BTreeMap<FactorId, IcStat>`:每隔 `step` 个交易日取一个截面日 t,因子 = `bar_factors(bars[..=t])`,标签 = t→t+horizon 的 adj_close 收益,只用 t+horizon 已存在的截面(无未来函数);`pub struct IcStat{ pub mean:f64, pub ir:f64, pub n:usize }`
  - `ic::derive_weights(prior:&Weights, stats:&BTreeMap<FactorId,IcStat>, min_ir:f64) -> Weights`:只覆盖有 IcStat 且 n ≥ 12 的样本因子;|ir| < min_ir → 0;否则 带符号权重 = sign(mean)·|ir|;被覆盖的因子在其所属组内按 |ir| 比例分配该组原预算;组内全部归零时该组预算按比例分给其余组;未覆盖因子(Flow10/Roe/Growth/Policy/AiSentiment)保持 prior
  - `ic::cap_ai(w:&mut Weights, cap:f64)`:AiSentiment |w| > cap 时截到 cap,差额按比例分给其余因子
  - 默认 horizon 20、step 5、lookback_days 250、min_ir 0.2

- [ ] **Step 1: 写失败测试**:`rank_ic_perfect_monotone_is_one`、`rank_ic_handles_ties`、`panel_ic_uses_no_future_bars`(构造 bars,使截面日之后的数据被篡改不影响该截面因子值 —— 断言 n 与 horizon 截断一致)、`derive_weights_flips_sign_by_ic`(Rev5 IC 为正 → 权重转正)、`derive_weights_zeroes_weak_factor`、`derive_weights_keeps_group_budget`(组内 Σ|w| 等于原组预算 ±1e-9)、`cap_ai_redistributes`
- [ ] **Step 2–4:** 跑 FAIL → 实现 → PASS
- [ ] **Step 5:** commit `feat(factor): Rank IC 检验与按 IC_IR 定权`

### Task 4: 新闻抓取解析 + AI 研判(解析纯函数,网络冒烟 ignore)

**Files:**
- Modify: `src/ai.rs`(抽出 `pub fn chat(cfg:&AiConfig, system:&str, user:&str, max_tokens:u32, temperature:f64) -> Result<String>`,`analyze` / `optimize_prompt` 改为调用它,行为不变)
- Create: `src/stock/factor/news.rs`, `src/stock/factor/ai_judge.rs`

**Interfaces:**
- Produces:
  - `pub struct NewsItem{ pub id:String, pub title:String, pub time:NaiveDateTime, pub kind:NewsKind, pub codes:Vec<String> }`,`pub enum NewsKind{ Announcement, Flash }`
  - `news::parse_announcements(body:&str) -> Result<Vec<NewsItem>>`(东财 `np-anotice-stock.eastmoney.com/api/security/ann?sr=-1&page_size=30&page_index=1&ann_type=A&client_source=web&stock_list={code}`,取 `data.list[].{art_code,title,notice_date,codes[].stock_code}`,id = `ann:{art_code}`)
  - `news::parse_flash(body:&str) -> Result<Vec<NewsItem>>`(东财 7×24 `np-weblist.eastmoney.com/comm/web/getFastNewsList?client=web&biz=web_724&fastColumn=102&sortEnd=&pageSize=100&req_trace={ts}`,取 `data.fastNewsList[].{code,title,showTime,stockList}`,id = `flash:{code}`)
  - `news::fetch_announcements(code:&str) -> Result<Vec<NewsItem>>`、`news::fetch_flash() -> Result<Vec<NewsItem>>`(IPv4 客户端、20s 超时、3 次重试)
  - `news::since(items, after:NaiveDateTime) -> Vec<NewsItem>`
  - `pub struct StockVerdict{ pub sentiment:f64, pub confidence:f64, pub veto_buy:bool, pub force_sell:bool, pub event_type:String, pub summary:String, pub evidence:Vec<String> }`
  - `pub struct MarketVerdict{ pub market:f64, pub summary:String, pub industries:Vec<(String,f64)>, pub evidence:Vec<String> }`
  - `ai_judge::stock_prompt(code:&str, name:&str, items:&[NewsItem]) -> (String,String)`(system,user;user 内每条新闻以 `[id] 时间 标题` 列出,要求只输出 spec §2.4 的 JSON)
  - `ai_judge::market_prompt(items:&[NewsItem], industries:&[String]) -> (String,String)`
  - `ai_judge::parse_stock(reply:&str, items:&[NewsItem]) -> StockVerdict`:剥 ```json 代码块壳;解析失败 / evidence 空 / 任一 evidence id 不在 items → 返回 `StockVerdict::void()`(sentiment 0、confidence 0、veto/force 皆 false、summary「AI 结果无效:原因」);sentiment clamp[−2,2];confidence clamp[0,1];`force_sell` 但 event_type 不在白名单 → force_sell=false、veto_buy=true、sentiment=−2;`veto_buy` 且 confidence<0.6 → veto_buy=false
  - `ai_judge::parse_market(reply:&str, items:&[NewsItem], industries:&[String]) -> Option<MarketVerdict>`(行业名不在列表的丢弃;evidence 校验同上,失败 → None)
  - `pub const FORCE_SELL_EVENTS:[&str;6]`

- [ ] **Step 1: 写失败测试**(内嵌最小 JSON 样本字符串)
  - `parse_announcements_sample`、`parse_flash_sample`
  - `parse_stock_strips_code_fence`
  - `parse_stock_rejects_unknown_evidence`、`parse_stock_rejects_empty_evidence`
  - `force_sell_outside_whitelist_downgrades`
  - `low_confidence_veto_ignored`
  - `parse_market_drops_unknown_industry`
  - `ai_chat_refactor_keeps_validation`(`chat` 对 disabled 配置返回错误)
  - `#[ignore] smoke_fetch_announcements_600519`、`#[ignore] smoke_fetch_flash`
- [ ] **Step 2–4:** FAIL → 实现 → `cargo test --lib stock::factor ai::` PASS
- [ ] **Step 5:** 跑 `cargo test --lib -- --ignored smoke_fetch` 实测连通;若接口字段与预期不符,按实际响应修正解析与测试样本
- [ ] **Step 6:** commit `feat(factor): 公告/快讯抓取与 AI 研判(证据校验、白名单、置信度门槛)`

### Task 5: 存储、信号来源与 factor 策略类型接入

**Files:**
- Modify: `src/trade/store.rs`(SCHEMA 加表;`trade_strategy_plans` 补列 `risk INTEGER NOT NULL DEFAULT 0`,沿用文件里已有的「缺列补建」机制;`validate_new_strategy` 接受 `factor`:股票池可空、网格可为空表)
- Modify: `src/trade/model.rs`(`SignalSource::FactorRisk` ↔ `"factor_risk"`)
- Modify: `src/trade/gate.rs:152,159`(FactorRisk 与 Exit 同待遇:免冷却、实盘+模拟盘)
- Modify: `src/trade/service.rs:26`(FactorRisk → `NotRequired`)
- Modify: `src/trade/ticket.rs:55`(FactorRisk 有效期同 Exit:30 分钟)
- Modify: `src/trade/plans.rs`(`NewPlan`/`SignalPlan` 加 `risk:bool`;新增 `upsert_risk_sell(conn, p:&NewPlan, now) -> Result<bool>`:同键已存在且非 submitted 时改写为 planned 卖出 + risk=1,已是 risk 卖出返回 false)
- Modify: `src/trade/daily_signals.rs`(`compute` 跳过 `kind=="factor"`;`emit_due` 中 `p.risk` → `source: FactorRisk, strategy_id: None, dedup_key: format!("factor-risk-{}-{}", p.code, p.basis_date)`,其余 → 现有逻辑)
- Modify: `src/trade/admission/state.rs:112-120`、`src/trade/actions.rs:320`、`src/trade/admission/worker.rs:161`、`src/trade/admission/schedule.rs:75`:新增 `pub fn skips_backtest(kind:&str)->bool { matches!(kind,"mover"|"factor") }`(放 `src/trade/model.rs`),把这四处 `kind == "mover"` 判断换成它(worker 的 `is_mover` 即 judge 的 mover 观察期参数,factor 同样适用);factor 的转换原因文案「多因子无回测阶段,直接进入观察期」
- Modify: `src/web/trade_page.rs:136`(加 `<option value="factor">多因子(数据+AI时事)</option>`;选中时股票池提示「可留空,自动使用持仓与自选」)
- 查遍 `SignalSource::` 的其他 match(报表/页面标签)补 FactorRisk,中文标签「多因子风险卖出」

新表(都含 user_id;日期 TEXT `%Y-%m-%d`):
- `trade_factor_scores(user_id, strategy_id, code, basis_date, score REAL, pct REAL, regime TEXT, contributions TEXT /*JSON*/, ai TEXT /*StockVerdict JSON 或 NULL*/, drivers TEXT /*JSON [factor key] 前2*/, action TEXT, created_at, PRIMARY KEY(user_id, code, basis_date))`
- `trade_factor_ai(user_id, day, subject /*代码 或 'market'*/, phase /*'close'|'preopen'*/, verdict TEXT, created_at, PRIMARY KEY(user_id, day, subject, phase))`
- `trade_factor_weights(as_of TEXT PRIMARY KEY, weights TEXT, ic TEXT, created_at)`
- `trade_factor_market(day TEXT PRIMARY KEY, regime TEXT, notes TEXT, candidates TEXT /*JSON*/, created_at)`
- 对应 store 函数:`put_factor_score`、`get_factor_score(conn,user_id,code,date)`、`latest_buy_drivers(conn,user_id,strategy_id,code)->Result<Vec<String>>`(最近一次 action='buy' 行的 drivers)、`get_ai/put_ai`、`ai_calls_on(conn,user_id,day)->usize`、`latest_weights`/`put_weights`、`put_market`/`get_market`

- [ ] **Step 1: 写失败测试**
  - store:`factor_kind_allows_empty_pool`、`factor_score_roundtrip`、`latest_buy_drivers_picks_latest_buy`、`ai_cache_counts_calls`、`old_plans_table_gets_risk_column`
  - plans:`upsert_risk_sell_overrides_idle_once`
  - gate:`factor_risk_ignores_cooldown_and_admission`(Probation 下仍含实盘账户)
  - emit:`risk_plan_emits_factor_risk_signal_without_strategy`
  - state:`factor_strategies_skip_backtest_stage`
  - daily_signals:`compute_skips_factor_kind`
- [ ] **Step 2–4:** FAIL → 实现 → `cargo test --lib trade::` PASS(含全部旧测试)
- [ ] **Step 5:** commit `feat(trade): 多因子策略类型、风险卖出信号来源与因子存储`

### Task 6: 因子明细渲染与工单推送

**Files:**
- Create: `src/stock/factor/render.rs`
- Modify: `src/trade/notify.rs:110`(`render_new_ticket`:reason 含换行时渲染为「- 触发依据:\n{reason}」;单行保持原样)

**Interfaces:**
- Consumes: Task 1 `Scored`、Task 2 `Action`/`RegimeView`、Task 4 `StockVerdict`
- Produces:
  - `render::plan_reason(code:&str, name:&str, action:&Action, scored:&Scored, pct:f64, regime:&RegimeView, ai:Option<&StockVerdict>, ai_note:Option<&str>, risks:&[String], max_chars:usize) -> String`,格式见 spec §6(综合分与样本分位「前 x%」、大盘档与系数、触发因子取贡献同向前 3 个,每行「· {label_zh} {z:+.1} — {说明}」,说明由 `describe(id, raw)` 给出带单位的原值,如「60 日涨幅(剔除近5日)+18.0%」「10 日主力净流入占成交额 6.2%」;风险提示;AI 摘要/置信度/引用新闻标题;`ai_note` 非空时输出「AI 时事未参与:{note}」)。超过 `max_chars` 时从贡献最小的因子开始删,再截 AI 摘要
  - `render::reminder(code, name, why:&str, detail:&str) -> (String,String)`(标题「卖出提醒:{name} {code}」,正文末尾「该持仓只在推送设置里登记,请先在「交易」页校准持仓后才会生成工单」)
  - `pub const MAX_REASON_CHARS: usize = 1500`

- [ ] **Step 1: 写失败测试**:`buy_reason_lists_top3_same_sign`、`sell_reason_names_trigger`(risk 卖出含 event_type 与公告标题)、`no_ai_note_rendered`、`long_breakdown_is_truncated`(≤ MAX_REASON_CHARS 且保留综合分行)、`render_new_ticket_multiline_reason`、`reminder_mentions_calibration`
- [ ] **Step 2–4:** FAIL → 实现 → PASS
- [ ] **Step 5:** commit `feat(factor): 工单与提醒的触发因子明细渲染`

### Task 7: 编排(收盘后计算 + 开盘前复核 + 初筛),IO 全注入

**Files:**
- Create: `src/trade/factor_signals.rs`
- Modify: `src/trade/mod.rs`

**Interfaces:**
- Consumes: Tasks 1–6
- Produces:
  - `pub trait FactorData`(全部 IO 的注入点,测试用内存实现):
    - `fn universe(&mut self) -> Result<Vec<UniverseRow>>`;`pub struct UniverseRow{ pub code:String, pub name:String, pub market_cap:Option<f64>, pub pe_ttm:Option<f64>, pub pb:Option<f64>, pub industry:Option<String> }`
    - `fn bars(&mut self, code:&str) -> Result<Vec<StockBar>>`(样本与核心池共用,实现内带缓存与限速)
    - `fn index_bars(&mut self, code:&str) -> Result<Vec<StockBar>>`("000300"、"000852")
    - `fn flow10(&mut self, code:&str) -> Result<Option<f64>>`(10 日主力净流入/成交额)
    - `fn fundamentals(&mut self, code:&str) -> Result<(Option<f64>,Option<f64>)>`(最近年报 ROE、归母净利同比,按公告日对齐由实现负责)
    - `fn announcements(&mut self, code:&str) -> Result<Vec<NewsItem>>`、`fn flash(&mut self) -> Result<Vec<NewsItem>>`
    - `fn ai(&mut self, cfg:&AiConfig, system:&str, user:&str) -> Result<String>`
    - `fn risk_flags(&mut self, code:&str) -> Result<Vec<String>>`(ST/上市<60日/30日内大额解禁/5日内减持预披露;实现可部分返回空并在 notes 里记缺失)
  - `pub struct FactorCfg`(见 Task 8)
  - `pub fn core_pool(conn:&Connection, user_id:i64, strategy:&StrategyDef) -> Result<CorePool>`;`pub struct CorePool{ pub codes:Vec<String>, pub held:HashMap<String, rules::Holding> }`:实盘 `trade_positions`(qty>0,calibrated=true,`last_buy_date`,`buy_drivers` 来自 `latest_buy_drivers`)∪ 推送配置 `stocks`(不在实盘持仓的 → calibrated=false, qty 0)∪ `diagnose_stocks` ∪ `realtime_watch_stocks` ∪ `strategy.pool`;只保留 6 位沪深代码,去重排序
  - `pub fn compute_close(conn:&mut Connection, data:&mut dyn FactorData, cfg:&FactorCfg, now:NaiveDateTime) -> Result<CloseReport>`:
    1. 非交易日(`calendar::is_trading_day`)→ skipped
    2. 全局一次(按 `trade_factor_market` 当日行判断是否已算):universe → 取市值前 `sample_size` 只为样本 → bars(最后一根≠今天的剔除)→ 样本因子 + `zscores` + 样本综合分分布 → regime(指数 + `breadth` + 成交额比)→ 初筛候选(样本外的全 A 不拉 K 线:候选 = 样本中排除 risk_flags/ST 后按综合分取前 `screen_top_n`,附前 2 个贡献因子)→ `put_market`。权重取 `latest_weights` 否则 `default_prior()`,再 `cap_ai(..., 0.15)`(AI IC 达标后放开由 Task 8 写入的权重决定)
    3. 每个有 `kind=="factor"` 且状态 Paper/Admitted 策略的用户:`core_pool` → 每只:`has_plan` 已有则跳过;bars 最后一根≠今天 → 17 点后 idle「当日无 K 线(停牌?)」否则计入 pending;因子 = bar + valuation + flow + fundamentals(各自失败只记缺失)+ IndustryRs(该股行业在样本中的 20 日平均收益 − 样本整体 20 日平均收益,按行业横截面 z)+ Policy(用户市场 AI 结果里该行业分);用户 AI:`PushConfig.ai` 启用且未超 `ai_daily_cap` → 市场 verdict(每用户每日 1 次,缓存)+ 个股 verdict(仅当日有公告/提及该股的快讯时调用;缓存);规则否决 + AI veto 合并为 `Veto`;`rules::decide`;写 `trade_factor_scores` 与计划(Buy → `cash = base_cash × multiplier`;Sell → side Sell,risk 标记按 Action;Remind → 计划 idle + 收集提醒;Hold/Idle → idle)
    4. `CloseReport{ skipped_closed, planned, idle, pending, reminders:Vec<(i64,String,String)>, errors }`
  - `pub fn preopen_check(conn:&mut Connection, data:&mut dyn FactorData, cfg:&FactorCfg, now:NaiveDateTime) -> Result<PreopenReport>`:只在交易日 `preopen_hour:minute`–09:15 执行一次/日(用 `trade_factor_ai` 的 phase='preopen' 行做幂等);每个 factor 用户:核心池里有当日计划或持仓的代码,取上次收盘分析之后的新公告 + 快讯,无新内容不调 AI;veto → 该码今日买入计划 `settle_plan(Dropped,"开盘前 AI 否决:…")`;force_sell 且实盘持仓 → `upsert_risk_sell`(basis_date = 上一交易日);未校准持仓 → 提醒
  - `pub fn refresh_weights(conn:&Connection, data:&mut dyn FactorData, cfg:&FactorCfg, now) -> Result<bool>`:当月无权重或距上次 ≥ 28 天才算;样本 bars → `panel_ic` → `derive_weights`;AI IC:`trade_factor_scores` 中 ai 非空且满 60 个不同 basis_date 时,算 AI 情绪与其后 20 日收益的 rank IC:IC>0.03 且 IR>0.3 → cap 放到 0.30;IC<0 → cap 0.05;否则 0.15;cap 写入权重 JSON 的 `ai_cap` 字段
- 第 2 步全局结果在同一进程内按日缓存,多个用户共用

- [ ] **Step 1: 写失败测试**(内存库 `store::migrate` + `MockData` 实现 `FactorData`)
  - `core_pool_unions_sources_and_marks_calibration`
  - `close_compute_plans_buy_with_factor_reason`(断言计划 reason 含「触发因子」与「综合分」)
  - `suspended_stock_is_idle_not_error`
  - `no_ai_config_still_plans_with_note`
  - `ai_daily_cap_respected`(cap=1 时只调一次 AI)
  - `push_only_holding_sell_becomes_reminder`
  - `rerun_is_idempotent`(第二次运行 planned 不增、AI 不再调用)
  - `preopen_veto_drops_buy_plan`、`preopen_force_sell_idempotent`
  - `non_trading_day_skips`
  - `refresh_weights_monthly_only`
- [ ] **Step 2–4:** FAIL → 实现 → `cargo test --lib trade::factor_signals` PASS
- [ ] **Step 5:** commit `feat(trade): 多因子编排——收盘后打分出计划、开盘前 AI 复核、月度定权`

### Task 8: 配置、真实数据实现、线程与日报

**Files:**
- Modify: `src/trade/config.rs`(新增 `[trade.factor]` → `FactorCfg`,serde default + `validate`;字段:`enabled=true, compute_hour=15, compute_minute=40, cutoff_hour=21, retry_minutes=15, preopen_hour=8, preopen_minute=40, base_cash=20000.0, buy_pct=0.90, sell_pct=0.40, min_hold_days=5, rebuy_cooldown_days=10, defense_boost=0.5, ai_daily_cap=60, ai_weight_cap=0.15, screen_top_n=20, sample_size=800, fetch_interval_ms=300`;校验:0<sell_pct<buy_pct<1、各时刻合法、sample_size∈[100,2000]、ai_weight_cap∈[0,0.5])
- Modify: `src/stock/data/universe.rs`(`Listing` 加 `industry:Option<String>`,快照请求列加 `BOARD_NAME`;CSV 读写兼容旧文件无该列)
- Create: `src/trade/factor_thread.rs`:`RealFactorData`(实现 `FactorData`:universe 用 `universe::load_or_fetch`;bars 用 `cache::load_resolved_with`(改为 `pub`)注入 `tencent::fetch`、缓存目录 `.cache/stock`、`fresh_after = daily_signals::kline_fresh_after(today)`、每次网络抓取后 sleep `fetch_interval_ms`;index_bars 用 Secid{market:1, code};flow10 用东财 `push2his.eastmoney.com/api/qt/stock/fflow/daykline/get?lmt=10&klt=101&secid={secid}&fields1=f1,f2,f3,f7&fields2=f51,f52,f53,f54,f55,f56,f57` 的主力净流入 f52 求和 ÷ 10 日成交额(成交额取 K 线 volume×close 近似,记录为近似);fundamentals 用 `fundamentals::load_or_fetch` 取 `annuals()` 最新;risk_flags:名称含 ST、K 线根数<60;解禁/减持数据源实测可用则接入,否则返回空并在 market notes 记「解禁/减持数据未接入」;ai 用 `crate::ai::chat(cfg, sys, user, 900, 0.1)`) + `spawn(db_path, cfg:TradeCfg)` 循环:每 60 秒一轮,`catch_unwind` 防 panic;收盘计算按 `compute_*`/`cutoff_hour`/`retry_minutes` 节奏(复用 `daily_signals::ComputeState` 思路,pending=0 且无错误则当日完成);随后 `refresh_weights`;开盘前窗口跑 `preopen_check`;提醒经 `notify::PushNotifier` 发送
- Modify: 启动交易线程处(`src/trade/daemon.rs` 或 push 守护里 spawn trade-eval 的同一位置)按 `cfg.factor.enabled` spawn `trade-factor`
- Modify: `src/trade/report.rs`:`DailyReport` 加 `factor: Option<FactorDigest>`(当日 `trade_factor_market` 的环境档 + notes、该用户市场 AI 摘要、初筛候选前 N 及入选因子、本月权重变化 >0.03 的因子);用户有 factor 策略才填;渲染为「多因子」区块,沿用现有限长
- Modify: `config.toml` 注释段加 `# [trade.factor]` 示例;`README.md` 交易章节补一段说明

- [ ] **Step 1: 写失败测试**:`factor_cfg_defaults_valid`、`factor_cfg_rejects_inverted_pcts`、`listing_csv_without_industry_still_reads`、`daily_report_includes_factor_digest`、`daily_report_omits_factor_without_strategy`;`#[ignore] smoke_real_factor_data_600519`(bars/flow10/fundamentals/announcements 全部非空)
- [ ] **Step 2–4:** FAIL → 实现 → PASS
- [ ] **Step 5:** commit `feat(trade): trade-factor 线程、真实数据源、[trade.factor] 配置与日报多因子区块`

### Task 9: 全量验证与端到端冒烟

- [ ] **Step 1:** `cargo build --release` 无警告;`cargo clippy --all-targets -- -D warnings`
- [ ] **Step 2:** `cargo test` 全绿(含原有全部测试)
- [ ] **Step 3:** `cargo test -- --ignored smoke_` 跑联网冒烟,记录结果
- [ ] **Step 4:** 端到端:临时库副本上创建 `kind=factor` 策略(提交 → 直接 Paper),手动调用一次 `compute_close`(写一个 `#[ignore]` 集成测试 `tests/factor_e2e.rs`,用 `RealFactorData` + 临时 sqlite + 推送配置含 2 只股票),打印计划 reason,目测因子明细与 spec §6 一致
- [ ] **Step 5:** commit 收尾修正;更新记忆中的项目进度
