//! Direct GitHub / GitLab REST integration. Tokens never enter repository files.
use crate::git::Result;
use crate::i18n::{tf, tr};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{io::Read, time::Duration};
#[cfg(test)]
#[path = "hosting_tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub enum Provider {
    #[default]
    GitHub,
    GitLab,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Account {
    #[serde(default)]
    pub username: String,
    pub provider: Provider,
    pub api_url: String,
    pub project: String,
}
impl Default for Account {
    fn default() -> Self {
        Self {
            username: String::new(),
            provider: Provider::GitHub,
            api_url: "https://api.github.com".into(),
            project: String::new(),
        }
    }
}
impl Account {
    fn validate(&self) -> Result<url::Url> {
        let url = url::Url::parse(&self.api_url).map_err(|_| tr("API 地址无效。"))?;
        let secure = url.scheme() == "https"
            || cfg!(test) && url.scheme() == "http" && url.host_str() == Some("127.0.0.1");
        if !secure
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(tr("请使用不含凭据、查询参数的 HTTPS API 地址。").into());
        }
        Ok(url)
    }
    fn key(&self) -> Result<String> {
        Ok(format!(
            "GitWorkbench:{:?}:{}:{}",
            self.provider,
            self.validate()?.as_str().trim_end_matches('/'),
            self.username
        ))
    }
    fn project_path(&self) -> Result<String> {
        let parts: Vec<_> = self.project.split('/').collect();
        if parts.len() < 2
            || parts
                .iter()
                .any(|s| s.is_empty() || *s == "." || *s == "..")
        {
            return Err(tr("仓库格式应为 owner/repo 或 group/project。").into());
        }
        Ok(match self.provider {
            Provider::GitHub if parts.len() == 2 => {
                format!("/repos/{}/{}", encode(parts[0]), encode(parts[1]))
            }
            Provider::GitHub => return Err(tr("GitHub 仓库格式应为 owner/repo。").into()),
            Provider::GitLab => format!("/projects/{}", encode(&self.project)),
        })
    }
}
fn encode(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

#[cfg(windows)]
pub fn save_token(account: &Account, token: &str) -> Result<()> {
    use windows_sys::Win32::Security::Credentials::*;
    if token.trim().is_empty() || token.len() > 2500 {
        return Err(tr("访问令牌为空或过长。").into());
    }
    let mut name: Vec<u16> = account.key()?.encode_utf16().chain(Some(0)).collect();
    let mut user: Vec<u16> = "Git Workbench".encode_utf16().chain(Some(0)).collect();
    let mut bytes = token.as_bytes().to_vec();
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: name.as_mut_ptr(),
        UserName: user.as_mut_ptr(),
        CredentialBlobSize: bytes.len() as u32,
        CredentialBlob: bytes.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    // Buffers remain alive for the synchronous Win32 call. Windows encrypts the credential for this user.
    let saved = unsafe { CredWriteW(&credential, 0) };
    bytes.fill(0);
    if saved == 0 {
        Err(tf(
            "Windows 凭据保存失败：{0}",
            &[("0", format!("{}", std::io::Error::last_os_error()))],
        ))
    } else {
        Ok(())
    }
}
#[cfg(windows)]
pub fn forget_token(account: &Account) -> Result<()> {
    use windows_sys::Win32::Security::Credentials::*;
    let name: Vec<u16> = account.key()?.encode_utf16().chain(Some(0)).collect();
    if unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(())
}
#[cfg(windows)]
fn load_token(account: &Account) -> Result<String> {
    use windows_sys::Win32::Security::Credentials::*;
    let name: Vec<u16> = account.key()?.encode_utf16().chain(Some(0)).collect();
    let mut credential = std::ptr::null_mut();
    if unsafe { CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut credential) } == 0 {
        return Err(tr("请先在 Accounts 中保存该服务的访问令牌。").into());
    }
    // CredRead allocates this buffer; copy before freeing with the matching Win32 allocator.
    let token = unsafe {
        let bytes = std::slice::from_raw_parts(
            (*credential).CredentialBlob,
            (*credential).CredentialBlobSize as usize,
        );
        let result = String::from_utf8(bytes.to_vec()).map_err(|_| tr("凭据格式无效。").to_owned());
        CredFree(credential.cast());
        result
    };
    token
}
#[cfg(not(windows))]
pub fn save_token(_: &Account, _: &str) -> Result<()> {
    Err(tr("当前凭据存储仅支持 Windows。").into())
}
#[cfg(not(windows))]
pub fn forget_token(_: &Account) -> Result<()> {
    Err(tr("当前凭据存储仅支持 Windows。").into())
}
#[cfg(not(windows))]
fn load_token(_: &Account) -> Result<String> {
    Err(tr("当前凭据存储仅支持 Windows。").into())
}

