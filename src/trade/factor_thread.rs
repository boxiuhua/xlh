//! trade-factor 线程:真实数据源 `RealFactorData` + 调度(开盘前复核、收盘后打分、月度定权、
//! 收盘结论推送)。独立线程:全样本 K 线同步耗时较长,不能挡住评估线程与止损监听。

use crate::ai::AiConfig;
use crate::stock::data::fundamentals::{self, FinReport};
use crate::stock::data::secid::Secid;
use crate::stock::data::{cache, tencent, universe, StockBar};
use crate::stock::factor::news::{self, NewsItem};
use crate::trade::config::{FactorCfg, TradeCfg};
use crate::trade::factor_signals::{self, FactorData, FactorState, UniverseRow};
use crate::trade::notify::{Notifier, PushNotifier};
use crate::trade::store;
use anyhow::{anyhow, Result};
use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const CACHE_DIR: &str = ".cache/stock";
/// 财报缓存与 K 线缓存同名(`{market}_{code}.csv`),必须分目录;与 web 端共用同一目录。
const FUNDAMENTALS_DIR: &str = ".cache/fundamentals";

/// 年报按公告期对齐:Y 年年报最晚次年 4 月 30 日披露,之前只能用 Y-1 年年报。
pub fn pit_annual(reports: &[FinReport], today: NaiveDate) -> Option<&FinReport> {
    fundamentals::annuals(reports)
        .into_iter()
        .filter(|r| {
            NaiveDate::from_ymd_opt(r.date.year() + 1, 4, 30)
                .is_some_and(|deadline| deadline < today)
        })
        .max_by_key(|r| r.date)
}

/// 工作日 [compute, cutoff) 内、当日未完成、距上次尝试已满 retry_minutes。
pub fn compute_due(now: NaiveDateTime, cfg: &FactorCfg, st: &FactorState) -> bool {
    let t = now.time();
    !crate::stock::realtime::calendar::is_weekend(now.date())
        && t >= hm(cfg.compute_hour, cfg.compute_minute)
        && t < hm(cfg.cutoff_hour, 0)
        && st.done_for != Some(now.date())
        && st
            .last_attempt
            .is_none_or(|a| a.date() != now.date() || (now - a).num_minutes() >= cfg.retry_minutes)
}

fn secid_of(code: &str) -> Secid {
    Secid {
        market: if code.starts_with('6') { 1 } else { 0 },
        code: code.to_string(),
    }
}

pub struct RealFactorData {
    cfg: FactorCfg,
    today: NaiveDate,
    cache_dir: PathBuf,
    universe: Option<Vec<UniverseRow>>,
    names: HashMap<String, String>,
    bars: HashMap<String, Vec<StockBar>>,
    /// 公告按代码缓存:打分与风险否决共用,一轮只抓一次
    ann: HashMap<String, Vec<NewsItem>>,
    flash: Option<Vec<NewsItem>>,
}

impl RealFactorData {
    pub fn new(cfg: FactorCfg, today: NaiveDate) -> Self {
        Self {
            cfg,
            today,
            cache_dir: PathBuf::from(CACHE_DIR),
            universe: None,
            names: HashMap::new(),
            bars: HashMap::new(),
            ann: HashMap::new(),
            flash: None,
        }
    }

    fn load_bars(&mut self, secid: Secid) -> Result<Vec<StockBar>> {
        let key = secid.cache_key();
        if let Some(b) = self.bars.get(&key) {
            return Ok(b.clone());
        }
        let start = self.today - chrono::Duration::days(400);
        let fresh_after = crate::trade::daily_signals::kline_fresh_after(self.today);
        let interval = self.cfg.fetch_interval_ms;
        let b = cache::load_resolved_with(
            &secid,
            &self.cache_dir,
            start,
            self.today,
            Some(fresh_after),
            |s| {
                // 只有真正联网时才限速
                std::thread::sleep(std::time::Duration::from_millis(interval));
                tencent::fetch(s)
            },
        )?;
        self.bars.insert(key, b.clone());
        Ok(b)
    }
}

fn http() -> Result<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .local_address(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))
        .build()
        .map_err(|e| anyhow!("构建HTTP客户端失败: {e}"))
}

