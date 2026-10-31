//! 止盈止损推送去重 + 每日汇总。
//!
//! 同一实盘持仓、同一类触发(止损 / 止盈 / 移动止盈)只推送第一次;之后工单照常在「交易」页
//! 生成与重发(可随时确认),但不再刷屏。每个交易日上午推一条「未处理的卖出提示」汇总,
//! 写明首次提示的时间与价格、此后又涨跌了多少。持仓成本变化(加仓 / 校准)视为新的一轮。

use crate::trade::model::{fmt_ts, Account, DATE_FMT, TS_FMT};
use crate::trade::notify::Notifier;
use crate::trade::{store, ticket};
use anyhow::{Context, Result};
use chrono::{NaiveDate, NaiveDateTime};
use rusqlite::{params, Connection, OptionalExtension};

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS trade_exit_alerts (
  user_id     INTEGER NOT NULL,
  code        TEXT NOT NULL,
  kind        TEXT NOT NULL,
  cost_key    TEXT NOT NULL,
  first_at    TEXT NOT NULL,
  first_price REAL NOT NULL,
  PRIMARY KEY (user_id, code, kind, cost_key)
);
"#;

pub fn migrate(conn: &Connection) -> Result<()> {
    conn.execute_batch(SCHEMA).context("建止盈止损提示表失败")
}

fn kind_zh(kind: &str) -> &str {
    match kind {
        "stop" => "止损",
        "trailing" => "移动止盈",
        "take" => "止盈",
        other => other,
    }
}

fn cost_key(avg_cost: f64) -> String {
    format!("{avg_cost:.4}")
}

