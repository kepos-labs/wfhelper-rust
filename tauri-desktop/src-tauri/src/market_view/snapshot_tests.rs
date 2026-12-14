use super::*;
use std::{io::BufRead, net::TcpListener, thread, time::Instant};

const NOW: i64 = 1_796_583_900_000;

#[test]
fn rejects_stale_and_wrong_basis_quotes_and_keeps_exact_ids() {
    let source = serde_json::json!({
        "version": 1, "generatedAt": NOW - 1_000,
        "prices": {
            "test_item": {"status":"ok","median":13.5,"timestamp":NOW - 30_000,"priceBasis": PRICE_BASIS},
            "other_item": {"status":"ok","median":500,"timestamp":NOW - PRICE_TTL_MS - 1,"priceBasis": PRICE_BASIS},
            "exact_boundary": {"status":"ok","median":14,"timestamp":NOW - PRICE_TTL_MS,"priceBasis": PRICE_BASIS},
            "future_item": {"status":"ok","median":71,"timestamp":NOW + 1,"priceBasis": PRICE_BASIS},
            "unknown_item": {"status":"ok","median":90,"timestamp":NOW,"priceBasis":PRICE_BASIS},
            "old_formula": {"status":"ok","median":40,"timestamp":NOW,"priceBasis":"closed-daily-median-v1"},
            "test_item:rank-v3:r3": {"status":"ok","median":185,"timestamp":NOW,"priceBasis": PRICE_BASIS},
            "not_listed": {"status":"no_data","median":null,"timestamp":NOW,"priceBasis":PRICE_BASIS},
            "ambiguous_a": {"status":"ok","median":200,"timestamp":NOW,"priceBasis":PRICE_BASIS}
        },
        "meta": {}, "orderSummaries": {}
    });
    let catalog = MarketCatalog::parse(
        br#"{"data":[
        {"slug":"test_item","gameRef":"/Lotus/Test"},
        {"slug":"other_item","gameRef":"/Lotus/Other"},
        {"slug":"exact_boundary","gameRef":"/Lotus/Boundary"},
        {"slug":"future_item","gameRef":"/Lotus/Future"},
        {"slug":"old_formula","gameRef":"/Lotus/Old"},
        {"slug":"not_listed","gameRef":"/Lotus/Unlisted"},
        {"slug":"ambiguous_a","gameRef":"/Lotus/Ambiguous"},
        {"slug":"ambiguous_b","gameRef":"/Lotus/Ambiguous"}
    ]}"#,
    )
    .unwrap();
    let snapshot = parse_snapshot(&serde_json::to_vec(&source).unwrap(), NOW).unwrap();
    let quotes = project_quotes(&snapshot, &catalog, NOW);
    assert_eq!(quotes.len(), 3);
    assert_eq!(quotes["/Lotus/Test"].median, Some(13.5));
    assert_eq!(quotes["/Lotus/Unlisted"].median, None);
    assert_eq!(quotes["/Lotus/Boundary"].expires_at(NOW), Some(NOW));
    assert!(quote_view(&quotes, NOW + 1)
        .get("/Lotus/Boundary")
        .is_none());
    assert!(quote_view(&quotes, NOW + NO_DATA_TTL_MS + 1)
        .get("/Lotus/Unlisted")
        .is_none());
    assert!(quote_view(&quotes, NOW + PRICE_TTL_MS).is_empty());
}

