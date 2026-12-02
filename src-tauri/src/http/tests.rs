use super::*;

#[test]
fn returns_parsed_json_and_sends_the_given_headers() {
    let (url, request) = serve_once("200 OK", r#"{"ok":true}"#);
    let value = get_json(&url, &[("Authorization", "Bearer t0k"), ("X-Probe", "1")]).unwrap();
    assert_eq!(value["ok"], serde_json::Value::Bool(true));
    let head = request.join().unwrap();
    assert_eq!(
        head_header(&head, "authorization"),
        Some("Bearer t0k"),
        "{head}"
    );
    assert_eq!(head_header(&head, "x-probe"), Some("1"), "{head}");
    assert!(
        head_header(&head, "user-agent").is_some_and(|agent| agent.starts_with("on-n-off/")),
        "{head}"
    );
    assert_eq!(
        head_header(&head, "accept"),
        Some("application/json"),
        "{head}"
    );
}

#[test]
fn unauthorized_and_forbidden_are_unauthorized() {
    for status in ["401 Unauthorized", "403 Forbidden"] {
        let (url, request) = serve_once(status, r#"{"error":"nope"}"#);
        assert_eq!(
            get_json(&url, &[]),
            Err(HttpError::Unauthorized),
            "{status}"
        );
        request.join().unwrap();
    }
}

#[test]
fn a_get_that_says_when_a_403_is_a_rate_limit_keeps_any_other_403_as_a_status() {
    let cases: [(&[&str], Result<serde_json::Value, HttpError>); 3] = [
        (
            &["X-RateLimit-Remaining: 0", "X-RateLimit-Reset: 1787000300"],
            Err(HttpError::RateLimited(RateLimitReset::At(1_787_000_300))),
        ),
        (
            &["Retry-After: 30"],
            Err(HttpError::RateLimited(RateLimitReset::RetryAfter(30))),
        ),
        (&["X-RateLimit-Remaining: 12"], Err(HttpError::Status(403))),
    ];
    for (headers, expected) in cases {
        let (url, request) = serve_once_capturing("403 Forbidden", headers, "{}");
        assert_eq!(
            get_json_with(&url, &[], Forbidden::RateLimitWhenSaid),
            expected,
            "{headers:?}"
        );
        request.join().unwrap();
    }
    let (url, request) = serve_once_capturing("401 Unauthorized", &[], "{}");
    assert_eq!(
        get_json_with(&url, &[], Forbidden::RateLimitWhenSaid),
        Err(HttpError::Unauthorized)
    );
    request.join().unwrap();
}

#[test]
fn a_throttled_get_is_rate_limited_until_its_retry_after() {
    for (headers, reset) in [
        (&["Retry-After: 30"][..], RateLimitReset::RetryAfter(30)),
        (&[][..], RateLimitReset::Unknown),
    ] {
        let (url, request) = serve_once_capturing("429 Too Many Requests", headers, "{}");
        assert_eq!(
            get_json(&url, &[]),
            Err(HttpError::RateLimited(reset)),
            "{headers:?}"
        );
        request.join().unwrap();
    }
}

#[test]
fn other_error_statuses_keep_their_code() {
    let (url, request) = serve_once("503 Service Unavailable", "");
    assert_eq!(get_json(&url, &[]), Err(HttpError::Status(503)));
    request.join().unwrap();
}

#[test]
fn a_non_json_body_is_a_parse_error() {
    let (url, request) = serve_once("200 OK", "<html>");
    assert!(matches!(get_json(&url, &[]), Err(HttpError::Parse(_))));
    request.join().unwrap();
}

#[test]
fn a_loopback_server_nobody_calls_gives_up_at_its_deadline() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let server = std::thread::spawn(move || {
        accept_within(&listener, Duration::from_millis(50));
    });
    let started = std::time::Instant::now();
    while !server.is_finished() {
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the server is still waiting for a request long after its deadline"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let panic = server
        .join()
        .expect_err("a server nobody called has no connection to hand over");
    let message = panic
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| panic.downcast_ref::<&str>().copied())
        .unwrap_or_default();
    assert!(
        message.contains("no request reached the loopback server"),
        "{message}"
    );
}

#[test]
fn a_one_shot_server_reads_a_request_that_arrives_after_it_accepts() {
    use std::io::{Read, Write};

    let (url, server) = serve_once("200 OK", "{}");
    let address = url
        .strip_prefix("http://")
        .and_then(|rest| rest.split('/').next())
        .unwrap();
    let mut client = std::net::TcpStream::connect(address).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    client
        .write_all(b"GET /usage HTTP/1.1\r\nHost: x\r\n\r\n")
        .unwrap();
    let mut reply = String::new();
    client.read_to_string(&mut reply).unwrap();

    assert!(reply.starts_with("HTTP/1.1 200 OK"), "{reply}");
    let head = server.join().expect("the server read the late request");
    assert!(head.starts_with("GET /usage "), "{head}");
}

#[test]
fn a_refused_url_fails_at_once_and_no_server_can_take_it() {
    let url = refused_url();
    let address = url
        .strip_prefix("http://")
        .and_then(|rest| rest.split('/').next())
        .unwrap();
    let squatter = std::net::TcpListener::bind(address).unwrap();
    assert_ne!(
        squatter.local_addr().unwrap().to_string(),
        address,
        "a server can listen on the refused address"
    );

    let started = std::time::Instant::now();
    let result = get_json(&url, &[]);
    assert!(matches!(result, Err(HttpError::Network(_))), "{result:?}");
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "refused after {:?}",
        started.elapsed()
    );
}

