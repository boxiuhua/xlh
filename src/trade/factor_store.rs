//! 多因子存储:打分快照、AI 研判缓存、因子权重、每日全局市场结论。所有个人数据按 user_id 隔离。

use crate::trade::model::{fmt_ts, DATE_FMT};
use anyhow::{Context, Result};
use chrono::{NaiveDate, NaiveDateTime};
use rusqlite::{params, Connection, OptionalExtension};

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS trade_factor_scores (
  user_id       INTEGER NOT NULL,
  strategy_id   INTEGER NOT NULL,
  code          TEXT NOT NULL,
  basis_date    TEXT NOT NULL,
  score         REAL NOT NULL,
  pct           REAL NOT NULL,
  regime        TEXT NOT NULL,
  contributions TEXT NOT NULL,
  ai            TEXT,
  drivers       TEXT NOT NULL,
  action        TEXT NOT NULL,
  created_at    TEXT NOT NULL,
  PRIMARY KEY (user_id, code, basis_date)
);
CREATE TABLE IF NOT EXISTS trade_factor_ai (
  user_id    INTEGER NOT NULL,
  day        TEXT NOT NULL,
  subject    TEXT NOT NULL,
  phase      TEXT NOT NULL,
  verdict    TEXT NOT NULL,
  created_at TEXT NOT NULL,
  PRIMARY KEY (user_id, day, subject, phase)
);
CREATE TABLE IF NOT EXISTS trade_factor_weights (
  as_of      TEXT PRIMARY KEY,
  weights    TEXT NOT NULL,
  ic         TEXT NOT NULL,
  created_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS trade_factor_market (
  day        TEXT PRIMARY KEY,
  regime     TEXT NOT NULL,
  notes      TEXT NOT NULL,
  candidates TEXT NOT NULL,
  created_at TEXT NOT NULL
);
"#;

pub fn migrate(conn: &Connection) -> Result<()> {
    conn.execute_batch(SCHEMA).context("建多因子表失败")
}

#[derive(Debug, Clone, PartialEq)]
pub struct FactorScoreRow {
    pub user_id: i64,
    pub strategy_id: i64,
    pub code: String,
    pub basis_date: NaiveDate,
    pub score: f64,
    pub pct: f64,
    pub regime: String,
    /// `Scored` 的 JSON
    pub contributions: String,
    /// `StockVerdict` 的 JSON
    pub ai: Option<String>,
    /// 贡献前 2 的因子 key 的 JSON 数组
    pub drivers: String,
    pub action: String,
}

pub fn put_factor_score(conn: &Connection, r: &FactorScoreRow, now: NaiveDateTime) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO trade_factor_scores
           (user_id, strategy_id, code, basis_date, score, pct, regime, contributions, ai, drivers, action, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            r.user_id,
            r.strategy_id,
            r.code,
            r.basis_date.format(DATE_FMT).to_string(),
            r.score,
            r.pct,
            r.regime,
            r.contributions,
            r.ai,
            r.drivers,
            r.action,
            fmt_ts(now)
        ],
    )
    .context("写入因子打分失败")?;
    Ok(())
}

pub fn get_factor_score(
    conn: &Connection,
    user_id: i64,
    code: &str,
    date: NaiveDate,
) -> Result<Option<FactorScoreRow>> {
    conn.query_row(
        "SELECT strategy_id, score, pct, regime, contributions, ai, drivers, action
         FROM trade_factor_scores WHERE user_id = ?1 AND code = ?2 AND basis_date = ?3",
        params![user_id, code, date.format(DATE_FMT).to_string()],
        |r| {
            Ok(FactorScoreRow {
                user_id,
                strategy_id: r.get(0)?,
                code: code.to_string(),
                basis_date: date,
                score: r.get(1)?,
                pct: r.get(2)?,
                regime: r.get(3)?,
                contributions: r.get(4)?,
                ai: r.get(5)?,
                drivers: r.get(6)?,
                action: r.get(7)?,
            })
        },
    )
    .optional()
    .context("读取因子打分失败")
}

/// 该用户该策略对该代码最近一次 action='buy' 的驱动因子 key。
pub fn latest_buy_drivers(
    conn: &Connection,
    user_id: i64,
    strategy_id: i64,
    code: &str,
) -> Result<Vec<String>> {
    let json: Option<String> = conn
        .query_row(
            "SELECT drivers FROM trade_factor_scores
             WHERE user_id = ?1 AND strategy_id = ?2 AND code = ?3 AND action = 'buy'
             ORDER BY basis_date DESC LIMIT 1",
            params![user_id, strategy_id, code],
            |r| r.get(0),
        )
        .optional()?;
    Ok(match json {
        Some(j) => serde_json::from_str(&j).context("驱动因子 JSON 损坏")?,
        None => Vec::new(),
    })
}

