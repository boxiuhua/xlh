//! 交易推送:渲染文案 + 经用户推送渠道发送。

use crate::event::Direction;
use crate::trade::model::Ticket;
use anyhow::{anyhow, Result};
use rusqlite::{Connection, OptionalExtension};

pub trait Notifier {
    fn notify(&self, conn: &Connection, user_id: i64, title: &str, md: &str) -> Result<()>;
}

/// 经用户在推送设置里配置的渠道发送;未授权 / 未配置渠道的用户静默跳过。
pub struct PushNotifier {
    pub warn_days: i64,
    pub grace_days: i64,
}

impl Notifier for PushNotifier {
    fn notify(&self, conn: &Connection, user_id: i64, title: &str, md: &str) -> Result<()> {
        let today = chrono::Local::now().date_naive();
        if !crate::push::schedule::user_allowed(
            conn,
            user_id,
            today,
            self.warn_days,
            self.grace_days,
        ) {
            return Ok(());
        }
        let Some(cfg) = crate::push::store::get(conn, user_id)? else {
            return Ok(());
        };
        if cfg.channel.webhook.trim().is_empty() {
            return Ok(());
        }
        crate::push::channels::send(&cfg.channel, title, md)
    }
}

/// 待发送的推送。由监听线程解析好渠道后入队,发送线程负责网络 IO。
pub struct NotifyJob {
    pub user_id: i64,
    pub channel: crate::push::config::ChannelCfg,
    pub title: String,
    pub md: String,
}

/// 只做授权与渠道解析(读库),把网络发送交给发送线程,避免慢 webhook 拖住止损监听。
pub struct QueuedPushNotifier {
    pub warn_days: i64,
    pub grace_days: i64,
    pub tx: std::sync::mpsc::Sender<NotifyJob>,
}

impl Notifier for QueuedPushNotifier {
    fn notify(&self, conn: &Connection, user_id: i64, title: &str, md: &str) -> Result<()> {
        let today = chrono::Local::now().date_naive();
        if !crate::push::schedule::user_allowed(
            conn,
            user_id,
            today,
            self.warn_days,
            self.grace_days,
        ) {
            return Ok(());
        }
        let Some(cfg) = crate::push::store::get(conn, user_id)? else {
            return Ok(());
        };
        if cfg.channel.webhook.trim().is_empty() {
            return Ok(());
        }
        self.tx
            .send(NotifyJob {
                user_id,
                channel: cfg.channel,
                title: title.to_string(),
                md: md.to_string(),
            })
            .map_err(|_| anyhow!("推送发送线程已退出"))
    }
}

/// 启动独立的推送发送线程:网络 IO(含重试与超时)都在这个线程里做,
/// 不阻塞 15 秒一轮的止盈止损监听循环。
pub fn spawn_sender() -> std::io::Result<(
    std::thread::JoinHandle<()>,
    std::sync::mpsc::Sender<NotifyJob>,
)> {
    let (tx, rx) = std::sync::mpsc::channel::<NotifyJob>();
    let handle = std::thread::Builder::new()
        .name("trade-notify".into())
        .spawn(move || {
            for job in rx {
                if let Err(e) = crate::push::channels::send(&job.channel, &job.title, &job.md) {
                    eprintln!("[trade] 用户 {} 推送失败: {e:#}", job.user_id);
                }
            }
        })?;
    Ok((handle, tx))
}

pub fn side_label(side: Direction) -> &'static str {
    match side {
        Direction::Buy => "买入",
        Direction::Sell => "卖出",
    }
}

