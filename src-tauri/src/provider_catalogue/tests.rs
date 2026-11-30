use super::*;
use serde::de::{value::Error, DeserializeOwned, IntoDeserializer};

fn declared_variants<T: DeserializeOwned>() -> Vec<T> {
    (0u32..)
        .map_while(|index| T::deserialize(IntoDeserializer::<Error>::into_deserializer(index)).ok())
        .collect()
}

#[test]
fn the_catalogue_holds_one_row_per_provider_in_tab_order() {
    let rows: Vec<(AgentId, ProviderFacts)> = AgentId::ALL
        .into_iter()
        .map(|id| (id, id.facts()))
        .collect();
    assert_eq!(
        rows,
        [
            (
                AgentId::Claude,
                ProviderFacts {
                    key: "claude",
                    display_name: "Claude",
                    binary: "claude",
                    binary_aliases: &[],
                    limits: Some(LimitsFacts {
                        client: "Claude Code",
                        vendor: "Anthropic",
                        on_load: &[OnLoad::DropResetCredits, OnLoad::MarkFirstMessageSessions],
                        desktop_app: Some(DesktopApp::Claude),
                        ..LimitsFacts::NONE
                    }),
                    usage: Some(UsageProvider::Claude),
                    saved_accounts: true,
                },
            ),
            (
                AgentId::Codex,
                ProviderFacts {
                    key: "codex",
                    display_name: "Codex",
                    binary: "codex",
                    binary_aliases: &[],
                    limits: Some(LimitsFacts {
                        client: "Codex CLI",
                        vendor: "OpenAI",
                        on_load: &[OnLoad::DropHiddenWindows],
                        credits_spent: Some(CreditsSpent::Codex),
                        session_rollouts: Some(SessionRollouts::Codex),
                        banked_resets: Some(BankedResets::Codex),
                        subscription_term: Some(SubscriptionTerm::Codex),
                        paid_reset_offer: Some(PaidResetOffer::Codex),
                        ..LimitsFacts::NONE
                    }),
                    usage: Some(UsageProvider::Codex),
                    saved_accounts: true,
                },
            ),
            (
                AgentId::Antigravity,
                ProviderFacts {
                    key: "antigravity",
                    display_name: "Antigravity",
                    binary: "agy",
                    binary_aliases: &[],
                    limits: Some(LimitsFacts {
                        client: "Antigravity CLI",
                        vendor: "Google",
                        on_load: &[OnLoad::MarkFirstMessageSessions],
                        ..LimitsFacts::NONE
                    }),
                    usage: Some(UsageProvider::Antigravity),
                    saved_accounts: false,
                },
            ),
            (
                AgentId::Cursor,
                ProviderFacts {
                    key: "cursor",
                    display_name: "Cursor",
                    binary: "agent",
                    binary_aliases: &["cursor-agent"],
                    limits: None,
                    usage: None,
                    saved_accounts: false,
                },
            ),
            (
                AgentId::Muse,
                ProviderFacts {
                    key: "muse",
                    display_name: "Muse",
                    binary: "muse",
                    binary_aliases: &[],
                    limits: Some(LimitsFacts {
                        client: "Muse Code",
                        vendor: "Meta",
                        inherits_legacy_reading: true,
                        on_load: &[OnLoad::MarkFirstMessageSessions],
                        ..LimitsFacts::NONE
                    }),
                    usage: Some(UsageProvider::Muse),
                    saved_accounts: true,
                },
            ),
        ]
    );
}

#[test]
fn every_declared_provider_is_in_the_catalogue_once() {
    let declared: Vec<AgentId> = declared_variants();
    assert_eq!(declared.len(), AgentId::ALL.len(), "{declared:?}");
    for id in declared {
        assert_eq!(
            AgentId::ALL.iter().filter(|listed| **listed == id).count(),
            1,
            "{id:?}"
        );
    }
}

#[test]
fn a_key_is_the_name_settings_and_the_app_write_and_reads_back_as_its_provider() {
    for id in AgentId::ALL {
        assert_eq!(
            serde_json::to_value(id).unwrap(),
            serde_json::json!(id.key())
        );
        assert_eq!(AgentId::from_key(id.key()), Some(id));
    }
    for unknown in ["gemini", "Claude", "", "claude "] {
        assert_eq!(AgentId::from_key(unknown), None, "{unknown:?}");
    }
}