pub struct Api {
    account: Account,
    token: String,
    agent: ureq::Agent,
}
#[cfg(windows)]
fn system_proxy() -> Option<String> {
    if std::env::var_os("HTTPS_PROXY").is_some() || std::env::var_os("https_proxy").is_some() {
        return None;
    }
    use windows_sys::Win32::{Foundation::GlobalFree, Networking::WinHttp::*};
    let mut config = WINHTTP_CURRENT_USER_IE_PROXY_CONFIG::default();
    // WinHTTP allocates these three strings with GlobalAlloc; free all after copying.
    unsafe {
        if WinHttpGetIEProxyConfigForCurrentUser(&mut config) == 0 {
            return None;
        }
        let proxy = if config.lpszProxy.is_null() {
            None
        } else {
            let length = (0..32768)
                .position(|i| *config.lpszProxy.add(i) == 0)
                .unwrap_or(0);
            Some(String::from_utf16_lossy(std::slice::from_raw_parts(
                config.lpszProxy,
                length,
            )))
        };
        for value in [
            config.lpszProxy,
            config.lpszProxyBypass,
            config.lpszAutoConfigUrl,
        ] {
            if !value.is_null() {
                GlobalFree(value.cast());
            }
        }
        proxy.and_then(|value| {
            let selected = value
                .split(';')
                .find_map(|s| s.trim().strip_prefix("https="))
                .or_else(|| (!value.contains('=')).then_some(value.trim()))?;
            (!selected.is_empty()).then(|| {
                if selected.contains("://") {
                    selected.into()
                } else {
                    format!("http://{selected}")
                }
            })
        })
    }
}
impl Api {
    pub fn authenticate(account: Account, token: String) -> Result<Account> {
        account.validate()?;
        let mut api = Self {
            account,
            token,
            agent: Self::agent()?,
        };
        let user = api.user()?;
        if user.is_empty() {
            return Err(tr("服务未返回有效账号名称。").into());
        }
        api.account.username = user;
        save_token(&api.account, &api.token)?;
        Ok(api.account)
    }
    fn agent() -> Result<ureq::Agent> {
        let builder = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(40))
            .redirects(0)
            .try_proxy_from_env(true)
            .user_agent("Git-Workbench/0.8.0");
        #[cfg(windows)]
        let builder = if let Some(proxy) = system_proxy() {
            builder.proxy(ureq::Proxy::new(proxy).map_err(|_| tr("系统代理地址无效。"))?)
        } else {
            builder
        };
        Ok(builder.build())
    }
    pub fn new(account: Account) -> Result<Self> {
        account.validate()?;
        let token = load_token(&account)?;
        Ok(Self {
            account,
            token,
            agent: Self::agent()?,
        })
    }
    fn request(&self, method: &str, endpoint: &str, body: Option<Value>) -> Result<Value> {
        self.account.validate()?;
        if !endpoint.starts_with('/') || endpoint.starts_with("//") {
            return Err(tr("API 路径无效。").into());
        }
        let url = format!("{}{}", self.account.api_url.trim_end_matches('/'), endpoint);
        let request = self
            .agent
            .request(method, &url)
            .set("Accept", "application/json");
        let request = match self.account.provider {
            Provider::GitHub => request
                .set("Authorization", &format!("Bearer {}", self.token))
                .set("X-GitHub-Api-Version", "2022-11-28"),
            Provider::GitLab => request.set("PRIVATE-TOKEN", &self.token),
        };
        let response = match body {
            Some(body) => request.send_json(body),
            None => request.call(),
        };
        let response = match response {
            Ok(response) => response,
            Err(ureq::Error::Status(status, response)) => {
                let mut message = String::new();
                let _ = response
                    .into_reader()
                    .take(4096)
                    .read_to_string(&mut message);
                return Err(tf(
                    "服务返回 HTTP {status}：{0}",
                    &[
                        ("status", format!("{}", status)),
                        (
                            "0",
                            format!("{}", message.replace(&self.token, "[redacted]")),
                        ),
                    ],
                ));
            }
            Err(_) => {
                return Err(tr(
                    "无法连接托管服务，请检查网络、代理与 API 地址。未自动重试写入操作。",
                )
                .into());
            }
        };
        let mut bytes = Vec::new();
        response
            .into_reader()
            .take(8 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() > 8 * 1024 * 1024 {
            return Err(tr("响应超过 8 MiB，请缩小查询范围。").into());
        }
        if bytes.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&bytes).map_err(|_| tr("服务返回的内容不是有效 JSON。").into())
    }
    pub fn user(&self) -> Result<String> {
        let value = self.request("GET", "/user", None)?;
        Ok(string(
            &value,
            if self.account.provider == Provider::GitHub {
                "login"
            } else {
                "username"
            },
        ))
    }
    fn pulls_path(&self) -> Result<String> {
        Ok(format!(
            "{}/{}",
            self.account.project_path()?,
            if self.account.provider == Provider::GitHub {
                "pulls"
            } else {
                "merge_requests"
            }
        ))
    }
    fn graphql(&self, query: &str, variables: Value) -> Result<Value> {
        let mut account = self.account.clone();
        account.api_url = account
            .api_url
            .trim_end_matches('/')
            .trim_end_matches(if account.provider == Provider::GitLab {
                "/v4"
            } else {
                "/v3"
            })
            .into();
        let api = Self {
            account,
            token: self.token.clone(),
            agent: self.agent.clone(),
        };
        let result = api.request(
            "POST",
            "/graphql",
            Some(json!({"query":query,"variables":variables})),
        )?;
        if result["errors"].as_array().is_some_and(|a| !a.is_empty()) {
            return Err(tf(
                "评审接口错误：{0}",
                &[(
                    "0",
                    format!(
                        "{}",
                        result["errors"]
                            .to_string()
                            .replace(&self.token, "[redacted]")
                    ),
                )],
            ));
        }
        Ok(result["data"].clone())
    }
    pub fn list(&self, page: usize, filter: &str) -> Result<Vec<Pull>> {
        let state = match (filter, self.account.provider) {
            ("open", Provider::GitLab) => "opened",
            ("open" | "closed" | "all", _) => filter,
            _ => return Err(tr("PR 状态筛选无效。").into()),
        };
        let value = self.request(
            "GET",
            &format!(
                "{}?state={state}&per_page=50&page={}",
                self.pulls_path()?,
                page.max(1)
            ),
            None,
        )?;
        Ok(value
            .as_array()
            .ok_or(tr("列表响应格式无效。"))?
            .iter()
            .map(|v| Pull::parse(v, self.account.provider))
            .collect())
    }
    pub fn detail(&self, number: u64) -> Result<PullDetail> {
        let endpoint = format!("{}/{number}", self.pulls_path()?);
        let data = self.request("GET", &endpoint, None)?;
        let pull = Pull::parse(&data, self.account.provider);
        let mut files = Vec::new();
        for page in 1..=20 {
            let path = format!(
                "{endpoint}/{}?per_page=100&page={page}",
                if self.account.provider == Provider::GitHub {
                    "files"
                } else {
                    "diffs"
                }
            );
            let response = self.request("GET", &path, None)?;
            let entries = response.as_array().ok_or(tr("Diff 文件列表格式无效。"))?;
            files.extend(entries.iter().map(|v| PullFile {
                path: string(
                    v,
                    if self.account.provider == Provider::GitHub {
                        "filename"
                    } else {
                        "new_path"
                    },
                ),
                old_path: string(
                    v,
                    if self.account.provider == Provider::GitHub {
                        "previous_filename"
                    } else {
                        "old_path"
                    },
                ),
                patch: string(
                    v,
                    if self.account.provider == Provider::GitHub {
                        "patch"
                    } else {
                        "diff"
                    },
                ),
            }));
            if files.iter().map(|f| f.patch.len()).sum::<usize>() > 8 * 1024 * 1024 {
                return Err(tr("该 PR 的文本差异超过 8 MiB，请 Checkout 后按文件审阅。").into());
            }
            if entries.len() < 100 {
                break;
            }
            if page == 20 {
                return Err(tr("PR 超过 2000 个文件，请拆分后再审阅。").into());
            }
        }
        let mut warnings = Vec::new();
        let mut notes = Vec::new();
        let mut discussion_bytes = 0;
        for page in 1..=20 {
            let path = if self.account.provider == Provider::GitHub {
                format!(
                    "{}/issues/{number}/comments?per_page=100&page={page}",
                    self.account.project_path()?
                )
            } else {
                format!("{endpoint}/notes?per_page=100&sort=asc&page={page}")
            };
            let comments = self.request("GET", &path, None)?;
            let items = comments.as_array().ok_or(tr("评论列表格式无效。"))?;
            for v in items {
                let body = format!(
                    "{}: {}",
                    v.get("user")
                        .or_else(|| v.get("author"))
                        .and_then(|u| u.get("login").or_else(|| u.get("username")))
                        .and_then(Value::as_str)
                        .unwrap_or(""),
                    string(v, "body")
                );
                discussion_bytes += body.len();
                if discussion_bytes > 8 * 1024 * 1024 {
                    return Err(tr("评审讨论超过 8 MiB，请在托管平台按讨论查看。").into());
                }
                notes.push(body);
            }
            if items.len() < 100 {
                break;
            }
            if page == 20 {
                warnings.push(tr("评论仅加载前 2000 条。").into());
            }
        }
        let mut threads = Vec::new();
        let mut review_status = string(&data, "detailed_merge_status");
        let mut checks = string(&data["head_pipeline"], "status");
        if self.account.provider == Provider::GitHub {
            let (owner, name) = self
                .account
                .project
                .split_once('/')
                .ok_or(tr("仓库格式无效"))?;
            let mut cursor = Value::Null;
            loop {
                let result = self.graphql("query($owner:String!,$name:String!,$number:Int!,$cursor:String){repository(owner:$owner,name:$name){pullRequest(number:$number){reviewDecision commits(last:1){nodes{commit{statusCheckRollup{state}}}} reviewThreads(first:100,after:$cursor){nodes{id isResolved path comments(first:100){nodes{databaseId body author{login}} pageInfo{hasNextPage}}} pageInfo{hasNextPage endCursor}}}}}", json!({"owner":owner,"name":name,"number":number,"cursor":cursor}))?;
                let request = &result["repository"]["pullRequest"];
                review_status = string(request, "reviewDecision");
                checks = string(
                    &request["commits"]["nodes"][0]["commit"]["statusCheckRollup"],
                    "state",
                );
                let connection = &result["repository"]["pullRequest"]["reviewThreads"];
                let nodes = connection["nodes"]
                    .as_array()
                    .ok_or(tr("评审讨论响应无效。"))?;
                for node in nodes {
                    let comments = node["comments"]["nodes"]
                        .as_array()
                        .ok_or(tr("评论响应无效。"))?;
                    if node["comments"]["pageInfo"]["hasNextPage"] == true {
                        warnings.push(tf(
                            "{0} 的一条讨论仅加载前 100 条回复。",
                            &[("0", format!("{}", string(node, "path")))],
                        ));
                    }
                    discussion_bytes += comments
                        .iter()
                        .map(|c| c["body"].as_str().unwrap_or("").len())
                        .sum::<usize>();
                    if discussion_bytes > 8 * 1024 * 1024 {
                        return Err(tr("评审讨论超过 8 MiB，请在托管平台按讨论查看。").into());
                    }
                    threads.push(ReviewThread {
                        id: string(node, "id"),
                        reply_id: comments
                            .first()
                            .and_then(|c| c["databaseId"].as_u64())
                            .unwrap_or(0),
                        path: string(node, "path"),
                        resolved: node["isResolved"].as_bool().unwrap_or(false),
                        body: comments
                            .iter()
                            .map(|c| {
                                format!("{}: {}", string(&c["author"], "login"), string(c, "body"))
                            })
                            .collect::<Vec<_>>()
                            .join("\n\n"),
                    });
                }
                if connection["pageInfo"]["hasNextPage"] != true {
                    break;
                }
                let next = connection["pageInfo"]["endCursor"].clone();
                if next == cursor || !next.is_string() {
                    return Err(tr("评审讨论分页标记无效。").into());
                }
                cursor = next;
                if threads.len() >= 2000 {
                    return Err(tr("讨论数量超过单次加载上限，请缩小评审范围。").into());
                }
            }
        } else {
            for page in 1..=20 {
                let result = self.request(
                    "GET",
                    &format!("{endpoint}/discussions?per_page=100&page={page}"),
                    None,
                )?;
                let nodes = result.as_array().ok_or(tr("评审讨论响应无效。"))?;
                for node in nodes {
                    let notes = node["notes"].as_array().ok_or(tr("讨论评论响应无效。"))?;
                    let Some(first) = notes.first().filter(|n| n["resolvable"] == true) else {
                        continue;
                    };
                    discussion_bytes += notes
                        .iter()
                        .map(|n| n["body"].as_str().unwrap_or("").len())
                        .sum::<usize>();
                    if discussion_bytes > 8 * 1024 * 1024 {
                        return Err(tr("评审讨论超过 8 MiB，请在托管平台按讨论查看。").into());
                    }
                    threads.push(ReviewThread {
                        id: string(node, "id"),
                        reply_id: 0,
                        path: string(&first["position"], "new_path"),
                        resolved: first["resolved"].as_bool().unwrap_or(false),
                        body: notes
                            .iter()
                            .map(|n| {
                                format!(
                                    "{}: {}",
                                    string(&n["author"], "username"),
                                    string(n, "body")
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("\n\n"),
                    });
                }
                if nodes.len() < 100 {
                    break;
                }
                if page == 20 {
                    warnings.push(tr("讨论仅加载前 2000 条。").into());
                }
            }
        }
        Ok(PullDetail {
            warnings,
            review_status,
            checks,
            threads,
            pull,
            files,
            notes,
            base_sha: string(&data["diff_refs"], "base_sha"),
            start_sha: string(&data["diff_refs"], "start_sha"),
        })
    }
    fn gitlab_request_changes(&self, pull: &Pull) -> Result<()> {
        let response = self.graphql(
            "mutation($path:ID!,$iid:String!){mergeRequestRequestChanges(input:{projectPath:$path,iid:$iid}){errors mergeRequest{id}}}",
            json!({"path":self.account.project,"iid":pull.number.to_string()}),
        )?;
        let result = &response["mergeRequestRequestChanges"];
        if !result["errors"]
            .as_array()
            .is_some_and(|errors| errors.is_empty())
            || result["mergeRequest"]["id"].as_str().is_none()
        {
            return Err(tf(
                "GitLab 未确认请求修改：{0}",
                &[(
                    "0",
                    format!(
                        "{}",
                        result["errors"]
                            .to_string()
                            .replace(&self.token, "[redacted]")
                    ),
                )],
            ));
        }
        Ok(())
    }
    fn supports_draft_ids(&self) -> Result<bool> {
        let metadata = self.request("GET", "/version", None)?;
        let version = string(&metadata, "version");
        let mut parts = version.split('.');
        let major = parts.next().and_then(|part| part.parse::<u32>().ok());
        let minor = parts.next().and_then(|part| part.parse::<u32>().ok());
        Ok(major.zip(minor).is_some_and(|version| version >= (19, 7)))
    }
    pub fn write(&self, action: &HostingAction) -> Result<WriteOutcome> {
        let path = self.pulls_path()?;
        if let HostingAction::Create {
            title,
            body,
            head,
            base,
        } = action
        {
            if title.trim().is_empty() || head.is_empty() || base.is_empty() {
                return Err(tr("请填写标题、源分支和目标分支。").into());
            }
            let payload = if self.account.provider == Provider::GitHub {
                json!({"title":title,"body":body,"head":head,"base":base})
            } else {
                json!({"title":title,"description":body,"source_branch":head,"target_branch":base})
            };
            self.request("POST", &path, Some(payload))?;
            return Ok(WriteOutcome::default());
        }
        let (pull, body) = match action {
            HostingAction::Comment { pull, body }
            | HostingAction::ReviewBatch { pull, body, .. }
            | HostingAction::ThreadReply { pull, body, .. }
            | HostingAction::Review { pull, body, .. }
            | HostingAction::Inline { pull, body, .. } => (pull, body.as_str()),
            HostingAction::Merge { pull, .. }
            | HostingAction::State { pull, .. }
            | HostingAction::Rebase { pull }
            | HostingAction::ResolveThread { pull, .. } => (pull, ""),
            HostingAction::Create { .. } => unreachable!(),
        };
        let endpoint = format!("{path}/{}", pull.number);
        let fresh = Pull::parse(
            &self.request("GET", &endpoint, None)?,
            self.account.provider,
        );
        if fresh.head_sha.is_empty() || fresh.head_sha != pull.head_sha || fresh.base != pull.base {
            return Err(tr("PR 源提交或目标分支已变化，请刷新后重新审阅。").into());
        }
        match action {
            HostingAction::ReviewBatch {
                verdict, comments, ..
            } => {
                if !["APPROVE", "REQUEST_CHANGES", "COMMENT"].contains(&verdict.as_str())
                    || comments.is_empty()
                    || comments.len() > 100
                    || comments.iter().any(|comment| {
                        comment.body.trim().is_empty()
                            || comment.line == 0
                            || comment.path.is_empty()
                    })
                {
                    return Err(tr("评审草稿格式无效；每次最多提交 100 条代码评论。").into());
                }
                if verdict == "REQUEST_CHANGES" && body.trim().is_empty() {
                    return Err(tr("请求修改需要填写评审说明。").into());
                }
                if self.account.provider == Provider::GitHub {
                    let comments: Vec<_> = comments.iter().map(|comment| json!({"path":comment.path,"line":comment.line,"side":"RIGHT","body":comment.body})).collect();
                    self.request("POST", &format!("{endpoint}/reviews"), Some(json!({"commit_id":pull.head_sha,"event":verdict,"body":body,"comments":comments})))?;
                    return Ok(WriteOutcome::default());
                }
                let existing = self.request("GET", &format!("{endpoint}/draft_notes"), None)?;
                if !existing.as_array().is_some_and(|notes| notes.is_empty()) {
                    return Err(tr(
                        "该 MR 已存在服务端草稿，请先处理，避免重复提交或发布未审阅的草稿。",
                    )
                    .into());
                }
                let supports_ids = self.supports_draft_ids()?;
                let mut ids = Vec::new();
                for comment in comments {
                    let mut position = json!({"position_type":"text","base_sha":comment.base_sha,"start_sha":comment.start_sha,"head_sha":pull.head_sha,"old_path":comment.old_path,"new_path":comment.path,"new_line":comment.line});
                    if let Some(old_line) = comment.old_line {
                        position["old_line"] = json!(old_line);
                    }
                    let result = self.request("POST", &format!("{endpoint}/draft_notes"), Some(json!({"note":comment.body,"position":position}))).map_err(|error| tf("创建评审草稿未完成，已确认的草稿 ID：{ids}。请先检查服务端草稿；未自动重试。{error}", &[("ids", format!("{:?}", ids)), ("error", format!("{}", error))]))?;
                    ids.push(
                        result["id"]
                            .as_u64()
                            .ok_or(tr("服务未返回草稿 ID；请先检查服务端草稿。"))?,
                    );
                }
                let fresh = Pull::parse(&self.request("GET", &endpoint, None)?, Provider::GitLab);
                if fresh.head_sha != pull.head_sha || fresh.base != pull.base {
                    return Err(tf(
                        "代码已变化，尚未发布草稿 {ids}；请重新审阅并处理服务端草稿。",
                        &[("ids", format!("{:?}", ids))],
                    ));
                }
                if supports_ids {
                    self.request(
                        "POST",
                        &format!("{endpoint}/draft_notes/bulk_publish"),
                        Some(json!({"ids":ids,"note":body,"reviewer_state":"reviewed"})),
                    )
                    .map_err(|error| {
                        tf(
                            "评审发布结果未确认，请刷新后检查服务端，勿重复提交。{error}",
                            &[("error", format!("{}", error))],
                        )
                    })?;
                } else {
                    for (index, id) in ids.iter().enumerate() {
                        self.request("PUT", &format!("{endpoint}/draft_notes/{id}/publish"), None).map_err(|error| tf("已发布 {index} 条评论；草稿 {id} 的结果未确认，请检查服务端，勿重复提交。{error}", &[("index", format!("{}", index)), ("id", format!("{}", id)), ("error", format!("{}", error))]))?;
                    }
                    if !body.trim().is_empty() {
                        if let Err(error) = self.request(
                            "POST",
                            &format!("{endpoint}/notes"),
                            Some(json!({"body":body})),
                        ) {
                            return Ok(WriteOutcome {
                                warning: Some(tf(
                                    "代码评论已发布，评审说明的结果未确认，后续批准未执行。请刷新后检查。{error}",
                                    &[("error", format!("{}", error))],
                                )),
                            });
                        }
                    }
                }
                if verdict == "REQUEST_CHANGES" {
                    if let Err(error) = self.gitlab_request_changes(pull) {
                        return Ok(WriteOutcome {
                            warning: Some(tf(
                                "评论已发布，但请求修改状态未确认。请检查服务端后单独处理。{error}",
                                &[("error", format!("{}", error))],
                            )),
                        });
                    }
                }
                if verdict == "APPROVE" {
                    if let Err(error) = self.request(
                        "POST",
                        &format!("{endpoint}/approve"),
                        Some(json!({"sha":pull.head_sha})),
                    ) {
                        return Ok(WriteOutcome {
                            warning: Some(tf(
                                "代码评论已发布，但批准未完成；请刷新后单独批准。{error}",
                                &[("error", format!("{}", error))],
                            )),
                        });
                    }
                }
            }
            HostingAction::ThreadReply { id, reply_id, .. } => {
                if body.trim().is_empty() {
                    return Err(tr("回复不能为空。").into());
                }
                let destination = if self.account.provider == Provider::GitHub {
                    format!("{endpoint}/comments/{reply_id}/replies")
                } else {
                    format!("{endpoint}/discussions/{}/notes", encode(id))
                };
                self.request("POST", &destination, Some(json!({"body":body})))?;
            }
            HostingAction::ResolveThread { id, resolved, .. } => {
                if self.account.provider == Provider::GitHub {
                    let query = if *resolved {
                        "mutation($id:ID!){resolveReviewThread(input:{threadId:$id}){thread{id isResolved}}}"
                    } else {
                        "mutation($id:ID!){unresolveReviewThread(input:{threadId:$id}){thread{id isResolved}}}"
                    };
                    self.graphql(query, json!({"id":id}))?;
                } else {
                    self.request(
                        "PUT",
                        &format!("{endpoint}/discussions/{}", encode(id)),
                        Some(json!({"resolved":resolved})),
                    )?;
                }
            }
            HostingAction::Rebase { .. } => {
                if self.account.provider != Provider::GitLab {
                    return Err(tr("该操作仅用于 GitLab MR。").into());
                }
                self.request("PUT", &format!("{endpoint}/rebase"), Some(json!({})))?;
            }
            HostingAction::Comment { .. } => {
                if body.trim().is_empty() {
                    return Err(tr("评论不能为空。").into());
                }
                let destination = if self.account.provider == Provider::GitHub {
                    format!(
                        "{}/issues/{}/comments",
                        self.account.project_path()?,
                        pull.number
                    )
                } else {
                    format!("{endpoint}/notes")
                };
                self.request("POST", &destination, Some(json!({"body":body})))?;
            }
            HostingAction::Review { verdict, .. } => {
                if !["APPROVE", "REQUEST_CHANGES", "COMMENT"].contains(&verdict.as_str()) {
                    return Err(tr("评审类型无效。").into());
                }
                if self.account.provider == Provider::GitHub {
                    self.request(
                        "POST",
                        &format!("{endpoint}/reviews"),
                        Some(json!({"commit_id":pull.head_sha,"event":verdict,"body":body})),
                    )?;
                } else {
                    if verdict == "REQUEST_CHANGES" {
                        if body.trim().is_empty() {
                            return Err(tr("请求修改需要填写评审说明。").into());
                        }
                        self.request(
                            "POST",
                            &format!("{endpoint}/notes"),
                            Some(json!({"body":body})),
                        )?;
                        if let Err(error) = self.gitlab_request_changes(pull) {
                            return Ok(WriteOutcome {
                                warning: Some(tf(
                                    "评审说明已发布，但请求修改状态未确认。请检查服务端后单独处理。{error}",
                                    &[("error", format!("{}", error))],
                                )),
                            });
                        }
                        return Ok(WriteOutcome::default());
                    }
                    if !body.trim().is_empty() {
                        self.request(
                            "POST",
                            &format!("{endpoint}/notes"),
                            Some(json!({"body":body})),
                        )?;
                    }
                    if verdict == "APPROVE" {
                        self.request(
                            "POST",
                            &format!("{endpoint}/approve"),
                            Some(json!({"sha":pull.head_sha})),
                        )?;
                    }
                }
            }
            HostingAction::Inline {
                path: filename,
                old_path,
                line,
                old_line,
                base_sha,
                start_sha,
                ..
            } => {
                if body.trim().is_empty() || *line == 0 {
                    return Err(tr("请填写评论并选择新版本的代码行。").into());
                }
                if self.account.provider == Provider::GitHub {
                    self.request("POST",&format!("{endpoint}/comments"),Some(json!({"commit_id":pull.head_sha,"path":filename,"line":line,"side":"RIGHT","body":body})))?;
                } else {
                    let mut position = json!({"position_type":"text","base_sha":base_sha,"start_sha":start_sha,"head_sha":pull.head_sha,"old_path":old_path,"new_path":filename,"new_line":line});
                    if let Some(old_line) = old_line {
                        position["old_line"] = json!(old_line);
                    }
                    self.request(
                        "POST",
                        &format!("{endpoint}/discussions"),
                        Some(json!({"body":body,"position":position})),
                    )?;
                }
            }
            HostingAction::Merge { method, .. } => {
                if !["merge", "squash", "rebase"].contains(&method.as_str()) {
                    return Err(tr("合并方式无效。").into());
                }
                if self.account.provider == Provider::GitHub {
                    let result = self.request(
                        "PUT",
                        &format!("{endpoint}/merge"),
                        Some(json!({"sha":pull.head_sha,"merge_method":method})),
                    )?;
                    if result["merged"] != true {
                        return Err(tf(
                            "未完成合并：{0}",
                            &[("0", format!("{}", string(&result, "message")))],
                        ));
                    }
                } else {
                    if method == "rebase" {
                        return Err(tr(
                            "GitLab 的 Rebase 必须先单独执行并重新审阅，再按项目合并策略合并。",
                        )
                        .into());
                    }
                    self.request(
                        "PUT",
                        &format!("{endpoint}/merge"),
                        Some(json!({"sha":pull.head_sha,"squash":method == "squash"})),
                    )?;
                }
            }
            HostingAction::State { open, .. } => {
                let (method, payload) = if self.account.provider == Provider::GitHub {
                    (
                        "PATCH",
                        json!({"state":if *open { "open" } else { "closed" }}),
                    )
                } else {
                    (
                        "PUT",
                        json!({"state_event":if *open { "reopen" } else { "close" }}),
                    )
                };
                self.request(method, &endpoint, Some(payload))?;
            }
            HostingAction::Create { .. } => unreachable!(),
        }
        Ok(WriteOutcome::default())
    }
}
#[derive(Debug, Default)]
pub struct WriteOutcome {
    pub warning: Option<String>,
}
fn string(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or("").into()
}
#[derive(Clone, Debug)]
pub struct Pull {
    pub number: u64,
    pub title: String,
    pub body: String,
    pub author: String,
    pub head: String,
    pub base: String,
    pub head_sha: String,
    pub state: String,
}
impl Pull {
    fn parse(v: &Value, provider: Provider) -> Self {
        let github = provider == Provider::GitHub;
        Self {
            number: v[if github { "number" } else { "iid" }]
                .as_u64()
                .unwrap_or(0),
            title: string(v, "title"),
            body: string(v, if github { "body" } else { "description" }),
            author: if github {
                string(&v["user"], "login")
            } else {
                string(&v["author"], "username")
            },
            head: if github {
                string(&v["head"], "ref")
            } else {
                string(v, "source_branch")
            },
            base: if github {
                string(&v["base"], "ref")
            } else {
                string(v, "target_branch")
            },
            head_sha: if github {
                string(&v["head"], "sha")
            } else {
                string(v, "sha")
            },
            state: string(v, "state"),
        }
    }
}
#[derive(Clone, Debug)]
pub struct PullFile {
    pub path: String,
    pub old_path: String,
    pub patch: String,
}
#[derive(Clone, Debug)]
pub struct PullDetail {
    pub warnings: Vec<String>,
    pub review_status: String,
    pub checks: String,
    pub pull: Pull,
    pub files: Vec<PullFile>,
    pub notes: Vec<String>,
    pub base_sha: String,
    pub start_sha: String,
    pub threads: Vec<ReviewThread>,
}
#[derive(Clone, Debug)]
pub struct ReviewThread {
    pub id: String,
    pub reply_id: u64,
    pub body: String,
    pub path: String,
    pub resolved: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReviewComment {
    pub path: String,
    pub old_path: String,
    pub line: u32,
    #[serde(default)]
    pub old_line: Option<u32>,
    pub body: String,
    pub base_sha: String,
    pub start_sha: String,
}
pub fn review_old_line(patch: &str, selected_line: u32) -> Result<Option<u32>> {
    let mut old = 0;
    let mut new = 0;
    let mut remaining = 0;
    for line in patch.lines() {
        if line.starts_with("@@ ") {
            let mut parts = line.split_whitespace();
            let _ = parts.next();
            let left = parts.next().unwrap_or("").trim_start_matches('-');
            let right = parts.next().unwrap_or("").trim_start_matches('+');
            old = left
                .split(',')
                .next()
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(0);
            new = right
                .split(',')
                .next()
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(0);
            remaining = right
                .split(',')
                .nth(1)
                .map_or(1, |v| v.parse::<u32>().unwrap_or(0));
            continue;
        }
        if remaining == 0 {
            continue;
        }
        match line.as_bytes().first() {
            Some(b' ' | b'+') => {
                if new == selected_line {
                    return Ok(if line.starts_with(' ') {
                        Some(old)
                    } else {
                        None
                    });
                }
                new += 1;
                remaining -= 1;
                if line.starts_with(' ') {
                    old += 1;
                }
            }
            Some(b'-') => old += 1,
            _ => {}
        }
    }
    Err(tr("所选行不在当前 Diff 的新版本中，请在代码差异中选择有效行。").into())
}
pub fn review_draft_key(account: &Account, pull: &Pull) -> String {
    format!(
        "{:?}|{}|{}|{}|{}|{}",
        account.provider,
        account.api_url.trim_end_matches('/'),
        account.username,
        account.project,
        pull.number,
        pull.head_sha
    )
}
#[derive(Clone, Debug)]
pub enum HostingAction {
    ReviewBatch {
        pull: Pull,
        body: String,
        verdict: String,
        comments: Vec<ReviewComment>,
    },
    ThreadReply {
        pull: Pull,
        id: String,
        reply_id: u64,
        body: String,
    },
    ResolveThread {
        pull: Pull,
        id: String,
        resolved: bool,
    },
    Rebase {
        pull: Pull,
    },
    Create {
        title: String,
        body: String,
        head: String,
        base: String,
    },
    Comment {
        pull: Pull,
        body: String,
    },
    Review {
        pull: Pull,
        body: String,
        verdict: String,
    },
    Merge {
        pull: Pull,
        method: String,
    },
    State {
        pull: Pull,
        open: bool,
    },
    Inline {
        pull: Pull,
        body: String,
        path: String,
        old_path: String,
        line: u32,
        old_line: Option<u32>,
        base_sha: String,
        start_sha: String,
    },
}