fn local_rate_limit(retry_after: &str) -> (i64, String) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let server = thread::spawn({
        let retry_after = retry_after.to_string();
        move || {
            let deadline = Instant::now() + Duration::from_secs(3);
            let mut socket = loop {
                match listener.accept() {
                    Ok((socket, _)) => break socket,
                    Err(error)
                        if error.kind() == std::io::ErrorKind::WouldBlock
                            && Instant::now() < deadline =>
                    {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(error) => panic!("Local snapshot test connection failed: {error}"),
                }
            };
            socket.set_nonblocking(false).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            socket
                .set_write_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let headers = std::io::BufReader::new(&mut socket)
                .lines()
                .map(|line| line.unwrap())
                .take_while(|line| !line.is_empty())
                .take(32)
                .collect::<Vec<_>>();
            assert_eq!(
                headers[0],
                "GET /v1/snapshot?client=closed-average-v3 HTTP/1.1"
            );
            assert!(headers
                .iter()
                .any(|header| header.eq_ignore_ascii_case("if-none-match: \"wf-test\"")));
            write!(socket, "HTTP/1.1 429 Too Many Requests\r\nRetry-After: {retry_after}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
        }
    });
    let config = snapshot_config(Duration::from_secs(3), None, ureq::tls::RootCerts::PlatformVerifier);
    let agent = ureq::Agent::new_with_config(config);
    let response = request_snapshot(
        &agent,
        &format!("http://{address}/v1/snapshot?client=closed-average-v3"),
        Some("\"wf-test\""),
    );
    server.join().unwrap();
    response
        .err()
        .expect("HTTP 429 must become a typed retry failure")
}

#[test]
fn rate_limit_and_bad_updates_preserve_fresh_prior_quote() {
    let entry = PriceEntry {
        timestamp: NOW,
        median: Some(11.0),
        status: "ok".into(),
        price_basis: PRICE_BASIS.into(),
        set_slug: None,
    };
    let old = StoredSnapshot {
        version: 1,
        generated_at: NOW,
        checked_at: NOW,
        etag: Some("\"wf-test\"".into()),
        prices: BTreeMap::from([("/Lotus/Keep".into(), entry)]),
    };
    let mut state = SnapshotCache {
        data: Some(old),
        ..SnapshotCache::default()
    };
    let attempt = NOW + REFRESH_MS;
    let (retry_ms, warning) = local_rate_limit("120");
    assert_eq!(retry_ms, 120_000);
    assert!(warning.contains("limite les requêtes"));
    state.fail(attempt, retry_ms, warning.clone());
    assert_eq!(state.current(attempt).1, Some(warning));
    assert!(!state.can_refresh(attempt + 119_999));
    assert!(state.can_refresh(attempt + 120_000));
    assert_eq!(state.current(attempt).0["/Lotus/Keep"].price, Some(11.0));
    let invalid =
        br#"{"version":2,"generatedAt":1796583900000,"prices":{},"meta":{},"orderSummaries":{}}"#;
    assert!(parse_snapshot(invalid, attempt).is_err());
    assert_eq!(
        state.current(attempt + 120_000).0["/Lotus/Keep"].price,
        Some(11.0)
    );
}

#[test]
fn retry_after_with_invalid_value_uses_the_minimum_wait() {
    assert_eq!(local_rate_limit("not-a-delay").0, MIN_RETRY_MS);
}

#[test]
fn restored_cache_replaces_atomically_and_does_not_keep_expired_etag() {
    let dir = std::env::temp_dir().join(format!(
        "wfhelper-market-{}-{}",
        std::process::id(),
        UNIX_EPOCH.elapsed().unwrap().as_nanos()
    ));
    let path = dir.join("market-public-prices-v1.json");
    let mut recorded = StoredSnapshot {
        version: 1,
        generated_at: NOW,
        checked_at: NOW,
        etag: Some("\"wf-test\"".into()),
        prices: BTreeMap::from([(
            "/Lotus/Keep".into(),
            PriceEntry {
                timestamp: NOW,
                median: Some(11.0),
                status: "ok".into(),
                price_basis: PRICE_BASIS.into(),
                set_slug: None,
            },
        )]),
    };
    for version in [1, 2] {
        recorded.version = version;
        save_cache(&path, &recorded).unwrap();
        let legacy = read_cache(&path, NOW).unwrap();
        assert!(legacy.etag.is_none());
        assert_eq!(legacy.checked_at, 0);
        assert_eq!(legacy.prices["/Lotus/Keep"].median, Some(11.0));
    }
    recorded.version = 3;
    recorded.prices.get_mut("/Lotus/Keep").unwrap().median = Some(12.0);
    save_cache(&path, &recorded).unwrap();
    let mut restored = SnapshotCache::default();
    initialize(&mut restored, Some(&path), NOW + REFRESH_MS - 1);
    let warm = NOW + REFRESH_MS - 1;
    assert!(!restored.can_refresh(warm));
    assert_eq!(restored.current(warm).0["/Lotus/Keep"].price, Some(12.0));
    let after_expiry = NOW + PRICE_TTL_MS + 1;
    assert!(read_cache(&path, after_expiry).is_none());
    assert!(restored.can_refresh(after_expiry));
    assert!(restored.current(after_expiry).0.is_empty());
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}
#[test]
fn price_pilot_requires_https_or_the_local_test_server() {
    assert!(super::pilot_url("https://prices.example.test/v1/snapshot").is_some());
    assert!(super::pilot_url("http://127.0.0.1:8789/v1/snapshot").is_some());
    assert!(super::pilot_url("http://prices.example.test/v1/snapshot").is_none());
    assert!(super::pilot_url("https://user@prices.example.test/v1/snapshot").is_none());
    assert!(super::pilot_url("https://prices.example.test/unrelated").is_none());
}

#[test]
fn desktop_uses_the_vps_without_a_price_source_override() {
    let expected = Some("https://82.70.239.253/v1/snapshot");
    assert_eq!(super::select_pilot_url(None).as_deref(), expected);
    assert_eq!(super::select_pilot_url(Some("http://invalid.example/v1/snapshot")).as_deref(), expected);
    assert_eq!(super::select_pilot_url(Some("")).as_deref(), expected);
    assert_eq!(super::select_pilot_url(Some("upstream")), None);
    assert_eq!(super::select_pilot_url(Some("http://127.0.0.1:8789/v1/snapshot")).as_deref(),
        Some("http://127.0.0.1:8789/v1/snapshot"));
}

#[test]
fn pilot_gzip_quote_survives_conditional_fetch_and_offline_restart() {
    let dir = tempfile::tempdir().unwrap();
    let snapshot = serde_json::json!({
        "version": 1, "generatedAt": NOW,
        "prices": {"rhino_prime":{"status":"ok","median":17.5,"timestamp":NOW,"priceBasis":PRICE_BASIS}},
        "meta": {}, "orderSummaries": {}
    });
    let mut node = std::process::Command::new("node");
    let output = node.args(["-e", "process.stdout.write(require('node:zlib').gzipSync(process.argv[1]))",
        &snapshot.to_string()]).output().unwrap();
    assert!(output.status.success());
    let compressed = output.stdout;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = pilot_url(&format!("http://{}/v1/snapshot", listener.local_addr().unwrap())).unwrap();
    let server = thread::spawn(move || {
        for attempt in 0..2 {
            let deadline = Instant::now() + Duration::from_secs(3);
            let mut socket = loop {
                match listener.accept() {
                    Ok((socket, _)) => break socket,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock
                        && Instant::now() < deadline => thread::sleep(Duration::from_millis(5)),
                    Err(error) => panic!("Pilot test server did not receive request: {error}"),
                }
            };
            socket.set_nonblocking(false).unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let headers = std::io::BufReader::new(&mut socket).lines()
                .map(Result::unwrap).take_while(|line| !line.is_empty()).take(32).collect::<Vec<_>>();
            assert!(headers.iter().any(|header| header.to_ascii_lowercase().starts_with("accept-encoding: gzip")));
            if attempt == 0 {
                write!(socket, "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\nETag: \"pilot\"\r\nConnection: close\r\n\r\n", compressed.len()).unwrap();
                socket.write_all(&compressed).unwrap();
            } else {
                assert!(headers.iter().any(|header| header.eq_ignore_ascii_case("if-none-match: \"pilot\"")));
                write!(socket, "HTTP/1.1 304 Not Modified\r\nETag: \"pilot\"\r\nConnection: close\r\n\r\n").unwrap();
            }
        }
    });
    let agent = ureq::Agent::new_with_config(snapshot_config(
        Duration::from_secs(3), None, ureq::tls::RootCerts::PlatformVerifier,
    ));
    let mut response = request_snapshot(&agent, &url, None).unwrap().unwrap();
    let bytes = response.body_mut().with_config().limit(LIMIT).read_to_vec().unwrap();
    let parsed = parse_snapshot(&bytes, NOW).unwrap();
    let catalog = MarketCatalog::parse(br#"{"data":[{"slug":"rhino_prime","gameRef":"/Lotus/Test/RhinoPrime"}]}"#).unwrap();
    let path = dir.path().join("pilot-prices.json");
    save_cache(&path, &StoredSnapshot {
        version: 1, generated_at: parsed.generated_at, checked_at: NOW, etag: Some("\"pilot\"".into()),
        prices: project_quotes(&parsed, &catalog, NOW),
    }).unwrap();
    assert!(request_snapshot(&agent, &url, Some("\"pilot\"")).unwrap().is_none());
    server.join().unwrap();
    assert!(request_snapshot(&agent, &url, None).is_err());
    assert_eq!(quote_view(&read_cache(&path, NOW + 1000).unwrap().prices, NOW + 1000)
        ["/Lotus/Test/RhinoPrime"].price, Some(17.5));
}

#[test]
fn ranked_snapshot_keeps_exact_levels_out_of_generic_quotes() {
    let catalog = MarketCatalog::parse(br#"{"data":[{"slug":"fixture","gameRef":"/Lotus/Mod","maxRank":5}]}"#).unwrap();
    let mut source = serde_json::json!({"version":1,"generatedAt":NOW,"prices":{},"meta":{},"orderSummaries":{}});
    for (rank, price) in [("0", 3), ("5", 80), ("05", 23), ("6", 900)] {
        source["prices"][format!("fixture:rank-v3:r{rank}")] = serde_json::json!({
            "status":"ok","median":price,"timestamp":NOW,"priceBasis":PRICE_BASIS
        });
    }
    let network = parse_snapshot(&serde_json::to_vec(&source).unwrap(), NOW).unwrap();
    let prices = project_quotes(&network, &catalog, NOW);
    assert_eq!(prices.len(), 2);
    assert!(quote_view(&prices, NOW).is_empty());
    let ids = std::collections::BTreeSet::from(["/Lotus/Mod".to_owned()]);
    let rows = rank_view(&prices, &ids, NOW);
    assert_eq!(rows["/Lotus/Mod"][&0].price, Some(3.0));
    assert_eq!(rows["/Lotus/Mod"][&5].price, Some(80.0));
    assert!(rank_view(&prices, &ids, NOW + PRICE_TTL_MS + 1).is_empty());
}

#[test]
fn offline_set_identity_is_derived_from_the_market_reference_and_preserves_observation() {
    let source = serde_json::json!({
        "version":1,"generatedAt":NOW,"meta":{},"orderSummaries":{},
        "prices":{
            "item_prime_set":{"status":"ok","median":31,"timestamp":NOW-200,"priceBasis":PRICE_BASIS},
            "other":{"status":"ok","median":77,"timestamp":NOW,"priceBasis":PRICE_BASIS,"setSlug":"fake_set"}
        }
    });
    let catalog = MarketCatalog::parse(br#"{"data":[
        {"slug":"item_prime_set","gameRef":"/Lotus/Set"},
        {"slug":"other","gameRef":"/Lotus/Other"}
    ]}"#).unwrap();
    let network = parse_snapshot(&serde_json::to_vec(&source).unwrap(), NOW).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.json");
    save_cache(&path, &StoredSnapshot {
        version: 3, generated_at: NOW, checked_at: NOW, etag: None,
        prices: project_quotes(&network, &catalog, NOW),
    }).unwrap();
    let quotes = quote_view(&read_cache(&path, NOW + 100).unwrap().prices, NOW + 100);
    assert_eq!(quotes["/Lotus/Set"].set_slug.as_deref(), Some("item_prime_set"));
    assert_eq!(quotes["/Lotus/Set"].observed_at, NOW - 200);
    assert_eq!(quotes["/Lotus/Other"].set_slug, None);
}
