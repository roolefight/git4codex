use super::*;
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
    thread,
};

type Requests = Arc<Mutex<Vec<(String, Value)>>>;
fn server(
    provider: Provider,
    replies: Vec<(u16, Value)>,
) -> (Api, Requests, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = listener.local_addr().unwrap();
    let requests: Requests = Arc::default();
    let captured = requests.clone();
    let handle = thread::spawn(move || {
        for (status, response) in replies {
            let started = std::time::Instant::now();
            let mut stream = loop {
                if let Ok((stream, _)) = listener.accept() {
                    break stream;
                }
                assert!(
                    started.elapsed() < Duration::from_secs(8),
                    "Missing API request"
                );
                thread::sleep(Duration::from_millis(5));
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            reader.read_line(&mut first).unwrap();
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
            }
            let mut bytes = vec![0; length];
            reader.read_exact(&mut bytes).unwrap();
            captured.lock().unwrap().push((
                first.trim().into(),
                serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            ));
            let text = response.to_string();
            write!(stream, "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len()).unwrap();
        }
    });
    let api = Api {
        account: Account {
            username: String::new(),
            provider,
            api_url: format!("http://{address}"),
            project: "owner/repo".into(),
        },
        token: "test-secret".into(),
        agent: ureq::AgentBuilder::new()
            .try_proxy_from_env(false)
            .redirects(0)
            .timeout(Duration::from_secs(5))
            .build(),
    };
    (api, requests, handle)
}
fn pull_data(provider: Provider, sha: &str) -> Value {
    if provider == Provider::GitHub {
        json!({"number":7,"title":"Fix","head":{"sha":sha,"ref":"feature"},"base":{"ref":"main"},"state":"open"})
    } else {
        json!({"iid":7,"title":"Fix","sha":sha,"source_branch":"feature","target_branch":"main","state":"opened"})
    }
}

fn review_comment(path: &str, line: u32) -> ReviewComment {
    ReviewComment {
        path: path.into(),
        old_path: path.into(),
        line,
        old_line: None,
        body: "Please check".into(),
        base_sha: "base".into(),
        start_sha: "start".into(),
    }
}

#[test]
fn review_line_position_distinguishes_context_from_additions() {
    let patch = "@@ -3,3 +3,4 @@\n same\n-old\n+new\n+extra\n tail\n@@ -40 +45 @@\n-end\n+finish\n";
    assert_eq!(review_old_line(patch, 3).unwrap(), Some(3));
    assert_eq!(review_old_line(patch, 4).unwrap(), None);
    assert_eq!(review_old_line(patch, 5).unwrap(), None);
    assert_eq!(review_old_line(patch, 6).unwrap(), Some(5));
    assert_eq!(review_old_line(patch, 45).unwrap(), None);
    assert!(review_old_line(patch, 0).is_err());
    assert!(review_old_line(patch, 44).is_err());
}

#[test]
fn older_gitlab_publishes_only_its_own_draft_ids_and_preserves_approval_failure() {
    let data = pull_data(Provider::GitLab, "head");
    let (api, captured, handle) = server(
        Provider::GitLab,
        vec![
            (200, data.clone()),
            (200, json!([])),
            (200, json!({"version":"18.6.1-ee"})),
            (201, json!({"id":31})),
            (201, json!({"id":32})),
            (200, data.clone()),
            (204, Value::Null),
            (204, Value::Null),
            (201, json!({})),
            (403, json!({"message":"Approval denied"})),
        ],
    );
    let outcome = api
        .write(&HostingAction::ReviewBatch {
            pull: Pull::parse(&data, Provider::GitLab),
            body: "Reviewed".into(),
            verdict: "APPROVE".into(),
            comments: vec![review_comment("a.rs", 2), review_comment("b.rs", 8)],
        })
        .unwrap();
    assert!(outcome.warning.unwrap().contains("代码评论已发布"));
    handle.join().unwrap();
    let requests = captured.lock().unwrap();
    assert!(requests[6].0.contains("/draft_notes/31/publish "));
    assert!(requests[7].0.contains("/draft_notes/32/publish "));
    assert_eq!(requests[8].1, json!({"body":"Reviewed"}));
    assert!(
        !requests
            .iter()
            .any(|request| request.0.contains("bulk_publish"))
    );
}

#[test]
fn gitlab_request_changes_uses_graphql_without_publishing_drafts() {
    let data = pull_data(Provider::GitLab, "head");
    let (mut api, captured, handle) = server(
        Provider::GitLab,
        vec![
            (200, data.clone()),
            (201, json!({"id":99})),
            (
                200,
                json!({"data":{"mergeRequestRequestChanges":{"errors":[],"mergeRequest":{"id":"gid://gitlab/MergeRequest/7"}}}}),
            ),
        ],
    );
    api.account.api_url.push_str("/api/v4");
    assert!(
        api.write(&HostingAction::Review {
            pull: Pull::parse(&data, Provider::GitLab),
            body: "Fix this".into(),
            verdict: "REQUEST_CHANGES".into(),
        })
        .unwrap()
        .warning
        .is_none()
    );
    handle.join().unwrap();
    let requests = captured.lock().unwrap();
    assert_eq!(requests[1].1, json!({"body":"Fix this"}));
    assert!(requests[2].0.starts_with("POST /api/graphql "));
    assert_eq!(
        requests[2].1["variables"],
        json!({"path":"owner/repo","iid":"7"})
    );
    assert!(
        requests
            .iter()
            .all(|request| !request.0.contains("draft_notes"))
    );
}

#[test]
fn github_batch_review_sends_only_reviewed_lines_in_one_review() {
    let data = pull_data(Provider::GitHub, "head");
    let (api, captured, handle) = server(
        Provider::GitHub,
        vec![(200, data.clone()), (201, json!({"id":7}))],
    );
    api.write(&HostingAction::ReviewBatch {
        pull: Pull::parse(&data, Provider::GitHub),
        body: "Review summary".into(),
        verdict: "REQUEST_CHANGES".into(),
        comments: vec![review_comment("a.rs", 2), review_comment("b.rs", 8)],
    })
    .unwrap();
    handle.join().unwrap();
    let requests = captured.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(requests[1].0.ends_with("/pulls/7/reviews HTTP/1.1"));
    assert_eq!(requests[1].1["commit_id"], "head");
    assert_eq!(requests[1].1["event"], "REQUEST_CHANGES");
    assert_eq!(
        requests[1].1["comments"],
        json!([{"path":"a.rs","line":2,"side":"RIGHT","body":"Please check"},{"path":"b.rs","line":8,"side":"RIGHT","body":"Please check"}])
    );
}

#[test]
fn gitlab_batch_review_binds_draft_ids_and_approval_sha() {
    let data = pull_data(Provider::GitLab, "head");
    let (api, captured, handle) = server(
        Provider::GitLab,
        vec![
            (200, data.clone()),
            (200, json!([])),
            (200, json!({"version":"19.7.0-ee"})),
            (201, json!({"id":31})),
            (201, json!({"id":32})),
            (200, data.clone()),
            (204, Value::Null),
            (201, json!({})),
        ],
    );
    api.write(&HostingAction::ReviewBatch {
        pull: Pull::parse(&data, Provider::GitLab),
        body: "Reviewed".into(),
        verdict: "APPROVE".into(),
        comments: vec![review_comment("a.rs", 2), review_comment("b.rs", 8)],
    })
    .unwrap();
    handle.join().unwrap();
    let requests = captured.lock().unwrap();
    assert_eq!(requests[3].1["position"]["head_sha"], "head");
    assert_eq!(
        requests[6].1,
        json!({"ids":[31,32],"note":"Reviewed","reviewer_state":"reviewed"})
    );
    assert_eq!(requests[7].1, json!({"sha":"head"}));
}

#[test]
fn gitlab_batch_review_never_publishes_existing_or_stale_drafts() {
    let data = pull_data(Provider::GitLab, "head");
    let action = HostingAction::ReviewBatch {
        pull: Pull::parse(&data, Provider::GitLab),
        body: "Reviewed".into(),
        verdict: "COMMENT".into(),
        comments: vec![review_comment("a.rs", 2)],
    };
    let (api, captured, handle) = server(
        Provider::GitLab,
        vec![
            (200, data.clone()),
            (200, json!([{"id":12,"note":"unreviewed"}])),
        ],
    );
    assert!(api.write(&action).unwrap_err().contains("已存在"));
    handle.join().unwrap();
    assert_eq!(captured.lock().unwrap().len(), 2);
    let (api, captured, handle) = server(
        Provider::GitLab,
        vec![
            (200, data),
            (200, json!([])),
            (200, json!({"version":"19.7.0"})),
            (201, json!({"id":31})),
            (200, pull_data(Provider::GitLab, "changed")),
        ],
    );
    assert!(api.write(&action).unwrap_err().contains("尚未发布"));
    handle.join().unwrap();
    assert!(
        !captured
            .lock()
            .unwrap()
            .iter()
            .any(|request| request.0.contains("bulk_publish"))
    );
}
#[test]
fn github_review_binds_commit_and_sends_exact_verdict() {
    let data = pull_data(Provider::GitHub, "a");
    let (api, captured, server) = server(
        Provider::GitHub,
        vec![(200, data.clone()), (200, json!({"id":1}))],
    );
    api.write(&HostingAction::Review {
        pull: Pull::parse(&data, Provider::GitHub),
        body: "Please fix".into(),
        verdict: "REQUEST_CHANGES".into(),
    })
    .unwrap();
    server.join().unwrap();
    let requests = captured.lock().unwrap();
    assert!(
        requests[1]
            .0
            .starts_with("POST /repos/owner/repo/pulls/7/reviews ")
    );
    assert_eq!(
        requests[1].1,
        json!({"commit_id":"a","event":"REQUEST_CHANGES","body":"Please fix"})
    );
}
#[test]
fn stale_head_or_target_prevents_remote_write() {
    for change_target in [false, true] {
        let data = pull_data(Provider::GitHub, "a");
        let mut fresh = pull_data(Provider::GitHub, if change_target { "a" } else { "b" });
        if change_target {
            fresh["base"]["ref"] = json!("release");
        }
        let (api, captured, server) = server(Provider::GitHub, vec![(200, fresh)]);
        assert!(
            api.write(&HostingAction::Merge {
                pull: Pull::parse(&data, Provider::GitHub),
                method: "merge".into()
            })
            .unwrap_err()
            .contains("已变化")
        );
        server.join().unwrap();
        assert_eq!(captured.lock().unwrap().len(), 1);
    }
}
#[test]
fn failed_merge_is_not_reported_as_success() {
    let data = pull_data(Provider::GitHub, "a");
    let (api, captured, server) = server(
        Provider::GitHub,
        vec![
            (200, data.clone()),
            (200, json!({"merged":false,"message":"blocked"})),
        ],
    );
    assert!(
        api.write(&HostingAction::Merge {
            pull: Pull::parse(&data, Provider::GitHub),
            method: "squash".into()
        })
        .unwrap_err()
        .contains("blocked")
    );
    server.join().unwrap();
    assert_eq!(
        captured.lock().unwrap()[1].1,
        json!({"sha":"a","merge_method":"squash"})
    );
}
#[test]
fn gitlab_inline_review_uses_diff_refs_and_encoded_project() {
    let data = pull_data(Provider::GitLab, "head");
    let (mut api, captured, server) = server(
        Provider::GitLab,
        vec![(200, data.clone()), (201, json!({"id":"discussion"}))],
    );
    api.account.project = "group/sub/repo".into();
    api.write(&HostingAction::Inline {
        pull: Pull::parse(&data, Provider::GitLab),
        body: "comment".into(),
        path: "new.rs".into(),
        old_path: "old.rs".into(),
        line: 9,
        old_line: Some(6),
        base_sha: "base".into(),
        start_sha: "start".into(),
    })
    .unwrap();
    server.join().unwrap();
    let requests = captured.lock().unwrap();
    assert!(
        requests[1]
            .0
            .contains("/projects/group%2Fsub%2Frepo/merge_requests/7/discussions")
    );
    assert_eq!(
        requests[1].1["position"],
        json!({"position_type":"text","base_sha":"base","start_sha":"start","head_sha":"head","old_path":"old.rs","new_path":"new.rs","new_line":9,"old_line":6})
    );
}
#[test]
fn gitlab_merge_never_substitutes_rebase() {
    let data = pull_data(Provider::GitLab, "a");
    let (api, captured, server) = server(Provider::GitLab, vec![(200, data.clone())]);
    assert!(
        api.write(&HostingAction::Merge {
            pull: Pull::parse(&data, Provider::GitLab),
            method: "rebase".into()
        })
        .is_err()
    );
    server.join().unwrap();
    assert_eq!(captured.lock().unwrap().len(), 1);
}
#[test]
fn http_errors_redact_credentials_and_do_not_retry() {
    let (api, captured, server) = server(
        Provider::GitHub,
        vec![(403, json!({"message":"test-secret denied"}))],
    );
    let error = api.user().unwrap_err();
    assert!(error.contains("HTTP 403"));
    assert!(!error.contains("test-secret"));
    server.join().unwrap();
    assert_eq!(captured.lock().unwrap().len(), 1);
}
#[test]
fn account_rejects_embedded_credentials_and_path_injection() {
    for url in [
        "http://example.com",
        "https://token@example.com",
        "https://example.com?token=x",
    ] {
        assert!(
            Account {
                api_url: url.into(),
                ..Account::default()
            }
            .validate()
            .is_err()
        );
    }
    assert!(
        Account {
            project: "owner/../repo".into(),
            ..Account::default()
        }
        .project_path()
        .is_err()
    );
}

#[test]
fn github_detail_loads_threads_checks_and_comment_pages() {
    let comments: Vec<_> = (0..100)
        .map(|i| json!({"user":{"login":"reviewer"},"body":format!("comment {i}")}))
        .collect();
    let (api, captured, handle) = server(
        Provider::GitHub,
        vec![
            (200, pull_data(Provider::GitHub, "head")),
            (
                200,
                json!([{"filename":"src/main.rs","patch":"@@ -1 +1 @@\n-old\n+new"}]),
            ),
            (200, json!(comments)),
            (200, json!([{"user":{"login":"author"},"body":"last page"}])),
            (
                200,
                json!({"data":{"repository":{"pullRequest":{
                    "reviewDecision":"CHANGES_REQUESTED",
                    "commits":{"nodes":[{"commit":{"statusCheckRollup":{"state":"SUCCESS"}}}]},
                    "reviewThreads":{"nodes":[{"id":"thread-1","path":"src/main.rs","isResolved":false,"comments":{"nodes":[{"databaseId":12,"body":"fix this","author":{"login":"reviewer"}}],"pageInfo":{"hasNextPage":true}}}],"pageInfo":{"hasNextPage":false}}
                }}}}),
            ),
        ],
    );
    let detail = api.detail(7).unwrap();
    handle.join().unwrap();
    assert_eq!(detail.notes.len(), 101);
    assert_eq!(detail.threads[0].reply_id, 12);
    assert_eq!(detail.threads[0].body, "reviewer: fix this");
    assert_eq!(detail.checks, "SUCCESS");
    assert_eq!(detail.review_status, "CHANGES_REQUESTED");
    assert_eq!(detail.warnings.len(), 1);
    let requests = captured.lock().unwrap();
    assert!(requests[3].0.contains("page=2"));
    assert!(requests[4].0.starts_with("POST /graphql "));
    assert_eq!(
        requests[4].1["variables"],
        json!({"owner":"owner","name":"repo","number":7,"cursor":null})
    );
}

#[test]
fn gitlab_detail_preserves_diff_refs_and_resolvable_discussions() {
    let mut data = pull_data(Provider::GitLab, "head");
    data["diff_refs"] = json!({"base_sha":"base","start_sha":"start"});
    data["head_pipeline"] = json!({"status":"success"});
    data["detailed_merge_status"] = json!("discussions_not_resolved");
    let (api, _, handle) = server(
        Provider::GitLab,
        vec![
            (200, data),
            (
                200,
                json!([{"new_path":"new.rs","old_path":"old.rs","diff":"@@ -1 +1 @@\n-a\n+b"}]),
            ),
            (200, json!([])),
            (
                200,
                json!([{"id":"discussion","notes":[{"body":"check","author":{"username":"reviewer"},"position":{"new_path":"new.rs"},"resolvable":true,"resolved":false}]}]),
            ),
        ],
    );
    let detail = api.detail(7).unwrap();
    handle.join().unwrap();
    assert_eq!(detail.base_sha, "base");
    assert_eq!(detail.start_sha, "start");
    assert_eq!(detail.threads[0].id, "discussion");
    assert!(!detail.threads[0].resolved);
    assert_eq!(detail.checks, "success");
}

#[test]
fn thread_replies_and_resolution_use_provider_specific_endpoints() {
    for provider in [Provider::GitHub, Provider::GitLab] {
        let data = pull_data(provider, "head");
        let pull = Pull::parse(&data, provider);
        let (api, captured, handle) = server(
            provider,
            vec![
                (200, data.clone()),
                (201, json!({"id":21})),
                (200, data),
                (
                    200,
                    json!({"data":{"resolveReviewThread":{"thread":{"id":"thread-1","isResolved":true}}}}),
                ),
            ],
        );
        api.write(&HostingAction::ThreadReply {
            pull: pull.clone(),
            id: "thread-1".into(),
            reply_id: 12,
            body: "updated".into(),
        })
        .unwrap();
        api.write(&HostingAction::ResolveThread {
            pull,
            id: "thread-1".into(),
            resolved: true,
        })
        .unwrap();
        handle.join().unwrap();
        let requests = captured.lock().unwrap();
        assert_eq!(requests[1].1, json!({"body":"updated"}));
        if provider == Provider::GitHub {
            assert!(requests[1].0.contains("/pulls/7/comments/12/replies "));
            assert!(requests[3].0.starts_with("POST /graphql "));
            assert_eq!(requests[3].1["variables"], json!({"id":"thread-1"}));
        } else {
            assert!(
                requests[1]
                    .0
                    .contains("/merge_requests/7/discussions/thread-1/notes ")
            );
            assert!(requests[3].0.starts_with("PUT "));
            assert_eq!(requests[3].1, json!({"resolved":true}));
        }
    }
}

#[test]
fn enterprise_graphql_and_closed_list_keep_service_paths() {
    let (mut api, captured, handle) = server(
        Provider::GitHub,
        vec![(200, json!([])), (200, json!({"data":{}}))],
    );
    api.account.api_url.push_str("/api/v3");
    api.list(2, "closed").unwrap();
    api.graphql("query{viewer{login}}", json!({})).unwrap();
    handle.join().unwrap();
    let requests = captured.lock().unwrap();
    assert!(
        requests[0]
            .0
            .contains("/api/v3/repos/owner/repo/pulls?state=closed&per_page=50&page=2")
    );
    assert!(requests[1].0.starts_with("POST /api/graphql "));
}

#[test]
fn gitlab_request_changes_reports_state_errors_without_resending_comments() {
    let data = pull_data(Provider::GitLab, "head");
    let (api, captured, handle) = server(
        Provider::GitLab,
        vec![
            (200, data.clone()),
            (201, json!({"id":99})),
            (
                200,
                json!({"data":{"mergeRequestRequestChanges":{"errors":["Not allowed"],"mergeRequest":null}}}),
            ),
        ],
    );
    assert!(
        api.write(&HostingAction::Review {
            pull: Pull::parse(&data, Provider::GitLab),
            body: "Fix this".into(),
            verdict: "REQUEST_CHANGES".into(),
        })
        .unwrap()
        .warning
        .unwrap()
        .contains("Not allowed")
    );
    handle.join().unwrap();
    assert_eq!(captured.lock().unwrap().len(), 3);
}