/// 东财资金流日线 → 近 10 日主力净占比(f57,%)均值 / 100。
pub fn parse_flow10(body: &str) -> Result<Option<f64>> {
    let v: serde_json::Value =
        serde_json::from_str(body).map_err(|e| anyhow!("解析资金流JSON失败: {e}"))?;
    let Some(lines) = v.pointer("/data/klines").and_then(|x| x.as_array()) else {
        return Ok(None);
    };
    let pcts: Vec<f64> = lines
        .iter()
        .filter_map(|l| l.as_str()?.split(',').nth(6)?.parse::<f64>().ok())
        .filter(|x| x.is_finite())
        .collect();
    if pcts.is_empty() {
        return Ok(None);
    }
    Ok(Some(pcts.iter().sum::<f64>() / pcts.len() as f64 / 100.0))
}

impl FactorData for RealFactorData {
    fn universe(&mut self) -> Result<Vec<UniverseRow>> {
        if let Some(u) = &self.universe {
            return Ok(u.clone());
        }
        let date = universe::latest_trade_date()?;
        let mut rows = universe::load_or_fetch(&self.cache_dir, date)?;
        // 旧缓存没有行业列:重抓一次
        if rows.iter().all(|r| r.industry.is_none()) {
            rows = universe::fetch_all(date)?;
            universe::write_csv(&self.cache_dir.join(format!("universe_{date}.csv")), &rows)?;
        }
        let out: Vec<UniverseRow> = rows
            .into_iter()
            .filter(|r| r.market == 0 || r.market == 1)
            .map(|r| UniverseRow {
                code: r.code,
                name: r.name,
                market_cap: r.market_cap,
                pe_ttm: r.pe_ttm,
                pb: r.pb_mrq,
                industry: r.industry,
            })
            .collect();
        self.names = out
            .iter()
            .map(|r| (r.code.clone(), r.name.clone()))
            .collect();
        self.universe = Some(out.clone());
        Ok(out)
    }

    fn bars(&mut self, code: &str) -> Result<Vec<StockBar>> {
        self.load_bars(secid_of(code))
    }

    fn index_bars(&mut self, code: &str) -> Result<Vec<StockBar>> {
        self.load_bars(Secid {
            market: 1,
            code: code.to_string(),
        })
    }

    fn flow10(&mut self, code: &str) -> Result<Option<f64>> {
        let s = secid_of(code);
        let url = format!(
            "https://push2his.eastmoney.com/api/qt/stock/fflow/daykline/get?lmt=10&klt=101&secid={}&fields1=f1,f2,f3,f7&fields2=f51,f52,f53,f54,f55,f56,f57",
            s.param()
        );
        let body = http()?
            .get(url)
            .header("Referer", "https://data.eastmoney.com/")
            .header("User-Agent", "Mozilla/5.0")
            .send()
            .and_then(|r| r.text())
            .map_err(|e| anyhow!("资金流请求失败: {e}"))?;
        parse_flow10(&body)
    }

    fn fundamentals(&mut self, code: &str) -> Result<(Option<f64>, Option<f64>)> {
        let reports =
            fundamentals::load_or_fetch(code, Path::new(FUNDAMENTALS_DIR), 7, self.today)?;
        Ok(match pit_annual(&reports, self.today) {
            Some(r) => (r.roe, r.net_profit_yoy),
            None => (None, None),
        })
    }

    fn announcements(&mut self, code: &str) -> Result<Vec<NewsItem>> {
        if let Some(a) = self.ann.get(code) {
            return Ok(a.clone());
        }
        let a = news::fetch_announcements(code)?;
        self.ann.insert(code.to_string(), a.clone());
        Ok(a)
    }

    fn now(&mut self) -> Option<NaiveDateTime> {
        Some(chrono::Local::now().naive_local())
    }

    fn flash(&mut self) -> Result<Vec<NewsItem>> {
        if let Some(f) = &self.flash {
            return Ok(f.clone());
        }
        let f = news::fetch_flash()?;
        self.flash = Some(f.clone());
        Ok(f)
    }

    fn ai(&mut self, cfg: &AiConfig, system: &str, user: &str) -> Result<String> {
        crate::ai::chat(cfg, system, user, 900, 0.1)
    }