pub fn get_ai(
    conn: &Connection,
    user_id: i64,
    day: NaiveDate,
    subject: &str,
    phase: &str,
) -> Result<Option<String>> {
    conn.query_row(
        "SELECT verdict FROM trade_factor_ai WHERE user_id = ?1 AND day = ?2 AND subject = ?3 AND phase = ?4",
        params![user_id, day.format(DATE_FMT).to_string(), subject, phase],
        |r| r.get(0),
    )
    .optional()
    .context("读取 AI 研判缓存失败")
}

pub fn put_ai(
    conn: &Connection,
    user_id: i64,
    day: NaiveDate,
    subject: &str,
    phase: &str,
    verdict: &str,
    now: NaiveDateTime,
) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO trade_factor_ai (user_id, day, subject, phase, verdict, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            user_id,
            day.format(DATE_FMT).to_string(),
            subject,
            phase,
            verdict,
            fmt_ts(now)
        ],
    )
    .context("写入 AI 研判缓存失败")?;
    Ok(())
}

/// 该用户该代码在 `before` 之前最近一次打分的动作。
pub fn prev_action(
    conn: &Connection,
    user_id: i64,
    code: &str,
    before: NaiveDate,
) -> Result<Option<String>> {
    conn.query_row(
        "SELECT action FROM trade_factor_scores
         WHERE user_id = ?1 AND code = ?2 AND basis_date < ?3
         ORDER BY basis_date DESC LIMIT 1",
        params![user_id, code, before.format(DATE_FMT).to_string()],
        |r| r.get(0),
    )
    .optional()
    .context("读取上次打分动作失败")
}

/// 当日已缓存的 AI 调用次数(每次调用都落一行,失败也落;`__` 开头的标记行不计)。
pub fn ai_calls_on(conn: &Connection, user_id: i64, day: NaiveDate) -> Result<usize> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM trade_factor_ai WHERE user_id = ?1 AND day = ?2 AND substr(subject, 1, 2) != '__'",
        params![user_id, day.format(DATE_FMT).to_string()],
        |r| r.get(0),
    )?;
    Ok(n as usize)
}

pub fn put_weights(
    conn: &Connection,
    as_of: NaiveDate,
    weights: &str,
    ic: &str,
    now: NaiveDateTime,
) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO trade_factor_weights (as_of, weights, ic, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![as_of.format(DATE_FMT).to_string(), weights, ic, fmt_ts(now)],
    )
    .context("写入因子权重失败")?;
    Ok(())
}

/// 最近一次权重:(as_of, weights JSON, ic JSON)。
pub fn latest_weights(conn: &Connection) -> Result<Option<(NaiveDate, String, String)>> {
    let row: Option<(String, String, String)> = conn
        .query_row(
            "SELECT as_of, weights, ic FROM trade_factor_weights ORDER BY as_of DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    row.map(|(d, w, ic)| {
        Ok((
            NaiveDate::parse_from_str(&d, DATE_FMT).context("权重日期格式错误")?,
            w,
            ic,
        ))
    })
    .transpose()
}

#[derive(Debug, Clone, PartialEq)]
pub struct MarketRow {
    pub day: NaiveDate,
    pub regime: String,
    /// JSON 字符串数组
    pub notes: String,
    /// JSON 候选数组
    pub candidates: String,
}

pub fn put_market(conn: &Connection, m: &MarketRow, now: NaiveDateTime) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO trade_factor_market (day, regime, notes, candidates, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            m.day.format(DATE_FMT).to_string(),
            m.regime,
            m.notes,
            m.candidates,
            fmt_ts(now)
        ],
    )
    .context("写入市场结论失败")?;
    Ok(())
}

