use serde_json::{json, Value};

pub(super) const GRAPHQL_URL: &str = "https://api.github.com/graphql";
pub(super) const EVENTS_URL: &str = "https://api.github.com/users";
pub(super) const PAGE_SIZE: u32 = 50;
pub(super) const RECENT_MERGES: u32 = 10;
pub(super) const EVENTS_PER_PAGE: usize = 100;

const VIEWER_AND_BUDGET: &str = "  viewer { login }\n  rateLimit { remaining resetAt }\n";
const PR_SPREAD: &str = "...pr";

pub(super) const PR_FRAGMENT: &str = "\
fragment pr on PullRequest {
  id number title url isDraft updatedAt headRefName headRefOid baseRefName reviewDecision
  mergeable mergeStateStatus mergeQueueEntry { position } autoMergeRequest { enabledAt }
  repository { nameWithOwner isInOrganization }
  author { login }
  commits(last: 1) { nodes { commit { statusCheckRollup { state } } } }
}";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Search {
    Mine,
    ReviewRequested,
    DirectReviewRequested,
    Assigned,
    Merged,
}

impl Search {
    const ALL: [Self; 5] = [
        Self::Mine,
        Self::ReviewRequested,
        Self::DirectReviewRequested,
        Self::Assigned,
        Self::Merged,
    ];

    fn is_scoped(self) -> bool {
        matches!(self, Self::Mine | Self::Merged)
    }

    fn alias(self) -> &'static str {
        match self {
            Self::Mine => "mine",
            Self::ReviewRequested => "review",
            Self::DirectReviewRequested => "direct",
            Self::Assigned => "assigned",
            Self::Merged => "merged",
        }
    }

    fn page(self) -> (&'static str, u32) {
        match self {
            Self::Merged => ("recent", RECENT_MERGES),
            _ => ("first", PAGE_SIZE),
        }
    }

    fn nodes(self) -> &'static str {
        match self {
            Self::DirectReviewRequested => "... on PullRequest { id }",
            _ => PR_SPREAD,
        }
    }
}

pub(super) fn search_query(search: Search, scopes: &[String]) -> String {
    let base = match search {
        Search::Mine => "is:pr is:open author:@me",
        Search::ReviewRequested => "is:pr is:open review-requested:@me",
        Search::DirectReviewRequested => "is:pr is:open user-review-requested:@me",
        Search::Assigned => "is:pr is:open assignee:@me",
        Search::Merged => "is:pr is:merged author:@me sort:updated-desc",
    };
    if !search.is_scoped() || scopes.is_empty() {
        return base.to_string();
    }
    let mut query = base.to_string();
    for scope in scopes {
        query.push(' ');
        query.push_str(scope);
    }
    query
}

pub(super) fn in_scope(repo: &str, scopes: &[String]) -> bool {
    let owner = repo.split_once('/').map_or(repo, |(owner, _)| owner);
    scopes.is_empty()
        || scopes.iter().any(|scope| match scope.split_once(':') {
            Some(("org" | "user", login)) => owner.eq_ignore_ascii_case(login),
            Some(("repo", name)) => repo.eq_ignore_ascii_case(name),
            _ => false,
        })
}

pub(super) fn request_body(scopes: &[String]) -> Value {
    body(&Search::ALL, scopes)
}

pub(super) fn split_bodies(scopes: &[String]) -> Vec<Value> {
    Search::ALL
        .iter()
        .map(|search| body(std::slice::from_ref(search), scopes))
        .collect()
}

fn body(searches: &[Search], scopes: &[String]) -> Value {
    let mut declared = Vec::new();
    let mut pages = Vec::new();
    let mut selections = String::new();
    let mut variables = serde_json::Map::new();
    for search in searches {
        let alias = search.alias();
        let (page, size) = search.page();
        declared.push(format!("${alias}: String!"));
        let page_declared = format!("${page}: Int!");
        if !pages.contains(&page_declared) {
            pages.push(page_declared);
        }
        selections.push_str(&format!(
            "  {alias}: search(type: ISSUE, query: ${alias}, first: ${page}) {{ issueCount nodes {{ {} }} }}\n",
            search.nodes()
        ));
        variables.insert(alias.to_string(), json!(search_query(*search, scopes)));
        variables.insert(page.to_string(), json!(size));
    }
    declared.append(&mut pages);
    let fragment = if searches.iter().any(|search| search.nodes() == PR_SPREAD) {
        PR_FRAGMENT
    } else {
        ""
    };
    json!({
        "query": format!("query({}) {{\n{VIEWER_AND_BUDGET}{selections}}}\n{fragment}", declared.join(", ")),
        "variables": variables,
    })
}

#[cfg(test)]
mod tests;