    fn risk_flags(&mut self, code: &str) -> Result<Vec<String>> {
        let mut flags = Vec::new();
        if self.names.get(code).is_some_and(|n| n.contains("ST")) {
            flags.push("ST 股".to_string());
        }
        if self.bars(code).map(|b| b.len() < 60).unwrap_or(false) {
            flags.push("上市不足 60 个交易日".to_string());
        }
        let ann = self.announcements(code).unwrap_or_default();
        flags.extend(announcement_flags(&ann, self.today));
        Ok(flags)
    }
}

/// 公告标题里的减持预披露(近 5 日)与限售股解禁(近 10 日)。
pub fn announcement_flags(items: &[NewsItem], today: NaiveDate) -> Vec<String> {
    let within = |n: &NewsItem, days: i64| (today - n.time.date()).num_days() <= days;
    let mut flags = Vec::new();
    if let Some(n) = items.iter().find(|n| {
        within(n, 5)
            && n.title.contains("减持")
            && (n.title.contains("计划") || n.title.contains("预披露"))
    }) {
        flags.push(format!("近 5 日减持预披露:{}", n.title));
    }
    if let Some(n) = items.iter().find(|n| {
        within(n, 10) && (n.title.contains("解除限售") || n.title.contains("限售股上市流通"))
    }) {
        flags.push(format!("近期限售股解禁:{}", n.title));
    }
    flags
}

/// 当天收盘计算是否结束(之后发收盘结论、检查月度定权)。
pub fn close_finished(r: &factor_signals::CloseReport) -> bool {
    // 逐只的错误(风险数据、AI 等)只记日志;只有待重试项才阻止当天完成
    r.skipped_closed || r.pending == 0
}

fn hm(h: u32, m: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(h, m, 0).expect("配置已校验时刻合法")
}

fn send(conn: &rusqlite::Connection, n: &dyn Notifier, msgs: &[(i64, String, String)]) {
    for (uid, t, md) in msgs {
        if let Err(e) = n.notify(conn, *uid, t, md) {
            eprintln!("[trade-factor] 用户 {uid} 推送失败: {e:#}");
        }
    }
}

pub fn spawn(
    db_path: PathBuf,
    cfg: TradeCfg,
    warn_days: i64,
    grace_days: i64,
) -> std::io::Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new()
        .name("trade-factor".into())
        .spawn(move || run_loop(&db_path, cfg.factor, warn_days, grace_days))
}

fn run_loop(db_path: &Path, cfg: FactorCfg, warn_days: i64, grace_days: i64) {
    let mut conn = loop {
        match crate::web::auth::store::open(db_path).and_then(|c| store::migrate(&c).map(|_| c)) {
            Ok(c) => break c,
            Err(e) => {
                eprintln!("[trade-factor] 打开数据库失败,60 秒后重试: {e:#}");
                std::thread::sleep(std::time::Duration::from_secs(60));
            }
        }
    };
    println!(
        "多因子线程已启动(收盘后 {:02}:{:02} 起计算)",
        cfg.compute_hour, cfg.compute_minute
    );
    let notifier = PushNotifier {
        warn_days,
        grace_days,
    };
    let mut st = FactorState::default();
    let mut weights_checked: Option<NaiveDate> = None;
    let mut has_targets = false;
    loop {
        let now = chrono::Local::now().naive_local();
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if st.market.as_ref().is_some_and(|m| m.day != now.date()) {
                st.market = None;
            }
            let mut data = RealFactorData::new(cfg.clone(), now.date());
            match factor_signals::preopen_check(&mut conn, &mut data, &cfg, now) {
                Ok(r) => {
                    send(&conn, &notifier, &r.reminders);
                    if r.ran {
                        println!(
                            "[trade-factor] 开盘前复核:否决 {} 条、风险卖出 {} 条",
                            r.vetoed, r.risk_sells
                        );
                    }
                }
                Err(e) => eprintln!("[trade-factor] 开盘前复核失败: {e:#}"),
            }
            if compute_due(now, &cfg, &st) {
                st.last_attempt = Some(now);
                match factor_signals::compute_close(&mut conn, &mut data, &cfg, &mut st, now) {
                    Ok(r) => {
                        for e in &r.errors {
                            eprintln!("[trade-factor] {e}");
                        }
                        send(&conn, &notifier, &r.reminders);
                        println!(
                            "[trade-factor] 收盘打分:计划 {} 条、无操作 {} 条、待重试 {} 条",
                            r.planned, r.idle, r.pending
                        );
                        has_targets = !r.no_targets;
                        if close_finished(&r) {
                            st.done_for = Some(now.date());
                            if !r.skipped_closed {
                                send_digests(&conn, &notifier, now.date());
                            }
                        }
                    }
                    Err(e) => eprintln!("[trade-factor] 收盘打分失败: {e:#}"),
                }
            }
            // 每天收盘计算完成后检查一次是否到了月度定权
            // 没有多因子策略时不定权(要抓全市场清单与 300 只 K 线)
            if st.done_for == Some(now.date()) && weights_checked != Some(now.date()) && has_targets
            {
                weights_checked = Some(now.date());
                match factor_signals::refresh_weights(&conn, &mut data, &cfg, now) {
                    Ok(true) => println!("[trade-factor] 因子权重已按 IC 检验更新"),
                    Ok(false) => {}
                    Err(e) => eprintln!("[trade-factor] 因子定权失败: {e:#}"),
                }
            }
        }));
        std::thread::sleep(std::time::Duration::from_secs(60));
    }
}