#[test]
fn a_never_asked_server_tells_whether_it_was_asked() {
    let (listener, _url) = never_asked();
    assert!(!was_asked(&listener), "nothing has connected yet");
    let _client = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !was_asked(&listener) {
        assert!(
            std::time::Instant::now() < deadline,
            "a connection that was made went unseen"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn test_requests_ignore_a_proxy_the_environment_names() {
    let proxied = || {
        ureq::Agent::config_builder().proxy(Some(ureq::Proxy::new("http://127.0.0.1:9").unwrap()))
    };
    assert!(agent_config(proxied(), false).proxy().is_none());
    assert!(
        agent_config(proxied(), true).proxy().is_some(),
        "the app keeps the proxy its environment names"
    );
}

#[test]
fn post_json_sends_a_bearer_json_body_and_parses_the_reply() {
    let (url, request) = serve_once_capturing("200 OK", &[], r#"{"data":{"ok":true}}"#);
    let body = serde_json::json!({ "query": "{ viewer { login } }", "variables": { "n": 1 } });
    let value = post_json(&url, "t0k", &body, TIMEOUT).unwrap();
    assert_eq!(value["data"]["ok"], Value::Bool(true));
    let captured = request.join().unwrap();
    assert!(
        captured.head.starts_with("POST /graphql "),
        "{}",
        captured.head
    );
    assert_eq!(
        head_header(&captured.head, "authorization"),
        Some("Bearer t0k"),
        "{}",
        captured.head
    );
    assert_eq!(
        head_header(&captured.head, "content-type"),
        Some("application/json"),
        "{}",
        captured.head
    );
    assert_eq!(
        head_header(&captured.head, "accept"),
        Some("application/json"),
        "{}",
        captured.head
    );
    assert!(
        head_header(&captured.head, "user-agent")
            .is_some_and(|agent| agent.starts_with("on-n-off/")),
        "{}",
        captured.head
    );
    assert_eq!(
        serde_json::from_str::<Value>(&captured.body).unwrap(),
        body,
        "{}",
        captured.body
    );
}

#[test]
fn post_json_maps_401_to_unauthorized_but_a_plain_403_keeps_its_code() {
    let (url, request) =
        serve_once_capturing("401 Unauthorized", &[], r#"{"message":"Bad credentials"}"#);
    assert_eq!(
        post_json(&url, "t", &serde_json::json!({}), TIMEOUT),
        Err(HttpError::Unauthorized)
    );
    request.join().unwrap();

    let (url, request) = serve_once_capturing(
        "403 Forbidden",
        &[],
        r#"{"message":"Resource not accessible by integration"}"#,
    );
    assert_eq!(
        post_json(&url, "t", &serde_json::json!({}), TIMEOUT),
        Err(HttpError::Status(403))
    );
    request.join().unwrap();
}

#[test]
fn post_json_reports_an_exhausted_primary_rate_limit_with_its_reset_instant() {
    let (url, request) = serve_once_capturing(
        "403 Forbidden",
        &["X-RateLimit-Remaining: 0", "X-RateLimit-Reset: 1787022473"],
        r#"{"message":"API rate limit exceeded"}"#,
    );
    assert_eq!(
        post_json(&url, "t", &serde_json::json!({}), TIMEOUT),
        Err(HttpError::RateLimited(RateLimitReset::At(1_787_022_473)))
    );
    request.join().unwrap();
}

#[test]
fn post_json_passes_a_secondary_limit_retry_after_through_as_seconds() {
    let (url, request) = serve_once_capturing(
        "429 Too Many Requests",
        &["Retry-After: 60"],
        r#"{"message":"You have exceeded a secondary rate limit"}"#,
    );
    assert_eq!(
        post_json(&url, "t", &serde_json::json!({}), TIMEOUT),
        Err(HttpError::RateLimited(RateLimitReset::RetryAfter(60)))
    );
    request.join().unwrap();
}

#[test]
fn post_json_without_a_reset_hint_is_still_rate_limited() {
    let (url, request) =
        serve_once_capturing("429 Too Many Requests", &[], r#"{"message":"slow down"}"#);
    assert_eq!(
        post_json(&url, "t", &serde_json::json!({}), TIMEOUT),
        Err(HttpError::RateLimited(RateLimitReset::Unknown))
    );
    request.join().unwrap();
}

#[test]
fn post_json_other_statuses_parse_failures_and_refusals_map_like_get() {
    let (url, request) = serve_once_capturing("500 Internal Server Error", &[], "");
    assert_eq!(
        post_json(&url, "t", &serde_json::json!({}), TIMEOUT),
        Err(HttpError::Status(500))
    );
    request.join().unwrap();

    let (url, request) = serve_once_capturing("200 OK", &[], "<html>");
    assert!(matches!(
        post_json(&url, "t", &serde_json::json!({}), TIMEOUT),
        Err(HttpError::Parse(_))
    ));
    request.join().unwrap();

    assert!(matches!(
        post_json(&refused_url(), "t", &serde_json::json!({}), TIMEOUT),
        Err(HttpError::Network(_))
    ));
}

#[test]
fn rate_limited_errors_describe_themselves_without_leaking_anything() {
    assert_eq!(
        HttpError::RateLimited(RateLimitReset::At(1)).to_string(),
        "rate limited"
    );
}

#[test]
fn post_grant_sends_the_body_without_an_authorization_header() {
    let (url, request) = serve_once_capturing("200 OK", &[], r#"{"access_token":"new"}"#);
    let body = serde_json::json!({ "grant_type": "refresh_token", "refresh_token": "rt" });
    let value = post_grant(&url, &body).unwrap();
    assert_eq!(value["access_token"], "new");

    let captured = request.join().unwrap();
    assert!(
        !captured.head.to_lowercase().contains("authorization:"),
        "a grant carries its own credential in the body: {}",
        captured.head
    );
    assert_eq!(
        head_header(&captured.head, "content-type"),
        Some("application/json"),
        "{}",
        captured.head
    );
    assert_eq!(
        serde_json::from_str::<Value>(&captured.body).unwrap(),
        body,
        "the grant arrives as sent"
    );
}

#[test]
fn post_grant_keeps_a_refused_grant_apart_from_a_transport_failure() {
    let (url, request) =
        serve_once_capturing("400 Bad Request", &[], r#"{"error":"invalid_grant"}"#);
    assert_eq!(
        post_grant(&url, &serde_json::json!({})),
        Err(HttpError::Status(400))
    );
    request.join().unwrap();

    let (url, request) = serve_once_capturing("401 Unauthorized", &[], "{}");
    assert_eq!(
        post_grant(&url, &serde_json::json!({})),
        Err(HttpError::Unauthorized)
    );
    request.join().unwrap();

    let (url, request) = serve_once_capturing("503 Service Unavailable", &[], "{}");
    assert_eq!(
        post_grant(&url, &serde_json::json!({})),
        Err(HttpError::Status(503))
    );
    request.join().unwrap();

    let (url, request) = serve_once_capturing("429 Too Many Requests", &["Retry-After: 30"], "{}");
    assert_eq!(
        post_grant(&url, &serde_json::json!({})),
        Err(HttpError::Status(429))
    );
    request.join().unwrap();

    assert!(matches!(
        post_grant(&refused_url(), &serde_json::json!({})),
        Err(HttpError::Network(_))
    ));
}

#[test]
fn post_grant_reports_an_unreadable_success_as_a_parse_failure() {
    let (url, request) = serve_once_capturing("200 OK", &[], "<html>gateway</html>");
    assert!(matches!(
        post_grant(&url, &serde_json::json!({})),
        Err(HttpError::Parse(_))
    ));
    request.join().unwrap();
}

#[test]
fn a_request_nobody_answers_in_time_is_timed_out_apart_from_a_network_failure() {
    let (listener, url) = never_asked();

    assert_eq!(
        get_text(&url, Duration::from_millis(50)),
        Err(HttpError::TimedOut)
    );
    assert_eq!(HttpError::TimedOut.to_string(), "network error: timed out");
    assert!(matches!(
        get_text(&refused_url(), Duration::from_millis(50)),
        Err(HttpError::Network(_))
    ));
    drop(listener);
}