#[test]
fn cursor_uses_agent_as_its_command_and_keeps_the_legacy_alias() {
    assert_eq!(AgentId::Cursor.binary_name(), "agent");
    assert_eq!(AgentId::from_binary("agent"), Some(AgentId::Cursor));
    assert_eq!(AgentId::from_binary("cursor-agent"), Some(AgentId::Cursor));
    assert_eq!(
        AgentId::from_binary("cursor-agent.cmd"),
        Some(AgentId::Cursor)
    );
    assert_eq!(
        AgentId::from_binary("cursor"),
        None,
        "the editor launcher is not the CLI"
    );
}

#[test]
fn every_provider_binary_finds_its_provider_whatever_its_folder_case_or_extension() {
    for (binary, agent) in [
        ("claude", AgentId::Claude),
        ("codex", AgentId::Codex),
        ("agy", AgentId::Antigravity),
        ("agent", AgentId::Cursor),
        ("cursor-agent", AgentId::Cursor),
        ("muse", AgentId::Muse),
        ("/opt/acme/bin/Codex", AgentId::Codex),
        ("CLAUDE.exe", AgentId::Claude),
        ("agy.cmd", AgentId::Antigravity),
        ("muse.cmd", AgentId::Muse),
    ] {
        assert_eq!(AgentId::from_binary(binary), Some(agent), "{binary}");
    }
    for unknown in ["gemini", "", "claude-code", "/opt/acme/bin/"] {
        assert_eq!(AgentId::from_binary(unknown), None, "{unknown}");
    }
}

#[test]
fn every_provider_binary_and_alias_finds_its_own_provider() {
    for id in AgentId::ALL {
        let facts = id.facts();
        for name in std::iter::once(facts.binary).chain(facts.binary_aliases.iter().copied()) {
            assert_eq!(AgentId::from_binary(name), Some(id), "{name}");
        }
    }
}

#[test]
fn the_rail_leads_with_the_providers_that_have_limits_to_draw() {
    assert_eq!(
        RAIL_ORDER,
        [
            AgentId::Claude,
            AgentId::Codex,
            AgentId::Muse,
            AgentId::Antigravity,
            AgentId::Cursor,
        ]
    );
}

#[test]
fn a_rail_order_counts_only_when_it_names_every_provider() {
    assert!(lists_every_provider(&RAIL_ORDER));
    assert!(lists_every_provider(&AgentId::ALL));
    assert!(!lists_every_provider(&[
        AgentId::Claude,
        AgentId::Claude,
        AgentId::Muse,
        AgentId::Antigravity,
        AgentId::Cursor,
    ]));
    assert!(!lists_every_provider(&[
        AgentId::Codex,
        AgentId::Codex,
        AgentId::Muse,
        AgentId::Antigravity,
        AgentId::Claude,
    ]));
}

#[test]
fn each_fact_list_holds_exactly_the_providers_with_that_fact_in_tab_order() {
    let with = |fact: fn(&ProviderFacts) -> bool| -> Vec<AgentId> {
        AgentId::ALL
            .into_iter()
            .filter(|id| fact(&id.facts()))
            .collect()
    };
    assert_eq!(WITH_LIMITS.to_vec(), with(|facts| facts.limits.is_some()));
    assert_eq!(
        WITH_BANKED_RESETS.to_vec(),
        with(|facts| facts
            .limits
            .is_some_and(|limits| limits.banked_resets.is_some()))
    );
    assert_eq!(
        WITH_SAVED_ACCOUNTS.to_vec(),
        with(|facts| facts.saved_accounts)
    );
}

#[test]
fn a_provider_without_limits_has_no_limits_fact_and_one_with_them_its_own_row() {
    for id in AgentId::ALL {
        match id.facts().limits {
            Some(facts) => assert_eq!(id.limits_facts(), facts, "{id:?}"),
            None => assert_eq!(id.limits_facts(), LimitsFacts::NONE, "{id:?}"),
        }
    }
    assert_eq!(
        LimitsFacts::NONE,
        LimitsFacts {
            client: "",
            vendor: "",
            inherits_legacy_reading: false,
            on_load: &[],
            credits_spent: None,
            session_rollouts: None,
            banked_resets: None,
            subscription_term: None,
            paid_reset_offer: None,
            desktop_app: None,
        }
    );
}

