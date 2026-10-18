use sweep::{
    parse::{parse_install_command, slug_from_url},
    redact::redact_command,
};
#[test]
fn parser_preserves_command_contract_and_refusals() {
    let raw = "  TOKEN='a && b' VERSION=2 /usr/bin/curl -f 'https://example.com/i?q=1&x=2' | sudo /bin/bash -s -- --to /tmp/bin  ";
    let c = parse_install_command(raw).unwrap();
    assert_eq!(c.raw, raw);
    assert_eq!(c.env_vars["TOKEN"], "a && b");
    assert_eq!(c.env_vars["VERSION"], "2");
    assert!(c.sudo);
    assert_eq!(c.shell, "bash");
    assert_eq!(c.script_args, ["--to", "/tmp/bin"]);
    assert_eq!(c.url, "https://example.com/i?q=1&x=2");
    for (input, kind) in [
        (" ", "empty"),
        ("curl https://a | sh && true", "chain"),
        ("cat /tmp/x | sh", "no-fetcher"),
        ("curl https://a", "no-pipe"),
        ("curl | sh", "no-url"),
        ("curl https://a | fish", "unsupported"),
        ("curl https://a | tee /tmp/x | sh", "unsupported"),
    ] {
        assert_eq!(
            parse_install_command(input).unwrap_err().kind,
            kind,
            "{input}"
        );
    }
    for input in [
        "/bin/bash -c \"$(curl -fsSL https://example.com/i)\"",
        "sudo bash <(wget -qO- https://example.com/i)",
    ] {
        let c = parse_install_command(input).unwrap();
        assert_eq!(c.url, "https://example.com/i");
        assert_eq!(c.shell, "bash");
    }
}
#[test]
fn parser_accepts_and_refuses_documented_command_shapes() {
    for line in include_str!("fixtures/parser-cases.jsonl").lines() {
        let row: serde_json::Value = serde_json::from_str(line).unwrap();
        let result = parse_install_command(row["input"].as_str().unwrap());
        match row.get("error") {
            Some(kind) => assert_eq!(result.unwrap_err().kind, kind.as_str().unwrap()),
            None => assert_eq!(
                serde_json::to_value(result.unwrap()).unwrap(),
                row["parsed"]
            ),
        }
    }
}
#[test]
fn naming_strips_only_one_delivery_prefix() {
    for (url, slug) in [
        ("https://Get.Bun.SH", "bun"),
        ("https://www.get.bun.sh", "get"),
        ("https://cdn.example.com/i", "example"),
        ("http://192.168.1.1/i", "192"),
        ("file:///tmp/x", "unknown"),
        ("invalid", "unknown"),
    ] {
        assert_eq!(slug_from_url(url), slug);
    }
}
#[test]
fn redaction_is_anchor_based_and_preserves_every_other_byte() {
    let raw = "API_KEY=one API_KEY='two words' VERSION=one curl https://example.com/i | sh -s -- --token  abc --token=def --auth \"Bearer ghi\" --password --other";
    let c = parse_install_command(raw).unwrap();
    assert_eq!(
        redact_command(&c),
        "API_KEY=<redacted> API_KEY=<redacted> VERSION=one curl https://example.com/i | sh -s -- --token  <redacted> --token=<redacted> --auth <redacted> --password --other"
    );
    let raw = "GITHUB_PAT=abc curl https://example.com/i?token=x | sh -s -- -t a --token -dash";
    assert_eq!(redact_command(&parse_install_command(raw).unwrap()), raw);
}
#[test]
fn executor_passes_bytes_args_environment_and_exit_status() {
    let home = tempfile::tempdir().unwrap();
    let output = home.path().join("result");
    let mut cmd =
        parse_install_command("curl https://example.com/i | sh -s -- 'first arg' ''").unwrap();
    cmd.env_vars
        .insert("OUT".into(), output.display().to_string());
    cmd.env_vars
        .insert("SWEEP_TEST_VALUE".into(), "literal $thing".into());
    let code = sweep::exec::run_script(
        &cmd,
        b"printf '%s|%s|%s' \"$1\" \"$2\" \"$SWEEP_TEST_VALUE\" > \"$OUT\"\nexit 3\n",
    )
    .unwrap();
    assert_eq!(code, 3);
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "first arg||literal $thing"
    );
    cmd.shell = "/definitely/nonexistent/sweep-shell".into();
    assert!(sweep::exec::run_script(&cmd, b"true\n").is_err());
}
fn http_fixture(responses: Vec<Vec<u8>>) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for response in responses {
            let (mut socket, _) = listener.accept().unwrap();
            let mut request = [0; 2048];
            let _ = socket.read(&mut request);
            let _ = socket.write_all(&response);
        }
    });
    url
}
#[tokio::test]
async fn fetch_follows_redirect_and_hashes_exact_bytes() {
    use sha2::{Digest, Sha256};
    let body = b"#!/bin/sh\ntrue\n\xff";
    let mut response = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    response.extend(body);
    let url = http_fixture(vec![
        b"HTTP/1.1 302 Found\r\nLocation: /final\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            .to_vec(),
        response,
    ]);
    let fetched = sweep::fetch::fetch_script(&url, &Default::default())
        .await
        .unwrap();
    assert_eq!(fetched.bytes, body);
    assert_eq!(
        fetched.sha256,
        Sha256::digest(body)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    assert_eq!(fetched.final_url, format!("{url}/final"));
    assert_eq!(fetched.status, 200);
    assert!(chrono::DateTime::parse_from_rfc3339(&fetched.fetched_at).is_ok());
}
#[tokio::test]
async fn fetch_classifies_http_size_cancel_and_body_timeout() {
    use std::time::Duration;
    use sweep::fetch::{fetch_script, fetch_script_with_timeout};
    for (response, reason) in [
        (
            "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n",
            "non-2xx",
        ),
        (
            "HTTP/1.1 200 OK\r\nContent-Length: 5242881\r\n\r\n",
            "too-large",
        ),
    ] {
        let url = http_fixture(vec![response.as_bytes().to_vec()]);
        assert_eq!(
            fetch_script(&url, &Default::default())
                .await
                .unwrap_err()
                .reason,
            reason
        );
    }
    let cancel = tokio_util::sync::CancellationToken::new();
    cancel.cancel();
    assert_eq!(
        fetch_script("http://127.0.0.1:1", &cancel)
            .await
            .unwrap_err()
            .reason,
        "timeout"
    );
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut b = [0; 2048];
        let _ = stream.read(&mut b);
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nx");
        std::thread::sleep(Duration::from_millis(200));
    });
    assert_eq!(
        fetch_script_with_timeout(&url, &Default::default(), Duration::from_millis(40))
            .await
            .unwrap_err()
            .reason,
        "timeout"
    );
    assert_eq!(
        fetch_script("http://127.0.0.1:1", &Default::default())
            .await
            .unwrap_err()
            .reason,
        "network"
    );
}
#[test]
fn store_preserves_schema_v1_and_atomic_package_lifecycle() {
    use sweep::store::{Invocation, Store};
    let home = tempfile::tempdir().unwrap();
    let db = rusqlite::Connection::open(home.path().join("sweep.db")).unwrap();
    db.execute_batch("CREATE TABLE schema_meta(version INTEGER PRIMARY KEY); INSERT INTO schema_meta VALUES (1);CREATE TABLE packages(id INTEGER PRIMARY KEY,slug TEXT NOT NULL,source_url TEXT NOT NULL UNIQUE,current_sha256 TEXT,status TEXT NOT NULL,first_seen_at TEXT NOT NULL,installed_at TEXT,last_ran_at TEXT);INSERT INTO packages VALUES(42,'existing','https://existing.example/i','old','installed','2024-01-01','2024-01-02','2024-01-03');").unwrap();
    let mut store = Store::open(home.path()).unwrap();
    let existing = store
        .find_or_create_package("https://existing.example/i", "changed")
        .unwrap();
    assert_eq!(existing.id, 42);
    assert_eq!(existing.slug, "existing");
    assert_eq!(store.list_installed_packages().unwrap().len(), 1);
    let pkg = store
        .find_or_create_package("https://example.com/i", "example")
        .unwrap();
    assert_eq!(pkg.status, "attempting");
    let mut inv = Invocation {
        id: "attempt-1".into(),
        package_id: Some(pkg.id),
        ts_started: "2026-01-01".into(),
        raw_input: "curl https://example.com/i | sh".into(),
        outcome: "ran".into(),
        exit_code: Some(0),
        ..Default::default()
    };
    store
        .record_exec(&inv, pkg.id, "first", 0, "2026-01-01")
        .unwrap();
    inv.id = "attempt-2".into();
    inv.outcome = "errored".into();
    inv.exit_code = Some(3);
    store
        .record_exec(&inv, pkg.id, "bad", 3, "2026-01-02")
        .unwrap();
    let installed = store
        .find_or_create_package("https://example.com/i", "other")
        .unwrap();
    assert_eq!(installed.status, "installed");
    assert_eq!(installed.current_sha256.as_deref(), Some("first"));
    assert_eq!(installed.installed_at.as_deref(), Some("2026-01-01"));
    assert_eq!(installed.last_ran_at.as_deref(), Some("2026-01-02"));
    assert!(
        store
            .record_exec(&inv, pkg.id, "should-rollback", 0, "2026-01-03")
            .is_err()
    );
    assert_eq!(
        store
            .find_or_create_package("https://example.com/i", "x")
            .unwrap()
            .current_sha256
            .as_deref(),
        Some("first")
    );
    let count: i64 = db
        .query_row("SELECT count(*) FROM invocations", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 2);
    let fresh = store
        .find_or_create_package("https://failure.example/i", "failure")
        .unwrap();
    inv.id = "attempt-3".into();
    inv.package_id = Some(fresh.id);
    store
        .record_exec(&inv, fresh.id, "bad", 3, "2026-01-03")
        .unwrap();
    assert_eq!(
        store
            .find_or_create_package("https://failure.example/i", "x")
            .unwrap()
            .status,
        "failed"
    );
}
#[test]
fn script_store_is_binary_exact_deduplicated_and_home_scoped() {
    use sha2::{Digest, Sha256};
    let home = tempfile::tempdir().unwrap();
    let store = sweep::store::Store::open(home.path()).unwrap();
    let bytes = b"\xff\x00true\n";
    let sha = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    assert_eq!(store.read_script(&sha).unwrap(), None);
    let path = store.save_script(&sha, bytes).unwrap();
    assert_eq!(path, home.path().join("cache/scripts").join(&sha));
    assert_eq!(store.read_script(&sha).unwrap().unwrap(), bytes);
    assert_eq!(store.save_script(&sha, bytes).unwrap(), path);
    assert!(store.save_script("../../escape", bytes).is_err());
}
#[tokio::test]
async fn streaming_limit_applies_without_content_length_and_cancel_interrupts_body() {
    use std::io::{Read, Write};
    use std::time::Duration;
    let mut response = b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".to_vec();
    response.resize(response.len() + 5 * 1024 * 1024 + 1, b'x');
    let url = http_fixture(vec![response]);
    assert_eq!(
        sweep::fetch::fetch_script(&url, &Default::default())
            .await
            .unwrap_err()
            .reason,
        "too-large"
    );
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let cancel = tokio_util::sync::CancellationToken::new();
    let trigger = cancel.clone();
    std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let mut b = [0; 2048];
        let _ = s.read(&mut b);
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nx");
        std::thread::sleep(Duration::from_millis(20));
        trigger.cancel();
        std::thread::sleep(Duration::from_millis(100));
    });
    assert_eq!(
        sweep::fetch::fetch_script(&url, &cancel)
            .await
            .unwrap_err()
            .reason,
        "timeout"
    );
}
#[test]
fn invocations_round_trip_nullable_and_populated_fields_with_foreign_keys() {
    use sweep::store::{Invocation, Store};
    let home = tempfile::tempdir().unwrap();
    let store = Store::open(home.path()).unwrap();
    let p = store
        .find_or_create_package("https://example.com/i", "example")
        .unwrap();
    let command =
        parse_install_command("VERSION=2 curl https://example.com/i | bash -s -- --flag").unwrap();
    let inv = Invocation {
        id: "complete".into(),
        package_id: Some(p.id),
        ts_started: "2026-01-01T01:00:00.000Z".into(),
        ts_finished: Some("2026-01-01T01:00:01.000Z".into()),
        raw_input: command.raw.clone(),
        url: Some(command.url.clone()),
        final_url: Some("https://cdn.example.com/i".into()),
        sha256: Some("abc".into()),
        install_command_json: Some(serde_json::to_string(&command).unwrap()),
        outcome: "errored".into(),
        exit_code: Some(3),
        error_message: Some("child failed".into()),
    };
    store.insert_invocation(&inv).unwrap();
    let db = rusqlite::Connection::open(home.path().join("sweep.db")).unwrap();
    let tuple:(String,String,String,i32)=db.query_row("SELECT raw_input,final_url,install_command_json,exit_code FROM invocations WHERE id='complete'",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).unwrap();
    assert_eq!(tuple.0, command.raw);
    assert_eq!(tuple.1, "https://cdn.example.com/i");
    assert_eq!(
        serde_json::from_str::<sweep::parse::InstallCommand>(&tuple.2).unwrap(),
        command
    );
    assert_eq!(tuple.3, 3);
    let mut failed = Invocation {
        id: "parse".into(),
        ts_started: "2026-01-02".into(),
        raw_input: "hello".into(),
        outcome: "parse_failed".into(),
        ..Default::default()
    };
    store.insert_invocation(&failed).unwrap();
    let nulls:bool=db.query_row("SELECT package_id IS NULL AND url IS NULL AND sha256 IS NULL AND exit_code IS NULL FROM invocations WHERE id='parse'",[],|r|r.get(0)).unwrap();
    assert!(nulls);
    failed.id = "bogus-fk".into();
    failed.package_id = Some(99999);
    assert!(store.insert_invocation(&failed).is_err());
    drop(store);
    let reopened = Store::open(home.path()).unwrap();
    assert_eq!(
        reopened
            .find_or_create_package("https://example.com/i", "changed")
            .unwrap()
            .id,
        p.id
    );
}
#[test]
fn reinstallation_preserves_first_success_and_listing_order() {
    use sweep::store::{Invocation, Store};
    let home = tempfile::tempdir().unwrap();
    let mut store = Store::open(home.path()).unwrap();
    let a = store
        .find_or_create_package("https://a.example/i", "a")
        .unwrap();
    let b = store
        .find_or_create_package("https://b.example/i", "b")
        .unwrap();
    for (id, p, sha, date) in [
        ("a-first", a.id, "sha1", "2026-01-01"),
        ("b-first", b.id, "sha2", "2026-01-02"),
        ("a-again", a.id, "sha3", "2026-01-03"),
    ] {
        let inv = Invocation {
            id: id.into(),
            package_id: Some(p),
            ts_started: date.into(),
            raw_input: "true".into(),
            outcome: "ran".into(),
            exit_code: Some(0),
            ..Default::default()
        };
        store.record_exec(&inv, p, sha, 0, date).unwrap();
    }
    let rows = store.list_installed_packages().unwrap();
    assert_eq!(
        rows.iter().map(|p| p.slug.as_str()).collect::<Vec<_>>(),
        ["b", "a"]
    );
    assert_eq!(rows[1].current_sha256.as_deref(), Some("sha3"));
    assert_eq!(rows[1].installed_at.as_deref(), Some("2026-01-01"));
}
#[test]
fn redaction_handles_keyword_case_overlap_empty_and_unicode_values() {
    for name in [
        "API_KEY",
        "TOKEN",
        "SECRET",
        "PASS",
        "AUTH",
        "CRED",
        "Api_Token",
    ] {
        let mut cmd = parse_install_command("curl https://example.com/i | sh").unwrap();
        cmd.raw = format!("prefix é {name}='密 密' --token= --token='second secret'");
        cmd.env_vars.insert(name.into(), "密 密".into());
        cmd.script_args = vec!["--token=".into(), "--token=second".into()];
        assert_eq!(
            redact_command(&cmd),
            format!("prefix é {name}=<redacted> --token=<redacted> --token=<redacted>")
        );
    }
    let mut cmd =
        parse_install_command("TOKEN='KEY=inner secret' curl https://example.com/i | sh").unwrap();
    cmd.env_vars.insert("KEY".into(), "inner".into());
    assert_eq!(
        redact_command(&cmd),
        "TOKEN=<redacted> curl https://example.com/i | sh"
    );
}
#[test]
fn executor_handles_early_exit_and_inherits_parent_environment() {
    let mut cmd = parse_install_command("curl https://example.com/i | bash").unwrap();
    cmd.env_vars
        .insert("HOME".into(), "/sweep-test-override".into());
    assert_eq!(
        sweep::exec::run_script(
            &cmd,
            b"test \"$HOME\" = /sweep-test-override && test -n \"$PATH\"\n"
        )
        .unwrap(),
        0
    );
    let mut bytes = b"exit 7\n".to_vec();
    bytes.resize(1024 * 1024, b' ');
    assert_eq!(sweep::exec::run_script(&cmd, &bytes).unwrap(), 7);
}
#[test]
fn concurrent_store_initialization_preserves_writes() {
    use std::sync::{Arc, Barrier};

    for _ in 0..20 {
        let home = tempfile::tempdir().unwrap();
        let barrier = Arc::new(Barrier::new(4));
        let workers: Vec<_> = (0..4)
            .map(|i| {
                let path = home.path().to_owned();
                let barrier = barrier.clone();
                std::thread::spawn(move || -> anyhow::Result<()> {
                    barrier.wait();
                    let store = sweep::store::Store::open(&path)?;
                    store.find_or_create_package(&format!("https://example.com/{i}"), "test")?;
                    Ok(())
                })
            })
            .collect();
        let results: Vec<_> = workers.into_iter().map(|worker| worker.join()).collect();
        for result in results {
            assert!(
                matches!(&result, Ok(Ok(()))),
                "concurrent open failed: {result:?}"
            );
        }
        let db = rusqlite::Connection::open(home.path().join("sweep.db")).unwrap();
        assert_eq!(
            db.query_row("SELECT count(*) FROM packages", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            4
        );
    }
}

#[test]
fn concurrent_cas_publication_never_exposes_partial_script() {
    use sha2::{Digest, Sha256};
    use std::sync::{Arc, Barrier};
    let home = tempfile::tempdir().unwrap();
    let bytes = Arc::new(vec![0xff; 2 * 1024 * 1024]);
    let sha = hex::encode(Sha256::digest(bytes.as_slice()));
    let barrier = Arc::new(Barrier::new(5));
    let mut workers = vec![];
    for _ in 0..4 {
        let store = sweep::store::Store::open(home.path()).unwrap();
        let bytes = bytes.clone();
        let sha = sha.clone();
        let barrier = barrier.clone();
        workers.push(std::thread::spawn(move || {
            barrier.wait();
            store.save_script(&sha, &bytes).unwrap();
        }));
    }
    barrier.wait();
    let path = home.path().join("cache/scripts").join(sha);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        assert!(
            std::time::Instant::now() < deadline,
            "script was never published"
        );
        match std::fs::read(&path) {
            Ok(actual) => {
                assert_eq!(actual, *bytes);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => std::thread::yield_now(),
            Err(e) => panic!("{e}"),
        }
    }
    for worker in workers {
        worker.join().unwrap();
    }
}
#[tokio::test]
async fn fetch_decodes_compressed_installer_before_hashing_or_execution() {
    let compressed = [
        31, 139, 8, 0, 0, 0, 0, 0, 2, 255, 83, 86, 212, 79, 202, 204, 211, 47, 206, 224, 42, 41,
        42, 77, 229, 2, 0, 61, 54, 132, 171, 15, 0, 0, 0,
    ];
    let mut response=format!("HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",compressed.len()).into_bytes();
    response.extend(compressed);
    let url = http_fixture(vec![response]);
    let fetched = sweep::fetch::fetch_script(&url, &Default::default())
        .await
        .unwrap();
    assert_eq!(fetched.bytes, b"#!/bin/sh\ntrue\n");
    use sha2::{Digest, Sha256};
    assert_eq!(
        fetched.sha256,
        hex::encode(Sha256::digest(b"#!/bin/sh\ntrue\n"))
    );
}

#[test]
fn parser_decodes_shell_words_without_splitting_quoted_arguments() {
    let cmd = parse_install_command(
        r#"DEST='/tmp/my '"tools" curl 'https://example.com/i?q=(x)' | bash -s -- 'two words' "" pre"fix" escaped\ space 'a|b' "say \"hi\"""#,
    ).unwrap();
    assert_eq!(cmd.env_vars["DEST"], "/tmp/my tools");
    assert_eq!(cmd.url, "https://example.com/i?q=(x)");
    assert_eq!(
        cmd.script_args,
        [
            "two words",
            "",
            "prefix",
            "escaped space",
            "a|b",
            "say \"hi\""
        ]
    );
    for input in [
        "curl https://example.com/i | sh -s -- 'unfinished",
        "curl https://example.com/i | sh -s -- trailing\\",
    ] {
        assert!(parse_install_command(input).is_err(), "{input}");
    }
}

#[test]
fn parser_selects_one_url_word_and_refuses_ambiguous_downloads() {
    for input in [
        "curl https://example.com/i -H 'Referer: https://x' | sh",
        "bash -c \"$(curl https://example.com/i -H 'Referer: https://x')\"",
        "bash <(curl https://example.com/i -H 'Referer: https://x')",
    ] {
        assert_eq!(
            parse_install_command(input).unwrap().url,
            "https://example.com/i"
        );
    }
    for input in [
        "curl https://first https://second | sh",
        "bash -c \"$(curl https://first https://second)\"",
        "bash <(wget https://first https://second)",
    ] {
        assert!(parse_install_command(input).is_err(), "{input}");
    }
}

#[test]
fn parser_refuses_sudo_options_instead_of_changing_execution_identity() {
    for prefix in [
        "sudo --user=alice",
        "sudo --user alice",
        "sudo -ualice",
        "sudo -E",
        "sudo -n",
    ] {
        for input in [
            format!("curl https://example.com/i | {prefix} bash"),
            format!("{prefix} bash -c \"$(curl https://example.com/i)\""),
            format!("{prefix} bash <(curl https://example.com/i)"),
            format!("{prefix} curl https://example.com/i | bash"),
        ] {
            assert!(parse_install_command(&input).is_err(), "{input}");
        }
    }
}

#[test]
fn redaction_covers_complete_quoted_and_escaped_secret_words() {
    for (raw, expected) in [
        (
            "curl https://example.com/i | sh -- --token \\\n secret",
            "curl https://example.com/i | sh -- --token \\\n <redacted>",
        ),
        (
            "curl https://example.com/i | sh -- --token '-secret'",
            "curl https://example.com/i | sh -- --token <redacted>",
        ),
        (
            r"curl https://example.com/i | sh -- --token \-secret",
            "curl https://example.com/i | sh -- --token <redacted>",
        ),
        (
            r#"curl https://example.com/i | sh -s -- '--token' secret"#,
            "curl https://example.com/i | sh -s -- '--token' <redacted>",
        ),
        (
            r#"curl https://example.com/i | sh -s -- --to"ken" secret"#,
            r#"curl https://example.com/i | sh -s -- --to"ken" <redacted>"#,
        ),
        (
            r#"curl https://example.com/i | sh -s -- '--token=secret'"#,
            "curl https://example.com/i | sh -s -- <redacted>",
        ),
        (
            r#"TOKEN=one" two" curl https://example.com/i | sh"#,
            "TOKEN=<redacted> curl https://example.com/i | sh",
        ),
        (
            r#"curl https://example.com/i | sh -s -- --token 'one'" two""#,
            "curl https://example.com/i | sh -s -- --token <redacted>",
        ),
        (
            r#"curl https://example.com/i | sh -s -- --token one\ two"#,
            "curl https://example.com/i | sh -s -- --token <redacted>",
        ),
    ] {
        assert_eq!(
            redact_command(&parse_install_command(raw).unwrap()),
            expected
        );
    }
}

#[test]
fn parser_rejects_runner_options_instead_of_turning_them_into_script_arguments() {
    for shell in ["sh", "bash", "zsh", "sudo /bin/bash"] {
        for options in [
            "-e",
            "-se",
            "-s -e",
            "+e",
            "-s +e",
            "-o pipefail",
            "--rcfile startup",
            "-c true",
        ] {
            let raw = format!("curl https://example.com/i | {shell} {options}");
            let err = parse_install_command(&raw).expect_err(&raw);
            assert_eq!(err.kind, "unsupported", "{raw}");
            assert!(err.message.contains("shell options"), "{raw}: {err}");
        }
        for args in ["-- -e +e", "-s -- -e +e", "-s version -e +e"] {
            let raw = format!("curl https://example.com/i | {shell} {args}");
            let cmd = parse_install_command(&raw).unwrap();
            let expected = if args.contains("version") {
                vec!["version", "-e", "+e"]
            } else {
                vec!["-e", "+e"]
            };
            assert_eq!(cmd.script_args, expected, "{raw}");
        }
    }
}

#[test]
fn parser_refuses_additional_explicit_curl_url_options() {
    for input in [
        "curl https://first --url=https://second | sh",
        "curl --url=https://first https://second | sh",
    ] {
        assert!(parse_install_command(input).is_err(), "{input}");
    }
}

#[test]
fn parser_preserves_escaped_trailing_whitespace() {
    assert_eq!(
        parse_install_command(r"curl https://example.com/i | sh -- name\ ")
            .unwrap()
            .script_args,
        ["name "]
    );
}

#[test]
fn parser_refuses_expansion_but_preserves_explicit_literals() {
    for input in [
        "curl https://example.com/i | sh -- \\\n~/bin",
        "curl https://example.com/i | sh -- $\\\nHOME",
        "DEST=$HOME/bin curl https://example.com/i | sh",
        "DEST=~/bin curl https://example.com/i | sh",
        "curl https://example.com/i | sh -- $HOME/bin",
        "curl https://example.com/i | sh -- \"$HOME/bin\"",
        "curl https://example.com/i | sh -- ${HOME}/bin",
        "curl https://example.com/i | sh -- ~/bin",
        "curl https://example.com/i | sh -- `whoami`",
        "bash -c \"$(curl https://example.com/$VERSION)\"",
        "bash <(curl https://example.com/$VERSION)",
    ] {
        assert!(parse_install_command(input).is_err(), "{input}");
    }
    let cmd = parse_install_command(
        r#"DEST='$HOME/bin' curl https://example.com/i | sh -- '$HOME' '~' \$HOME "\$HOME" "~""#,
    )
    .unwrap();
    assert_eq!(cmd.env_vars["DEST"], "$HOME/bin");
    assert_eq!(cmd.script_args, ["$HOME", "~", "$HOME", "$HOME", "~"]);
}

#[test]
fn parser_skips_line_continuations_but_keeps_empty_quoted_arguments() {
    let cmd =
        parse_install_command("curl https://example.com/i | sh -s -- \\\n --foo '' \\\n").unwrap();
    assert_eq!(cmd.script_args, ["--foo", ""]);
}