/// 从本轮新建的实盘工单里挑出需要推送的:非止盈止损工单全部推送;
/// 止盈止损工单只推该持仓该类触发在本轮成本下的第一次。
pub fn filter_new(conn: &Connection, ids: &[i64], now: NaiveDateTime) -> Result<Vec<i64>> {
    let mut out = Vec::new();
    for &id in ids {
        let Some(t) = ticket::get_ticket(conn, id)? else {
            continue;
        };
        let sig: Option<(String, String)> = conn
            .query_row(
                "SELECT source, dedup_key FROM trade_signals WHERE id = ?1",
                [t.signal_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((source, key)) = sig.filter(|(s, _)| s == "exit" && t.account == Account::Real)
        else {
            out.push(id);
            continue;
        };
        let _ = source;
        // dedup_key = exit-{account}-{code}-{rule}-{date}
        let kind = key.split('-').nth(3).unwrap_or("exit").to_string();
        let ck = match store::get_position(conn, t.user_id, Account::Real, &t.code)? {
            Some(p) => cost_key(p.avg_cost),
            None => "none".to_string(),
        };
        let n = conn.execute(
            "INSERT OR IGNORE INTO trade_exit_alerts (user_id, code, kind, cost_key, first_at, first_price)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![t.user_id, t.code, kind, ck, fmt_ts(now), t.suggest_price],
        )?;
        if n == 1 {
            out.push(id);
        }
    }
    Ok(out)
}

/// 某用户的「未处理的卖出提示」汇总;没有仍持有的已提示持仓时返回 None。
pub fn digest(
    conn: &Connection,
    user_id: i64,
    today: NaiveDate,
) -> Result<Option<(String, String)>> {
    let mut stmt = conn.prepare(
        "SELECT code, kind, cost_key, first_at, first_price FROM trade_exit_alerts
         WHERE user_id = ?1 ORDER BY code, first_at",
    )?;
    let rows: Vec<(String, String, String, String, f64)> = stmt
        .query_map([user_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut lines = Vec::new();
    let mut i = 0;
    while i < rows.len() {
        let code = rows[i].0.clone();
        let group: Vec<&(String, String, String, String, f64)> =
            rows[i..].iter().take_while(|r| r.0 == code).collect();
        i += group.len();
        let Some(pos) =
            store::get_position(conn, user_id, Account::Real, &code)?.filter(|p| p.qty > 0)
        else {
            continue;
        };
        // 只看当前成本这一轮的提示
        let ck = cost_key(pos.avg_cost);
        let round: Vec<_> = group.into_iter().filter(|r| r.2 == ck).collect();
        let (Some(first), Some(latest)) = (round.first(), round.last()) else {
            continue;
        };
        let first_at = NaiveDateTime::parse_from_str(&first.3, TS_FMT)
            .with_context(|| format!("提示时间格式错误 {}", first.3))?;
        let days = (crate::trade::calendar::trading_days_between(conn, first_at.date(), today)?
            - 1)
        .max(0);
        let mut line = format!(
            "- **{code}**:{} 首次触发{}(提示价 {:.2})",
            first_at.format("%m-%d"),
            kind_zh(&first.1),
            first.4
        );
        if latest.1 != first.1 {
            line.push_str(&format!(",之后又触发{}", kind_zh(&latest.1)));
        }
        match store::get_quote(conn, &code)? {
            Some(q) => line.push_str(&format!(
                ";现价 {:.2},比首次提示 {:+.1}%,比成本 {:+.1}%",
                q.price,
                (q.price / first.4 - 1.0) * 100.0,
                (q.price / pos.avg_cost - 1.0) * 100.0
            )),
            None => line.push_str(";暂无报价"),
        }
        line.push_str(&format!(";已过 {days} 个交易日,持有 {} 股", pos.qty));
        if ticket::has_open_ticket(conn, user_id, &code, crate::event::Direction::Sell)? {
            line.push_str(";交易页有待确认的卖出工单");
        }
        lines.push(line);
    }
    if lines.is_empty() {
        return Ok(None);
    }
    let title = format!("未处理的卖出提示 {}", today.format(DATE_FMT));
    let md = format!(
        "### {title}\n\n{}\n\n同一持仓的同类提示只推送一次,之后每个交易日在这里汇总。处理方式:在「交易」页确认工单后去券商 App 卖出并回填;或在券商 App 设置条件单;决定继续持有的,可在「持仓校准」里调整止损止盈价。",
        lines.join("\n")
    );
    Ok(Some((title, md)))
}

/// 给所有有待处理提示的用户推送汇总,返回推送用户数。
pub fn send_digests(conn: &Connection, notifier: &dyn Notifier, today: NaiveDate) -> Result<usize> {
    let mut sent = 0;
    for uid in store::users_with_real_positions(conn)? {
        match digest(conn, uid, today) {
            Ok(Some((t, md))) => match notifier.notify(conn, uid, &t, &md) {
                Ok(()) => sent += 1,
                Err(e) => eprintln!("[trade] 用户 {uid} 卖出提示汇总推送失败: {e:#}"),
            },
            Ok(None) => {}
            Err(e) => eprintln!("[trade] 用户 {uid} 卖出提示汇总生成失败: {e:#}"),
        }
    }
    Ok(sent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Direction;
    use crate::trade::model::{AccountScope, NewSignal, Position, Quote, SignalSource};
    use crate::trade::service::{submit_signal, SubmitContext, SubmitOutcome};
    use std::cell::RefCell;

    fn at(d: u32, h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 9, d)
            .unwrap()
            .and_hms_opt(h, m, 0)
            .unwrap()
    }

    fn db() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        store::migrate(&c).unwrap();
        store::set_capital(&c, 1, Account::Real, 100_000.0, at(1, 9, 0)).unwrap();
        c
    }

    fn hold(c: &Connection, code: &str, cost: f64) {
        let mut p = Position::empty(1, Account::Real, code);
        p.qty = 500;
        p.avg_cost = cost;
        p.last_buy_date = Some(NaiveDate::from_ymd_opt(2026, 9, 1).unwrap());
        store::upsert_position(c, &p, at(1, 10, 0)).unwrap();
    }

    fn quote(code: &str, price: f64, now: NaiveDateTime) -> Quote {
        Quote {
            code: code.into(),
            price,
            limit_up: Some(price * 1.1),
            limit_down: Some(price * 0.9),
            ts: now,
        }
    }

    /// 以给定触发类型与日期提交一条止盈止损信号,返回新建的实盘工单 id。
    fn exit_ticket(
        c: &mut Connection,
        code: &str,
        rule: &str,
        price: f64,
        now: NaiveDateTime,
    ) -> i64 {
        // 现实中工单 30 分钟过期;这里直接把之前的挂单置为过期,模拟隔天再次触发
        c.execute(
            "UPDATE trade_tickets SET status = 'expired' WHERE status = 'pending'",
            [],
        )
        .unwrap();
        let q = quote(code, price, now);
        store::upsert_quotes(c, std::slice::from_ref(&q), now).unwrap();
        let sig = NewSignal {
            user_id: 1,
            source: SignalSource::Exit,
            strategy_id: None,
            code: code.into(),
            name: None,
            side: Direction::Sell,
            scope: AccountScope::RealOnly,
            ref_price: price,
            reason: format!("触发{rule}"),
            ai_note: None,
            dedup_key: format!("exit-real-{code}-{rule}-{}", now.date().format(DATE_FMT)),
            suggest_cash: None,
            suggest_qty: None,
        };
        match submit_signal(
            c,
            &sig,
            &SubmitContext {
                quote: Some(&q),
                now,
            },
        )
        .unwrap()
        {
            SubmitOutcome::Ticketed {
                real_ticket: Some(id),
                ..
            } => id,
            o => panic!("{o:?}"),
        }
    }

    #[test]
    fn exit_push_only_first_per_kind() {
        let mut c = db();
        hold(&c, "000725", 5.802);
        let t1 = exit_ticket(&mut c, "000725", "trailing", 5.85, at(24, 14, 1));
        assert_eq!(filter_new(&c, &[t1], at(24, 14, 1)).unwrap(), vec![t1]);
        // 次日同类触发:新信号新工单,但不再推送
        let t2 = exit_ticket(&mut c, "000725", "trailing", 5.70, at(25, 9, 30));
        assert!(filter_new(&c, &[t2], at(25, 9, 30)).unwrap().is_empty());
        // 升级为止损:另一类触发,推一次
        let t3 = exit_ticket(&mut c, "000725", "stop", 5.30, at(26, 9, 30));
        assert_eq!(filter_new(&c, &[t3], at(26, 9, 30)).unwrap(), vec![t3]);
        let t4 = exit_ticket(&mut c, "000725", "stop", 5.20, at(27, 9, 30));
        assert!(filter_new(&c, &[t4], at(27, 9, 30)).unwrap().is_empty());
    }

    #[test]
    fn non_exit_tickets_always_pass() {
        let mut c = db();
        hold(&c, "000725", 5.802);
        let q = quote("000725", 5.0, at(24, 10, 0));
        let sig = NewSignal {
            user_id: 1,
            source: SignalSource::Manual,
            strategy_id: None,
            code: "000725".into(),
            name: None,
            side: Direction::Sell,
            scope: AccountScope::RealOnly,
            ref_price: 5.0,
            reason: "手动".into(),
            ai_note: None,
            dedup_key: "m1".into(),
            suggest_cash: None,
            suggest_qty: Some(100),
        };
        let SubmitOutcome::Ticketed {
            real_ticket: Some(id),
            ..
        } = submit_signal(
            &mut c,
            &sig,
            &SubmitContext {
                quote: Some(&q),
                now: at(24, 10, 0),
            },
        )
        .unwrap()
        else {
            panic!()
        };
        assert_eq!(filter_new(&c, &[id], at(24, 10, 0)).unwrap(), vec![id]);
        assert_eq!(filter_new(&c, &[id], at(24, 10, 1)).unwrap(), vec![id]);
    }

    #[test]
    fn cost_change_starts_a_new_round() {
        let mut c = db();
        hold(&c, "000725", 5.802);
        let t1 = exit_ticket(&mut c, "000725", "stop", 5.30, at(24, 10, 0));
        assert_eq!(filter_new(&c, &[t1], at(24, 10, 0)).unwrap().len(), 1);
        hold(&c, "000725", 5.10); // 补仓 / 重新校准
        let t2 = exit_ticket(&mut c, "000725", "stop", 4.60, at(30, 10, 0));
        assert_eq!(filter_new(&c, &[t2], at(30, 10, 0)).unwrap(), vec![t2]);
    }

    #[test]
    fn digest_lists_unhandled_positions_with_drop() {
        let mut c = db();
        hold(&c, "000725", 5.802);
        let t1 = exit_ticket(&mut c, "000725", "trailing", 5.85, at(24, 14, 1));
        filter_new(&c, &[t1], at(24, 14, 1)).unwrap();
        store::upsert_quotes(&c, &[quote("000725", 4.46, at(30, 15, 0))], at(30, 15, 0)).unwrap();
        let (title, md) = digest(&c, 1, NaiveDate::from_ymd_opt(2026, 9, 30).unwrap())
            .unwrap()
            .unwrap();
        assert!(title.contains("未处理的卖出提示"), "{title}");
        for s in [
            "000725",
            "移动止盈",
            "09-24",
            "5.85",
            "4.46",
            "-23.8%",
            "-23.1%",
        ] {
            assert!(md.contains(s), "缺少 {s}: {md}");
        }
    }

    #[test]
    fn digest_none_when_position_closed_or_never_alerted() {
        let mut c = db();
        let day = NaiveDate::from_ymd_opt(2026, 9, 30).unwrap();
        assert!(digest(&c, 1, day).unwrap().is_none());
        hold(&c, "000725", 5.802);
        let t1 = exit_ticket(&mut c, "000725", "stop", 5.30, at(24, 10, 0));
        filter_new(&c, &[t1], at(24, 10, 0)).unwrap();
        store::delete_position(&c, 1, Account::Real, "000725").unwrap();
        assert!(digest(&c, 1, day).unwrap().is_none(), "已清仓不再提示");
    }

    #[derive(Default)]
    struct Rec(RefCell<Vec<(i64, String)>>);
    impl Notifier for Rec {
        fn notify(&self, _: &Connection, uid: i64, title: &str, _: &str) -> Result<()> {
            self.0.borrow_mut().push((uid, title.to_string()));
            Ok(())
        }
    }

    #[test]
    fn send_digests_only_to_users_with_alerts() {
        let mut c = db();
        hold(&c, "000725", 5.802);
        let t1 = exit_ticket(&mut c, "000725", "stop", 5.30, at(24, 10, 0));
        filter_new(&c, &[t1], at(24, 10, 0)).unwrap();
        let r = Rec::default();
        assert_eq!(
            send_digests(&c, &r, NaiveDate::from_ymd_opt(2026, 9, 30).unwrap()).unwrap(),
            1
        );
        assert_eq!(r.0.borrow()[0].0, 1);
    }
}
