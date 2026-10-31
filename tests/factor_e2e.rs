//! 多因子端到端冒烟(联网,默认忽略):真实数据源 + 临时库,跑一轮收盘打分并打印计划与收盘结论。
//! 运行:cargo test --test factor_e2e -- --ignored --nocapture

use xlh::trade::config::FactorCfg;
use xlh::trade::factor_signals::{self, FactorState};
use xlh::trade::factor_thread::RealFactorData;
use xlh::trade::model::NewStrategy;

#[test]
#[ignore]
fn factor_close_compute_end_to_end() {
    let conn = xlh::web::auth::store::open_in_memory().unwrap();
    xlh::trade::store::migrate(&conn).unwrap();
    xlh::push::store::migrate(&conn).unwrap();
    let uid = xlh::web::auth::store::create_user(&conn, "e2e", "h", false).unwrap();
    let mut push = xlh::push::config::default_config();
    push.stocks = vec![xlh::holdings::Holding {
        code: "600519".into(),
        amount: 10000.0,
        profit: 0.0,
    }];
    push.realtime_watch_stocks = vec!["300750".into(), "000001".into()];
    xlh::push::store::upsert(&conn, uid, &push).unwrap();
    let now = chrono::NaiveDate::from_ymd_opt(2026, 10, 30)
        .unwrap()
        .and_hms_opt(16, 0, 0)
        .unwrap();
    let sid = xlh::trade::store::create_strategy(
        &conn,
        &NewStrategy {
            user_id: uid,
            name: "多因子".into(),
            kind: "factor".into(),
            grid_toml: String::new(),
            pool: vec![],
        },
        now,
    )
    .unwrap();
    xlh::trade::admission::state::submit_for_backtest(&conn, uid, sid, now).unwrap();

    let cfg = FactorCfg {
        sample_size: 100,
        ..FactorCfg::default()
    };
    let mut data = RealFactorData::new(cfg.clone(), now.date());
    let mut conn = conn;
    let r =
        factor_signals::compute_close(&mut conn, &mut data, &cfg, &mut FactorState::default(), now)
            .unwrap();
    println!("report = {r:?}");
    assert_eq!(r.planned + r.idle, 3, "{r:?}");
    let mut stmt = conn
        .prepare("SELECT code, status, side, reason FROM trade_strategy_plans ORDER BY code")
        .unwrap();
    let rows: Vec<(String, String, Option<String>, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    for (code, status, side, reason) in &rows {
        println!("==== {code} {status} {side:?}\n{reason}\n");
        assert!(reason.contains("综合分"), "{reason}");
    }
    for (_, t, md) in &r.reminders {
        println!("---- 提醒 {t}\n{md}");
    }
    let (t, md) = factor_signals::digest(&conn, uid, now.date())
        .unwrap()
        .unwrap();
    println!("---- {t}\n{md}");
}