pub fn render_new_ticket(t: &Ticket, reason: &str, link: Option<&str>) -> (String, String) {
    let title = format!(
        "交易工单:{} {}{}",
        side_label(t.side),
        t.code,
        if t.urgency > 0 { "(重发)" } else { "" }
    );
    // 多因子等多行依据整块放在后面;单行理由保持原格式
    let reason_block = if reason.contains('\n') {
        format!("- 触发依据:\n{reason}\n")
    } else {
        format!("- 理由:{reason}\n")
    };
    let mut md = format!(
        "### {title}\n\n- 数量:{} 股\n- 建议价:{:.2}(现价偏离超过 {:.1}% 需二次确认)\n- 有效期至:{}\n{reason_block}",
        t.qty,
        t.suggest_price,
        t.deviation_th * 100.0,
        t.expires_at.format("%H:%M"),
    );
    if t.urgency > 0 {
        md.push_str(&format!(
            "- ⚠ 第 {} 次提醒:上一张工单已过期,触发条件仍然成立\n",
            t.urgency + 1
        ));
    }
    match link {
        Some(link) => md.push_str(&format!(
            "\n[查看并确认]({link}),在券商 App 下单后登录回填成交。"
        )),
        None => md.push_str("\n请在「交易」页确认,在券商 App 下单后回填成交。"),
    }
    (title, md)
}

pub fn render_fill_reminder(tickets: &[Ticket]) -> (String, String) {
    let title = "待回填成交提醒".to_string();
    let mut md = format!("### {title}\n\n以下工单已确认但尚未回填,次日 09:00 将自动撤销:\n\n");
    for t in tickets {
        md.push_str(&format!(
            "- {} {}:已回填 {} / {} 股\n",
            side_label(t.side),
            t.code,
            t.filled_qty,
            t.qty
        ));
    }
    (title, md)
}

pub fn render_monitor_down(minutes: i64) -> (String, String) {
    let title = "止损监听中断".to_string();
    let md = format!(
        "### {title}\n\n行情获取已连续失败 {minutes} 分钟,止盈止损暂未生效,请自行关注持仓。恢复后将自动继续监听。"
    );
    (title, md)
}

pub fn signal_reason(conn: &Connection, signal_id: i64) -> Result<String> {
    conn.query_row(
        "SELECT reason FROM trade_signals WHERE id = ?1",
        [signal_id],
        |r| r.get(0),
    )
    .optional()?
    .ok_or_else(|| anyhow!("信号 {signal_id} 不存在"))
}

#[cfg(test)]
mod tests {
    use crate::trade::model::{Account, TicketStatus};
    use chrono::NaiveDate;

