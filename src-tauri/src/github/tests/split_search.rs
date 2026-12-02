use super::*;
use crate::http::serve_rounds;
use connection::Failure;

const SEARCHES: [&str; 5] = ["mine", "review", "direct", "assigned", "merged"];
const TIMED_OUT: &str = "Could not reach GitHub (network error: timed out).";

fn whole_search_unanswered() -> FakeGithub {
    FakeGithub::default().failing_with(Failure {
        unanswered: true,
        ..Failure::new(GithubStatus::Network, TIMED_OUT)
    })
}

fn alone(search: &str) -> Value {
    let whole = reply();
    json!({ "data": {
        "viewer": whole["data"]["viewer"],
        "rateLimit": whole["data"]["rateLimit"],
        search: whole["data"][search],
    } })
}

fn searches_in(document: &str) -> Vec<&'static str> {
    SEARCHES
        .into_iter()
        .filter(|search| document.contains(&format!("{search}: search(")))
        .collect()
}

fn searches_asked(github: &FakeGithub, request: usize) -> Vec<&'static str> {
    searches_in(github.body(request)["query"].as_str().unwrap())
}

#[test]
fn a_search_github_did_not_answer_is_read_one_search_per_request() {
    let whole =
        Harness::new("gh-split-whole", &["org:acme"], 60).read(&answering(reply()), NOW, true);
    let harness = Harness::new("gh-split-apart", &["org:acme"], 60);
    let github = SEARCHES
        .into_iter()
        .map(alone)
        .fold(whole_search_unanswered(), FakeGithub::reply);

    let apart = harness.read(&github, NOW, true);

    assert_eq!(apart.status, GithubStatus::Ok);
    assert_eq!(apart.hint, None);
    assert!(!apart.stale);
    assert_eq!(apart.warnings, Vec::<String>::new());
    assert_eq!(apart.data, whole.data);
    assert_eq!(apart.data.review_requested.items.len(), 2);

    assert_eq!(github.requests(), 6);
    assert_eq!(github.unanswered(), 0);
    assert_eq!(searches_asked(&github, 0), SEARCHES);
    for (index, search) in SEARCHES.into_iter().enumerate() {
        assert_eq!(searches_asked(&github, index + 1), [search]);
    }
    let remembered = harness.read(&FakeGithub::default(), NOW + 1, false);
    assert_eq!(remembered.data, whole.data, "the read is remembered");
}

