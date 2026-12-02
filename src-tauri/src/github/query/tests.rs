use super::*;

#[test]
fn mine_is_scoped_and_the_other_searches_are_not() {
    let scopes = vec!["org:acme".to_string(), "repo:me/tool".to_string()];
    assert_eq!(
        search_query(Search::Mine, &scopes),
        "is:pr is:open author:@me org:acme repo:me/tool"
    );
    assert_eq!(search_query(Search::Mine, &[]), "is:pr is:open author:@me");
    assert_eq!(
        search_query(Search::ReviewRequested, &scopes),
        "is:pr is:open review-requested:@me"
    );
    assert_eq!(
        search_query(Search::DirectReviewRequested, &scopes),
        "is:pr is:open user-review-requested:@me"
    );
    assert_eq!(
        search_query(Search::Assigned, &scopes),
        "is:pr is:open assignee:@me"
    );
}

#[test]
fn merged_is_scoped_like_mine_and_reads_the_latest_first() {
    let scopes = vec!["org:acme".to_string()];
    assert_eq!(
        search_query(Search::Merged, &scopes),
        "is:pr is:merged author:@me sort:updated-desc org:acme"
    );
    assert_eq!(
        search_query(Search::Merged, &[]),
        "is:pr is:merged author:@me sort:updated-desc"
    );
}

#[test]
fn the_request_body_carries_the_document_and_every_search_string() {
    let body = request_body(&["org:acme".to_string()]);
    let document = body["query"].as_str().unwrap();
    for needle in [
        "viewer { login }",
        "rateLimit { remaining resetAt }",
        "statusCheckRollup { state }",
        "reviewDecision",
        "mergeable",
        "headRefOid",
        "mergeStateStatus",
        "mergeQueueEntry { position }",
        "autoMergeRequest { enabledAt }",
        "repository { nameWithOwner isInOrganization }",
        "$first",
    ] {
        assert!(document.contains(needle), "{needle}");
    }
    assert!(
        !document.contains("contexts("),
        "check details would multiply the query cost"
    );
    assert_eq!(body["variables"]["first"], PAGE_SIZE);
    assert_eq!(
        body["variables"]["mine"],
        "is:pr is:open author:@me org:acme"
    );
    assert_eq!(
        body["variables"]["review"],
        "is:pr is:open review-requested:@me"
    );
    assert_eq!(
        body["variables"]["direct"],
        "is:pr is:open user-review-requested:@me"
    );
    assert_eq!(body["variables"]["assigned"], "is:pr is:open assignee:@me");
    assert_eq!(
        body["variables"]["merged"],
        "is:pr is:merged author:@me sort:updated-desc org:acme"
    );
    assert_eq!(body["variables"]["recent"], RECENT_MERGES);
    assert!(document.contains("merged: search("));
    let variables = body["variables"].as_object().unwrap();
    assert_eq!(variables.len(), 7);
    for name in variables.keys() {
        assert_eq!(
            document.matches(&format!("${name}:")).count(),
            1,
            "the whole request declares ${name} once"
        );
    }
}

#[test]
fn a_repository_is_in_scope_when_any_scope_names_its_owner_or_itself() {
    let repo = "Acme/App";
    assert!(in_scope(repo, &[]));
    assert!(in_scope(repo, &["org:acme".into()]));
    assert!(in_scope(repo, &["user:ACME".into()]));
    assert!(in_scope(repo, &["repo:acme/app".into()]));
    assert!(in_scope(
        repo,
        &["org:other".into(), "repo:acme/app".into()]
    ));
    assert!(!in_scope(repo, &["repo:acme/application".into()]));
    assert!(!in_scope(repo, &["org:acm".into()]));
    assert!(!in_scope(repo, &["org:other".into()]));
}

#[test]
fn each_search_can_be_asked_alone_carrying_only_what_it_uses() {
    let scopes = vec!["org:acme".to_string()];
    let whole = request_body(&scopes);
    let whole_document = whole["query"].as_str().unwrap();
    let parts = split_bodies(&scopes);
    assert_eq!(parts.len(), 5);

    let mut sent = serde_json::Map::new();
    for (part, alias) in parts
        .iter()
        .zip(["mine", "review", "direct", "assigned", "merged"])
    {
        let document = part["query"].as_str().unwrap();
        assert!(document.contains("viewer { login }"), "{alias}");
        assert!(
            document.contains("rateLimit { remaining resetAt }"),
            "{alias}"
        );
        let selection = whole_document
            .lines()
            .find(|line| line.trim_start().starts_with(&format!("{alias}: search(")))
            .unwrap();
        assert!(document.contains(selection), "{alias}: {document}");
        assert_eq!(document.matches(": search(").count(), 1, "{alias}");

        let variables = part["variables"].as_object().unwrap();
        assert_eq!(variables.len(), 2, "{alias}");
        for name in variables.keys() {
            assert_eq!(
                document.matches(&format!("${name}")).count(),
                2,
                "{alias} declares ${name} once and uses it once"
            );
        }
        assert_eq!(document.matches('$').count(), 4, "{alias}");
        assert_eq!(
            document.contains("fragment pr on PullRequest"),
            document.contains("...pr"),
            "{alias} carries the fragment only when it spreads it"
        );
        sent.extend(variables.clone());
    }
    assert_eq!(Value::Object(sent), whole["variables"]);
    assert!(!parts[2]["query"].as_str().unwrap().contains("...pr"));
    assert!(parts[4]["query"].as_str().unwrap().contains("...pr"));
}