pub fn get_market(conn: &Connection, day: NaiveDate) -> Result<Option<MarketRow>> {
    conn.query_row(
        "SELECT regime, notes, candidates FROM trade_factor_market WHERE day = ?1",
        params![day.format(DATE_FMT).to_string()],
        |r| {
            Ok(MarketRow {
                day,
                regime: r.get(0)?,
                notes: r.get(1)?,
                candidates: r.get(2)?,
            })
        },
    )
    .optional()
    .context("读取市场结论失败")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trade::model::{NewStrategy, StrategyStatus};
    use crate::trade::store;

    fn d(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, day).unwrap()
    }
    fn at(day: u32, h: u32) -> NaiveDateTime {
        d(day).and_hms_opt(h, 0, 0).unwrap()
    }
    fn db() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        store::migrate(&c).unwrap();
        c
    }
    fn row(code: &str, day: u32, action: &str, drivers: &str) -> FactorScoreRow {
        FactorScoreRow {
            user_id: 1,
            strategy_id: 3,
            code: code.into(),
            basis_date: d(day),
            score: 1.2,
            pct: 0.95,
            regime: "neutral".into(),
            contributions: "{}".into(),
            ai: None,
            drivers: drivers.into(),
            action: action.into(),
        }
    }

    #[test]
    fn factor_kind_allows_empty_pool() {
        let c = db();
        let id = store::create_strategy(
            &c,
            &NewStrategy {
                user_id: 1,
                name: "多因子".into(),
                kind: "factor".into(),
                grid_toml: String::new(),
                pool: vec![],
            },
            at(1, 9),
        )
        .unwrap();
        let s = store::get_strategy(&c, 1, id).unwrap().unwrap();
        assert_eq!(s.status, StrategyStatus::Draft);
        // 其它类型仍要求非空池
        assert!(store::create_strategy(
            &c,
            &NewStrategy {
                user_id: 1,
                name: "x".into(),
                kind: "rsi".into(),
                grid_toml: "rsi_window = [14]".into(),
                pool: vec![],
            },
            at(1, 9),
        )
        .is_err());
    }

    #[test]
    fn second_factor_strategy_rejected() {
        let c = db();
        let mk = |name: &str| NewStrategy {
            user_id: 1,
            name: name.into(),
            kind: "factor".into(),
            grid_toml: String::new(),
            pool: vec![],
        };
        store::create_strategy(&c, &mk("a"), at(1, 9)).unwrap();
        let e = store::create_strategy(&c, &mk("b"), at(1, 9)).unwrap_err();
        assert!(e.to_string().contains("多因子"), "{e}");
        // 其他用户不受影响
        store::create_strategy(
            &c,
            &NewStrategy {
                user_id: 2,
                ..mk("c")
            },
            at(1, 9),
        )
        .unwrap();
    }

    #[test]
    fn factor_score_roundtrip() {
        let c = db();
        let r = row("600000", 30, "buy", r#"["mom60x5","flow10"]"#);
        put_factor_score(&c, &r, at(30, 16)).unwrap();
        assert_eq!(
            get_factor_score(&c, 1, "600000", d(30)).unwrap(),
            Some(r.clone())
        );
        assert_eq!(
            get_factor_score(&c, 2, "600000", d(30)).unwrap(),
            None,
            "按用户隔离"
        );
        // 同键覆盖
        let mut r2 = r.clone();
        r2.action = "idle".into();
        put_factor_score(&c, &r2, at(30, 17)).unwrap();
        assert_eq!(
            get_factor_score(&c, 1, "600000", d(30))
                .unwrap()
                .unwrap()
                .action,
            "idle"
        );
    }

    #[test]
    fn latest_buy_drivers_picks_latest_buy() {
        let c = db();
        put_factor_score(&c, &row("600000", 20, "buy", r#"["rev5"]"#), at(20, 16)).unwrap();
        put_factor_score(
            &c,
            &row("600000", 27, "buy", r#"["mom60x5","flow10"]"#),
            at(27, 16),
        )
        .unwrap();
        put_factor_score(&c, &row("600000", 29, "hold", r#"["vol20"]"#), at(29, 16)).unwrap();
        assert_eq!(
            latest_buy_drivers(&c, 1, 3, "600000").unwrap(),
            vec!["mom60x5".to_string(), "flow10".to_string()]
        );
        assert!(latest_buy_drivers(&c, 1, 3, "600036").unwrap().is_empty());
    }

    #[test]
    fn ai_cache_counts_calls() {
        let c = db();
        put_ai(&c, 1, d(30), "market", "close", "{}", at(30, 16)).unwrap();
        put_ai(&c, 1, d(30), "600000", "close", "{}", at(30, 16)).unwrap();
        put_ai(&c, 2, d(30), "600000", "close", "{}", at(30, 16)).unwrap();
        assert_eq!(ai_calls_on(&c, 1, d(30)).unwrap(), 2);
        assert_eq!(
            get_ai(&c, 1, d(30), "600000", "close").unwrap().as_deref(),
            Some("{}")
        );
        assert_eq!(get_ai(&c, 1, d(30), "600000", "preopen").unwrap(), None);
    }

    #[test]
    fn weights_and_market_roundtrip() {
        let c = db();
        assert!(latest_weights(&c).unwrap().is_none());
        put_weights(&c, d(1), "{\"a\":1}", "{}", at(1, 17)).unwrap();
        put_weights(&c, d(29), "{\"a\":2}", "{}", at(29, 17)).unwrap();
        assert_eq!(latest_weights(&c).unwrap().unwrap().0, d(29));
        let m = MarketRow {
            day: d(30),
            regime: "defense".into(),
            notes: "[]".into(),
            candidates: "[]".into(),
        };
        put_market(&c, &m, at(30, 16)).unwrap();
        assert_eq!(get_market(&c, d(30)).unwrap(), Some(m));
    }

    #[test]
    fn old_plans_table_gets_risk_column() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE trade_strategy_plans (id INTEGER PRIMARY KEY AUTOINCREMENT, user_id INTEGER NOT NULL,
             strategy_id INTEGER NOT NULL, version_hash TEXT NOT NULL, code TEXT NOT NULL, side TEXT, cash REAL,
             basis_date TEXT NOT NULL, reason TEXT NOT NULL, status TEXT NOT NULL, note TEXT,
             created_at TEXT NOT NULL, settled_at TEXT);",
        )
        .unwrap();
        store::migrate(&c).unwrap();
        let n: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('trade_strategy_plans') WHERE name = 'risk'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1);
    }
}