#[test]
fn a_named_row_names_its_client_and_vendor_and_holds_no_other_fact() {
    assert_eq!(
        LimitsFacts::named("Acme CLI", "Acme"),
        LimitsFacts {
            client: "Acme CLI",
            vendor: "Acme",
            ..LimitsFacts::NONE
        }
    );
    for id in WITH_LIMITS {
        let facts = id.limits_facts();
        assert!(
            !facts.client.is_empty() && !facts.vendor.is_empty(),
            "{id:?}"
        );
    }
    assert!(every_limits_row_is_named());
}

#[test]
fn one_provider_banks_resets_and_its_alert_spend_and_reread_follow_it() {
    assert_eq!(WITH_BANKED_RESETS, [BANKED_RESETS_PROVIDER]);
    assert_eq!(
        BANKED_RESETS_PROVIDER.limits_facts().banked_resets,
        Some(BankedResets::Codex)
    );
}

#[test]
fn a_provider_usage_reads_is_the_one_its_transcripts_and_folded_rows_name() {
    for id in AgentId::ALL {
        match id.facts().usage {
            Some(usage) => {
                assert_eq!(usage.agent(), id);
                assert_eq!(usage.as_str(), id.key());
                assert_eq!(
                    serde_json::to_value(usage).unwrap(),
                    serde_json::json!(id.key())
                );
                assert_eq!(UsageProvider::from_key(id.key()), Some(usage));
            }
            None => assert_eq!(UsageProvider::from_key(id.key()), None, "{id:?}"),
        }
    }
    let declared: Vec<UsageProvider> = declared_variants();
    assert_eq!(
        declared,
        UsageProvider::all().collect::<Vec<_>>(),
        "Usage lists its providers in tab order, the order they are declared and sort in"
    );
    for usage in declared {
        assert_eq!(usage.agent().facts().usage, Some(usage), "{usage:?}");
    }
    assert_eq!(UsageProvider::from_key("gemini"), None);
}

#[test]
fn each_card_feature_is_written_as_the_key_of_the_implementation_it_names() {
    for value in [
        serde_json::to_value(SubscriptionTerm::Codex).unwrap(),
        serde_json::to_value(BankedResets::Codex).unwrap(),
        serde_json::to_value(PaidResetOffer::Codex).unwrap(),
    ] {
        assert_eq!(value, serde_json::json!(AgentId::Codex.key()));
    }
}

#[test]
fn the_catalogue_the_ui_derives_its_providers_from_is_the_one_rust_keeps() {
    let keys = |ids: &[AgentId]| ids.iter().map(|id| id.key()).collect::<Vec<_>>();
    let keyed = |ids: &[AgentId]| {
        ids.iter()
            .map(|id| (id.key().to_string(), serde_json::Value::Bool(true)))
            .collect::<serde_json::Map<_, _>>()
    };
    let providers: serde_json::Map<String, serde_json::Value> = AgentId::ALL
        .into_iter()
        .map(|id| {
            let facts = id.facts();
            (
                facts.key.to_string(),
                serde_json::json!({
                    "displayName": facts.display_name,
                    "binary": facts.binary,
                    "binaryAliases": facts.binary_aliases,
                    "limitsReader": facts.limits.is_some(),
                    "limitsClient": facts.limits.map(|limits| limits.client),
                    "usage": facts.usage,
                    "savedAccounts": facts.saved_accounts,
                }),
            )
        })
        .collect();
    assert_eq!(
        providers.len(),
        AgentId::ALL.len(),
        "two providers sharing a key would be one provider to the UI"
    );
    let limits_features: serde_json::Map<String, serde_json::Value> = WITH_LIMITS
        .into_iter()
        .map(|id| {
            let facts = id.limits_facts();
            (
                id.key().to_string(),
                serde_json::json!({
                    "subscriptionTerm": facts.subscription_term,
                    "bankedResets": facts.banked_resets,
                    "paidResetOffer": facts.paid_reset_offer,
                }),
            )
        })
        .collect();
    let written = serde_json::json!({
        "tabOrder": keys(&AgentId::ALL),
        "railOrder": keys(&RAIL_ORDER),
        "notchDefault": keys(&crate::side_notch::model::NotchSettings::default().providers),
        "withLimits": keyed(&WITH_LIMITS),
        "withSavedAccounts": keyed(&WITH_SAVED_ACCOUNTS),
        "limitsFeatures": limits_features,
        "providers": providers,
    });
    assert_eq!(
        written,
        serde_json::from_str::<serde_json::Value>(include_str!("fixtures/providers.json")).unwrap(),
        "src-tauri/src/provider_catalogue/fixtures/providers.json must read:\n{}",
        serde_json::to_string_pretty(&written).unwrap()
    );
}