#[test]
fn only_a_search_github_did_not_answer_is_asked_again() {
    for (index, failure) in [
        Failure::new(
            GithubStatus::Network,
            "Could not reach GitHub (network error: refused).",
        ),
        Failure::new(
            GithubStatus::RateLimited,
            "GitHub rate limit reached — polling resumes in 5 min.",
        ),
        Failure::new(
            GithubStatus::TokenRejected,
            "GitHub rejected the `gh` login — run `gh auth login` again, then refresh.",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let harness = Harness::new(&format!("gh-split-not-asked-{index}"), &[], 60);
        let github = FakeGithub::default().failing_with(failure.clone());

        let dto = harness.read(&github, NOW, true);

        assert_eq!(dto.status, failure.status);
        assert_eq!(dto.hint.as_deref(), Some(failure.hint.as_str()));
        assert_eq!(github.requests(), 1, "{failure:?}");
    }
}

#[test]
fn a_search_that_fails_on_its_own_fails_the_read_over_the_last_one() {
    let harness = Harness::new("gh-split-part-fails", &[], 60);
    let last = harness.read(&answering(reply()), NOW, true);
    let github = whole_search_unanswered()
        .reply(alone("mine"))
        .failing_with(Failure::new(
            GithubStatus::RateLimited,
            "GitHub rate limit reached — polling resumes in 5 min.",
        ))
        .failing_reply("Could not reach GitHub (HTTP 502).")
        .reply(alone("assigned"))
        .reply(alone("merged"));

    let dto = harness.read(&github, NOW + 60, true);

    assert_eq!(dto.status, GithubStatus::RateLimited);
    assert_eq!(
        dto.hint.as_deref(),
        Some("GitHub rate limit reached — polling resumes in 5 min."),
        "the first search that failed speaks for the read"
    );
    assert!(dto.stale);
    assert_eq!(dto.data, last.data);
    assert_eq!(github.requests(), 6);
}

#[test]
fn a_search_answered_without_data_fails_the_read_instead_of_emptying_its_list() {
    let harness = Harness::new("gh-split-part-unreadable", &[], 60);
    let github = whole_search_unanswered()
        .reply(alone("mine"))
        .reply(json!({ "data": null, "errors": [{ "message": "Something went wrong." }] }))
        .reply(alone("direct"))
        .reply(alone("assigned"))
        .reply(alone("merged"));

    let dto = harness.read(&github, NOW, true);

    assert_eq!(dto.status, GithubStatus::Network);
    assert_eq!(
        dto.hint.as_deref(),
        Some("GitHub sent an unreadable reply (Something went wrong.).")
    );
    assert!(!dto.stale, "nothing was read, so nothing is remembered");
    assert_eq!(dto.data.mine.items.len(), 0);
}

#[test]
fn what_github_warns_about_one_search_is_kept_as_a_warning_on_the_read() {
    let harness = Harness::new("gh-split-warnings", &[], 60);
    let mut assigned = alone("assigned");
    assigned["errors"] = json!([{ "message": "Assigned is partial." }]);
    let mut merged = alone("merged");
    merged["errors"] = json!([{ "message": "Merged is partial." }]);
    let github = whole_search_unanswered()
        .reply(alone("mine"))
        .reply(alone("review"))
        .reply(alone("direct"))
        .reply(assigned)
        .reply(merged);

    let dto = harness.read(&github, NOW, true);

    assert_eq!(dto.status, GithubStatus::Ok);
    assert_eq!(dto.warnings, ["Assigned is partial.", "Merged is partial."]);
    assert_eq!(dto.data.mine.items.len(), 1);
}

#[test]
fn over_http_a_search_github_answers_with_a_server_error_is_read_from_five_requests_sent_together()
{
    let whole_harness = Harness::new("gh-split-http-whole", &[], 60);
    let whole_gh = gh(&whole_harness.home.join("cli"), "gho_t");
    let (url, server) = serve_sequence(&[("200 OK", &[], REPLY)]);
    let whole = whole_harness.read_http(&whole_gh, &url, NOW, true);
    server.join().unwrap();

    let harness = Harness::new("gh-split-http-apart", &[], 60);
    let gh = gh(&harness.home.join("cli"), "gho_t");
    let (url, server) = serve_rounds(&[1, SEARCHES.len()], |request| {
        match searches_in(&request.body).as_slice() {
            [search] => ("200 OK".to_string(), alone(search).to_string()),
            _ => ("502 Bad Gateway".to_string(), "<html>".to_string()),
        }
    });

    let apart = harness.read_http(&gh, &url, NOW, true);

    assert_eq!(apart.status, GithubStatus::Ok, "{:?}", apart.hint);
    assert!(!apart.stale);
    assert_eq!(apart.data, whole.data);
    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 6);
    assert!(requests
        .iter()
        .all(|request| authorization(request) == "Bearer gho_t"));
}

#[test]
fn over_http_the_first_search_that_failed_in_search_order_speaks_for_the_read() {
    let harness = Harness::new("gh-split-http-order", &[], 60);
    let gh = gh(&harness.home.join("cli"), "gho_t");
    let (url, server) = serve_rounds(&[1, SEARCHES.len()], |request| {
        let (status_line, body) = match searches_in(&request.body).as_slice() {
            ["review"] => ("503 Service Unavailable", "<html>".to_string()),
            ["direct"] => ("429 Too Many Requests", "{}".to_string()),
            [search] => ("200 OK", alone(search).to_string()),
            _ => ("502 Bad Gateway", "<html>".to_string()),
        };
        (status_line.to_string(), body)
    });

    let dto = harness.read_http(&gh, &url, NOW, true);

    assert_eq!(dto.status, GithubStatus::Network);
    assert_eq!(
        dto.hint.as_deref(),
        Some("Could not reach GitHub (HTTP 503).")
    );
    assert_eq!(server.join().unwrap().len(), 6);
}

#[test]
fn a_search_answered_with_json_that_is_not_an_object_fails_the_read_as_unreadable() {
    for (index, body) in [json!([]), json!("busy"), json!(1)].into_iter().enumerate() {
        let harness = Harness::new(&format!("gh-split-part-not-object-{index}"), &[], 60);
        let github = whole_search_unanswered()
            .reply(alone("mine"))
            .reply(body)
            .reply(alone("direct"))
            .reply(alone("assigned"))
            .reply(alone("merged"));

        let dto = harness.read(&github, NOW, true);

        assert_eq!(dto.status, GithubStatus::Network, "{index}");
        assert_eq!(
            dto.hint.as_deref(),
            Some("GitHub sent an unreadable reply (reply has no data)."),
            "{index}"
        );
    }
}
