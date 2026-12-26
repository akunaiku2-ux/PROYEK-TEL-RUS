//! Persistensi pool bot lintas restart (kontrak §4): bot_add/rate/remove
//! tertulis ke `bot_workers`; engine baru memuatnya kembali.

use drive_core::{DriveConfig, DriveEngine, MasterKeyProvider};

fn cfg(root: &std::path::Path) -> DriveConfig {
    DriveConfig {
        data_dir: root.join("data"),
        cache_dir: root.join("cache"),
        device_name: "bot-persist".to_string(),
        app_version: "1.0.0".to_string(),
        is_portable: true,
        master_key_provider: MasterKeyProvider::Internal,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bot_terpersist_antar_restart() {
    let tmp = tempfile::tempdir().expect("tempdir");
    {
        let e = DriveEngine::initialize(cfg(tmp.path()))
            .await
            .expect("init 1");
        e.bot_add("worker-1".into(), "gentle".into()).expect("add");
        e.bot_add("worker-2".into(), "fast".into()).expect("add2");
        e.update_bot_rate_limit("worker-1".into(), 123, 3)
            .expect("rate");
        e.shutdown().await;
    }
    {
        let e = DriveEngine::initialize(cfg(tmp.path()))
            .await
            .expect("init 2");
        let bots = e.list_bots().expect("list");
        assert_eq!(bots.len(), 2, "{bots:?}");
        let w1 = bots.iter().find(|b| b.bot_id == "worker-1").expect("w1");
        assert_eq!(w1.rate_interval_ms, 123);
        assert_eq!(w1.rate_burst, 3);
        let w2 = bots.iter().find(|b| b.bot_id == "worker-2").expect("w2");
        assert_eq!(w2.rate_interval_ms, 40);
        assert_eq!(w2.rate_burst, 12);

        e.bot_remove("worker-2".into()).expect("remove");
        e.shutdown().await;
    }
    {
        let e = DriveEngine::initialize(cfg(tmp.path()))
            .await
            .expect("init 3");
        let bots = e.list_bots().expect("list3");
        assert_eq!(bots.len(), 1, "{bots:?}");
        assert_eq!(bots[0].bot_id, "worker-1");
        e.shutdown().await;
    }
}