    fn at(h: u32, m: u32) -> chrono::NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 9, 16)
            .unwrap()
            .and_hms_opt(h, m, 0)
            .unwrap()
    }

    fn ticket(urgency: i64) -> crate::trade::model::Ticket {
        crate::trade::model::Ticket {
            id: 7,
            user_id: 1,
            signal_id: 3,
            account: Account::Real,
            code: "600000".into(),
            side: crate::event::Direction::Sell,
            suggest_price: 9.1,
            qty: 1000,
            filled_qty: 0,
            expires_at: at(10, 30),
            deviation_th: 0.015,
            status: TicketStatus::Pending,
            urgency,
            created_at: at(10, 0),
            confirmed_at: None,
            ignore_reason: None,
        }
    }

    #[test]
    fn render_new_ticket_multiline_reason() {
        let reason = "- 综合分 +1.42
- 触发因子:
  · 主力资金 +1.2";
        let (_, md) = super::render_new_ticket(&ticket(0), reason, None);
        assert!(
            md.contains(
                "- 触发依据:
- 综合分 +1.42"
            ),
            "{md}"
        );
        assert!(!md.contains("理由:- 综合分"), "{md}");
        let (_, md) = super::render_new_ticket(&ticket(0), "单行", None);
        assert!(md.contains("- 理由:单行"), "{md}");
    }

    #[test]
    fn new_ticket_message() {
        let (title, md) = super::render_new_ticket(&ticket(0), "触发止损:现价 9.100 ≤ 9.200", None);
        assert_eq!(title, "交易工单:卖出 600000");
        for s in ["1000 股", "9.10", "10:30", "1.5%", "触发止损", "回填"] {
            assert!(md.contains(s), "缺少 {s}: {md}");
        }
        assert!(!md.contains("次提醒"));
        let (title, md) = super::render_new_ticket(&ticket(1), "r", None);
        assert_eq!(title, "交易工单:卖出 600000(重发)");
        assert!(md.contains("第 2 次提醒"), "{md}");
    }

    #[test]
    fn new_ticket_message_carries_the_link_when_given() {
        let (_, md) = super::render_new_ticket(&ticket(0), "r", Some("https://x/trade/t/1?sig=ab"));
        assert!(md.contains("https://x/trade/t/1?sig=ab"), "{md}");

        let (_, md) = super::render_new_ticket(&ticket(0), "r", None);
        assert!(md.contains("请在「交易」页确认"), "{md}");
    }

    #[test]
    fn reminder_and_alert_messages() {
        let mut partial = ticket(0);
        partial.filled_qty = 400;
        partial.side = crate::event::Direction::Buy;
        let (title, md) = super::render_fill_reminder(&[ticket(0), partial]);
        assert_eq!(title, "待回填成交提醒");
        assert!(md.contains("卖出 600000:已回填 0 / 1000 股"), "{md}");
        assert!(md.contains("买入 600000:已回填 400 / 1000 股"), "{md}");
        let (title, md) = super::render_monitor_down(4);
        assert_eq!(title, "止损监听中断");
        assert!(md.contains("4 分钟"), "{md}");
    }

    #[test]
    fn reason_lookup() {
        let c = rusqlite::Connection::open_in_memory().unwrap();
        crate::trade::store::migrate(&c).unwrap();
        c.execute(
            "INSERT INTO trade_signals (id, user_id, source, code, side, ref_price, reason, dedup_key, created_at)
             VALUES (3, 1, 'exit', '600000', 'sell', 9.1, '触发止损', 'k', '2026-09-16 10:00:00')",
            [],
        )
        .unwrap();
        assert_eq!(super::signal_reason(&c, 3).unwrap(), "触发止损");
        assert!(super::signal_reason(&c, 4).is_err());
    }

    #[test]
    fn queued_notifier_enqueues_only_for_allowed_users_with_webhook() {
        use super::{Notifier as _, NotifyJob, QueuedPushNotifier};

        let conn = crate::web::auth::store::open_in_memory().unwrap();
        crate::push::store::migrate(&conn).unwrap();
        let far_future = NaiveDate::from_ymd_opt(2099, 1, 1).unwrap();

        let uid = crate::web::auth::store::create_user(&conn, "u1", "hash", false).unwrap();
        crate::web::auth::store::set_expiry(&conn, uid, far_future).unwrap();
        let mut cfg = crate::push::config::default_config();
        cfg.channel.webhook = "https://hook/x".into();
        crate::push::store::upsert(&conn, uid, &cfg).unwrap();

        let uid2 = crate::web::auth::store::create_user(&conn, "u2", "hash", false).unwrap();
        crate::web::auth::store::set_expiry(&conn, uid2, far_future).unwrap();
        let mut cfg2 = crate::push::config::default_config();
        cfg2.channel.webhook = String::new();
        crate::push::store::upsert(&conn, uid2, &cfg2).unwrap();

        let (tx, rx) = std::sync::mpsc::channel::<NotifyJob>();
        let notifier = QueuedPushNotifier {
            warn_days: 7,
            grace_days: 3,
            tx,
        };
        notifier.notify(&conn, uid, "标题", "正文").unwrap();
        let job = rx.try_recv().expect("已授权且有 webhook 的用户应入队");
        assert_eq!(job.user_id, uid);
        assert_eq!(job.title, "标题");
        assert_eq!(job.md, "正文");

        notifier.notify(&conn, uid2, "标题2", "正文2").unwrap();
        assert!(rx.try_recv().is_err(), "空 webhook 不应入队");
    }
}
