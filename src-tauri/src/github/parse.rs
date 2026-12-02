use std::collections::HashSet;

use serde_json::{json, Value};

use crate::dto::{
    CiState, GithubMergeQueueDto, GithubPrDto, GithubPrListDto, GithubPrsData, GithubRateLimitDto,
    MergeState, Mergeability, ReviewDecision, ReviewRequestKind,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ParsedPrs {
    pub(super) data: GithubPrsData,
    pub(super) warnings: Vec<String>,
}

fn messages(reply: &Value) -> Vec<String> {
    reply["errors"]
        .as_array()
        .map(|errors| {
            errors
                .iter()
                .filter_map(|error| error["message"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn no_data(messages: Vec<String>) -> String {
    messages
        .into_iter()
        .next()
        .unwrap_or_else(|| "reply has no data".to_string())
}

pub(super) fn join(replies: Vec<Value>) -> Result<Value, String> {
    let mut data = serde_json::Map::new();
    let mut errors = Vec::new();
    for mut reply in replies {
        let Some(Value::Object(part)) = reply.get_mut("data").map(Value::take) else {
            return Err(no_data(messages(&reply)));
        };
        data.extend(part);
        if let Some(Value::Array(found)) = reply.get_mut("errors").map(Value::take) {
            errors.extend(found);
        }
    }
    Ok(json!({ "data": data, "errors": errors }))
}

pub(super) fn parse(reply: &Value) -> Result<ParsedPrs, String> {
    let warnings = messages(reply);
    let data = &reply["data"];
    if !data.is_object() {
        return Err(no_data(warnings));
    }
    let direct: HashSet<String> = data["direct"]["nodes"]
        .as_array()
        .map(|nodes| {
            nodes
                .iter()
                .filter_map(|node| node["id"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let mut review_requested = list(&data["review"]);
    for item in &mut review_requested.items {
        item.review_request = Some(if direct.contains(&item.id) {
            ReviewRequestKind::Direct
        } else {
            ReviewRequestKind::Team
        });
    }
    Ok(ParsedPrs {
        data: GithubPrsData {
            viewer: data["viewer"]["login"].as_str().map(str::to_string),
            fetched_at: None,
            scope: Vec::new(),
            mine: list(&data["mine"]),
            review_requested,
            assigned: list(&data["assigned"]),
            merged: list(&data["merged"]),
            rate_limit: rate_limit(&data["rateLimit"]),
        },
        warnings,
    })
}

fn list(search: &Value) -> GithubPrListDto {
    let items: Vec<GithubPrDto> = search["nodes"]
        .as_array()
        .map(|nodes| nodes.iter().filter_map(pull_request).collect())
        .unwrap_or_default();
    GithubPrListDto {
        total: search["issueCount"].as_u64().unwrap_or(items.len() as u64),
        items,
    }
}

pub(super) fn pull_request(node: &Value) -> Option<GithubPrDto> {
    let text = |key: &str| node[key].as_str().map(str::to_string);
    let mut pr = GithubPrDto {
        id: text("id")?,
        number: node["number"].as_u64()?,
        title: text("title")?,
        url: text("url")?,
        repo: node["repository"]["nameWithOwner"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
        author: node["author"]["login"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
        is_draft: node["isDraft"].as_bool().unwrap_or(false),
        review_decision: review_decision(node["reviewDecision"].as_str()),
        ci: ci_state(node["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["state"].as_str()),
        head_ref: text("headRefName").unwrap_or_default(),
        head_ref_oid: text("headRefOid").filter(|oid| !oid.is_empty()),
        base_ref: text("baseRefName").unwrap_or_default(),
        updated_at: text("updatedAt").unwrap_or_default(),
        review_request: None,
        mergeable: mergeable(node["mergeable"].as_str()),
        merge_state: merge_state(node["mergeStateStatus"].as_str()),
        merge_queue: merge_queue(&node["mergeQueueEntry"]),
        auto_merge: node["autoMergeRequest"].is_object(),
        merge_kind: None,
        in_organization: node["repository"]["isInOrganization"].as_bool(),
        contributed: false,
    };
    pr.merge_kind = super::merge::classify(&pr);
    Some(pr)
}

fn mergeable(value: Option<&str>) -> Mergeability {
    match value {
        Some("MERGEABLE") => Mergeability::Mergeable,
        Some("CONFLICTING") => Mergeability::Conflicting,
        _ => Mergeability::Unknown,
    }
}

fn merge_state(value: Option<&str>) -> MergeState {
    match value {
        Some("CLEAN" | "HAS_HOOKS") => MergeState::Clean,
        Some("UNSTABLE") => MergeState::Unstable,
        Some("BLOCKED") => MergeState::Blocked,
        Some("BEHIND") => MergeState::Behind,
        Some("DIRTY") => MergeState::Dirty,
        Some("DRAFT") => MergeState::Draft,
        _ => MergeState::Unknown,
    }
}

fn merge_queue(value: &Value) -> Option<GithubMergeQueueDto> {
    value.is_object().then(|| GithubMergeQueueDto {
        position: value["position"].as_u64(),
    })
}

fn review_decision(value: Option<&str>) -> Option<ReviewDecision> {
    match value {
        Some("APPROVED") => Some(ReviewDecision::Approved),
        Some("CHANGES_REQUESTED") => Some(ReviewDecision::ChangesRequested),
        Some("REVIEW_REQUIRED") => Some(ReviewDecision::ReviewRequired),
        _ => None,
    }
}

fn ci_state(state: Option<&str>) -> CiState {
    match state {
        Some("SUCCESS") => CiState::Success,
        Some("FAILURE") => CiState::Failure,
        Some("ERROR") => CiState::Error,
        Some("PENDING" | "EXPECTED") => CiState::Pending,
        _ => CiState::None,
    }
}

pub(super) fn rate_limit(value: &Value) -> Option<GithubRateLimitDto> {
    Some(GithubRateLimitDto {
        remaining: value["remaining"].as_u64()?,
        reset_at: value["resetAt"].as_str()?.to_string(),
    })
}

#[cfg(test)]
mod tests;