/// 收盘计算完成后,给有多因子策略的用户推送收盘结论。
fn send_digests(conn: &rusqlite::Connection, n: &dyn Notifier, day: NaiveDate) {
    let users = match store::users_with_strategies(conn) {
        Ok(u) => u,
        Err(e) => {
            eprintln!("[trade-factor] 读取用户失败: {e:#}");
            return;
        }
    };
    for uid in users {
        let has_factor = store::list_strategies(conn, uid)
            .map(|v| v.iter().any(|s| s.kind == "factor"))
            .unwrap_or(false);
        if !has_factor {
            continue;
        }
        match factor_signals::take_digest(conn, uid, day, chrono::Local::now().naive_local()) {
            Ok(Some((t, md))) => send(conn, n, &[(uid, t, md)]),
            Ok(None) => {}
            Err(e) => eprintln!("[trade-factor] 用户 {uid} 收盘结论生成失败: {e:#}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stock::factor::news::NewsKind;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn rep(y: i32, roe: f64) -> FinReport {
        FinReport {
            date: d(y, 12, 31),
            revenue: None,
            revenue_yoy: None,
            net_profit: None,
            net_profit_yoy: Some(10.0),
            roe: Some(roe),
            gross_margin: None,
            bps: None,
            eps: None,
        }
    }

    #[test]
    fn announcements_are_cached_for_risk_flags() {
        let today = d(2026, 10, 30);
        let mut data = RealFactorData::new(FactorCfg::default(), today);
        let bars: Vec<StockBar> = (0..100)
            .map(|i| StockBar {
                date: today - chrono::Duration::days(100 - i),
                open: 1.0,
                high: 1.0,
                low: 1.0,
                close: 1.0,
                volume: 1.0,
                adj_close: 1.0,
            })
            .collect();
        data.bars.insert(secid_of("600000").cache_key(), bars);
        data.ann.insert(
            "600000".into(),
            vec![NewsItem {
                id: "ann:x".into(),
                title: "关于股东减持股份计划的预披露公告".into(),
                summary: String::new(),
                time: today.and_hms_opt(18, 0, 0).unwrap(),
                kind: NewsKind::Announcement,
                codes: vec![],
            }],
        );
        let f = data.risk_flags("600000").unwrap();
        assert!(f.iter().any(|x| x.contains("减持")), "{f:?}");
        assert_eq!(data.announcements("600000").unwrap().len(), 1);
    }

    #[test]
    fn close_finished_ignores_per_code_errors() {
        use crate::trade::factor_signals::CloseReport;
        let mut r = CloseReport {
            errors: vec!["600519 风险数据加载失败".into()],
            ..CloseReport::default()
        };
        assert!(close_finished(&r), "逐只错误不能把当天卡成永不完成");
        r.pending = 1;
        assert!(!close_finished(&r));
        r.skipped_closed = true;
        assert!(close_finished(&r));
    }

    #[test]
    fn fundamentals_cache_does_not_collide_with_kline_cache() {
        // 两者都按 `{market}_{code}.csv` 命名,同目录会互相覆盖
        assert_ne!(FUNDAMENTALS_DIR, CACHE_DIR);
    }

    #[test]
    fn pit_annual_respects_disclosure_deadline() {
        let reports = vec![rep(2025, 20.0), rep(2024, 15.0), rep(2023, 12.0)];
        assert_eq!(pit_annual(&reports, d(2026, 3, 1)).unwrap().roe, Some(15.0));
        assert_eq!(pit_annual(&reports, d(2026, 5, 1)).unwrap().roe, Some(20.0));
        assert!(pit_annual(&reports, d(2024, 1, 1)).is_none());
    }

    #[test]
    fn compute_due_respects_window_and_retry() {
        let cfg = FactorCfg::default();
        let at = |h, m| d(2026, 10, 30).and_hms_opt(h, m, 0).unwrap();
        let mut st = FactorState::default();
        assert!(!compute_due(at(15, 39), &cfg, &st));
        assert!(compute_due(at(15, 40), &cfg, &st));
        st.last_attempt = Some(at(15, 40));
        assert!(!compute_due(at(15, 50), &cfg, &st));
        assert!(compute_due(at(15, 55), &cfg, &st));
        st.done_for = Some(d(2026, 10, 30));
        assert!(!compute_due(at(16, 30), &cfg, &st));
        assert!(
            !compute_due(
                d(2026, 10, 31).and_hms_opt(16, 0, 0).unwrap(),
                &cfg,
                &FactorState::default()
            ),
            "周六"
        );
        assert!(
            !compute_due(at(21, 0), &cfg, &FactorState::default()),
            "截止后"
        );
    }

    #[test]
    fn parse_flow10_averages_main_pct() {
        let body = r#"{"data":{"klines":["2026-10-29,1,2,3,4,5,2.0","2026-10-30,1,2,3,4,5,4.0"]}}"#;
        assert!((parse_flow10(body).unwrap().unwrap() - 0.03).abs() < 1e-12);
        assert_eq!(parse_flow10(r#"{"data":null}"#).unwrap(), None);
    }

    #[test]
    fn announcement_flags_detect_reduction_and_unlock() {
        let t = |m, day| d(2026, m, day).and_hms_opt(18, 0, 0).unwrap();
        let item = |title: &str, time| NewsItem {
            id: "ann:1".into(),
            title: title.into(),
            summary: String::new(),
            time,
            kind: NewsKind::Announcement,
            codes: vec![],
        };
        let today = d(2026, 10, 30);
        let items = vec![
            item("某公司:关于股东减持股份计划的预披露公告", t(10, 28)),
            item("某公司:关于限售股上市流通的提示性公告", t(10, 25)),
            item("某公司:关于股东减持计划的公告", t(10, 1)), // 太早
        ];
        let f = announcement_flags(&items, today);
        assert_eq!(f.len(), 2, "{f:?}");
        assert!(f.iter().any(|x| x.contains("减持")));
        assert!(f.iter().any(|x| x.contains("解禁")));
        assert!(announcement_flags(&items[2..], today).is_empty());
    }

    #[test]
    #[ignore]
    fn smoke_real_factor_data_600519() {
        let today = chrono::Local::now().date_naive();
        let mut d = RealFactorData::new(FactorCfg::default(), today);
        assert!(d.bars("600519").unwrap().len() > 200);
        assert!(d.index_bars("000300").unwrap().len() > 200);
        println!("flow10 = {:?}", d.flow10("600519").unwrap());
        println!("fund = {:?}", d.fundamentals("600519").unwrap());
        assert!(!d.announcements("600519").unwrap().is_empty());
        let u = d.universe().unwrap();
        assert!(u.len() > 4000);
        assert!(u.iter().filter(|r| r.industry.is_some()).count() > 4000);
        println!("flags = {:?}", d.risk_flags("600519").unwrap());
    }
}
