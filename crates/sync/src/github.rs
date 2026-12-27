//! The GitHub API, through `curl` (as the art backends call theirs; macOS
//! has it): signing in with the OAuth device flow, the account, creating
//! and finding repositories, sets among them (GraphQL: the repositories
//! with a `set.toml`, in one request) and collaborators and invitations.
//! The token goes to curl on stdin (`-K -`), never in its arguments.

use anyhow::{Context as _, anyhow, bail};
use serde_json::{Value, json};

use crate::kind::Kind;

const API: &str = "https://api.github.com";
/// What the app asks for: private repositories (create, push, invite).
pub const SCOPE: &str = "repo";
/// The "MTG AI Set Creator" OAuth App's client ID (under `fc-io`, Device
/// Flow on), the default for "Sign in with GitHub". Public, not a secret.
pub const CLIENT_ID: &str = "Ov23li1nv3q4Qf9BOCfZ";

/// A curl config line's value, quoted.
pub(crate) fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

/// One request: its status and its body as JSON (`Null` if none).
fn request(
    method: &str,
    url: &str,
    token: Option<&str>,
    body: Option<String>,
    form: bool,
) -> anyhow::Result<(u16, Value)> {
    use std::io::Write as _;
    let mut config = format!("url = {}\nrequest = {}\n", quote(url), quote(method));
    config.push_str("silent\nshow-error\nlocation\nmax-time = 30\n");
    config.push_str("header = \"Accept: application/vnd.github+json\"\n");
    config.push_str("header = \"X-GitHub-Api-Version: 2022-11-28\"\n");
    config.push_str("header = \"User-Agent: mtg-ai-set-creator\"\n");
    if let Some(token) = token {
        config.push_str(&format!("header = {}\n", quote(&format!("Authorization: Bearer {token}"))));
    }
    if let Some(body) = body {
        let kind = if form { "application/x-www-form-urlencoded" } else { "application/json" };
        config.push_str(&format!("header = \"Content-Type: {kind}\"\ndata-binary = {}\n", quote(&body)));
    }
    config.push_str("write-out = \"\\n%{http_code}\"\n");
    let mut child = card::platform::command("curl")
        .args(["-K", "-"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .context("couldn't run curl")?;
    child.stdin.take().expect("piped stdin").write_all(config.as_bytes())?;
    let output = child.wait_with_output()?;
    if !output.status.success() {
        bail!("couldn't reach GitHub: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let (body, code) = text.rsplit_once('\n').unwrap_or(("", text.as_ref()));
    let code: u16 = code.trim().parse().map_err(|_| anyhow!("GitHub sent no status"))?;
    let value = if body.trim().is_empty() { Value::Null } else { serde_json::from_str(body).unwrap_or(Value::Null) };
    Ok((code, value))
}

/// GitHub's error message in a response.
fn error(code: u16, value: &Value) -> anyhow::Error {
    let message = value["message"].as_str().unwrap_or("no message");
    let details: Vec<&str> =
        value["errors"].as_array().into_iter().flatten().filter_map(|error| error["message"].as_str()).collect();
    match code {
        401 => anyhow!("GitHub didn't accept the sign-in (sign in again): {message}"),
        _ if details.is_empty() => anyhow!("GitHub said {code}: {message}"),
        _ => anyhow!("GitHub said {code}: {message} ({})", details.join("; ")),
    }
}

fn api(method: &str, path: &str, token: &str, body: Option<Value>) -> anyhow::Result<(u16, Value)> {
    request(method, &format!("{API}{path}"), Some(token), body.map(|body| body.to_string()), false)
}

fn api_ok(method: &str, path: &str, token: &str, body: Option<Value>) -> anyhow::Result<Value> {
    let (code, value) = api(method, path, token, body)?;
    if !(200..300).contains(&code) {
        return Err(error(code, &value));
    }
    Ok(value)
}

/// A device flow's start: the code to type at `verification_uri`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

/// Starts signing in: the code to show and where to type it.
pub fn device_code(client_id: &str) -> anyhow::Result<DeviceCode> {
    let body = format!("client_id={}&scope={SCOPE}", form_value(client_id));
    let (code, value) = request("POST", "https://github.com/login/device/code", None, Some(body), true)?;
    parse_device_code(code, &value)
}

fn parse_device_code(code: u16, value: &Value) -> anyhow::Result<DeviceCode> {
    if let Some(error) = value["error"].as_str() {
        let hint = match error {
            "device_flow_disabled" => " (turn on Device Flow in the OAuth App's settings)",
            "incorrect_client_credentials" => " (the client ID isn't an OAuth App's)",
            _ => "",
        };
        bail!("GitHub: {}{hint}", value["error_description"].as_str().unwrap_or(error));
    }
    if code == 404 {
        bail!("GitHub doesn't know that OAuth App client ID: check it in Settings ▸ GitHub, or paste a token instead");
    }
    if code != 200 {
        bail!("GitHub said {code} when asked for a sign-in code");
    }
    let text = |key: &str| value[key].as_str().map(String::from).ok_or_else(|| anyhow!("GitHub sent no {key}"));
    Ok(DeviceCode {
        device_code: text("device_code")?,
        user_code: text("user_code")?,
        verification_uri: text("verification_uri")?,
        expires_in: value["expires_in"].as_u64().unwrap_or(900),
        interval: value["interval"].as_u64().unwrap_or(5),
    })
}

fn form_value(value: &str) -> String {
    value.chars().filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.')).collect()
}

/// Where signing in stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Poll {
    Token(String),
    /// Not yet typed in: ask again in `interval` seconds.
    Pending,
    /// Asked too often: wait 5 s longer.
    SlowDown,
    Expired,
    Denied,
}

/// Asks whether the code was typed in yet.
pub fn poll_token(client_id: &str, device_code: &str) -> anyhow::Result<Poll> {
    let body = format!(
        "client_id={}&device_code={}&grant_type=urn:ietf:params:oauth:grant-type:device_code",
        form_value(client_id),
        form_value(device_code)
    );
    let (_, value) = request("POST", "https://github.com/login/oauth/access_token", None, Some(body), true)?;
    parse_poll(&value)
}

fn parse_poll(value: &Value) -> anyhow::Result<Poll> {
    if let Some(token) = value["access_token"].as_str() {
        return Ok(Poll::Token(token.to_string()));
    }
    Ok(match value["error"].as_str() {
        Some("authorization_pending") => Poll::Pending,
        Some("slow_down") => Poll::SlowDown,
        Some("expired_token") => Poll::Expired,
        Some("access_denied") => Poll::Denied,
        Some(other) => bail!("GitHub: {}", value["error_description"].as_str().unwrap_or(other)),
        None => bail!("GitHub sent neither a token nor an error"),
    })
}

/// The signed-in account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct User {
    pub login: String,
    pub id: u64,
    pub name: Option<String>,
}

pub fn user(token: &str) -> anyhow::Result<User> {
    let value = api_ok("GET", "/user", token, None)?;
    Ok(User {
        login: value["login"].as_str().ok_or_else(|| anyhow!("GitHub sent no login"))?.to_string(),
        id: value["id"].as_u64().unwrap_or(0),
        name: value["name"].as_str().map(String::from).filter(|name| !name.trim().is_empty()),
    })
}

/// A repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoInfo {
    pub owner: String,
    pub name: String,
    pub private: bool,
    pub html_url: String,
    /// Whether the account may push to it.
    pub can_push: bool,
    /// Whether the account may invite people (admin).
    pub can_admin: bool,
}

impl RepoInfo {
    pub fn full_name(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }

    fn parse(value: &Value) -> anyhow::Result<Self> {
        let full = value["full_name"].as_str().ok_or_else(|| anyhow!("GitHub sent no repository name"))?;
        let (owner, name) = full.split_once('/').ok_or_else(|| anyhow!("odd repository name {full}"))?;
        Ok(Self {
            owner: owner.to_string(),
            name: name.to_string(),
            private: value["private"].as_bool().unwrap_or(true),
            html_url: value["html_url"].as_str().unwrap_or_default().to_string(),
            can_push: value["permissions"]["push"].as_bool().unwrap_or(false),
            can_admin: value["permissions"]["admin"].as_bool().unwrap_or(false),
        })
    }
}

/// A repository name GitHub takes, from a set's name: "Draft Night!" →
/// `draft-night`.
pub fn repo_name(set_name: &str) -> String {
    let mut name = String::new();
    for ch in set_name.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '.' || ch == '_' {
            name.push(ch.to_ascii_lowercase());
        } else if !name.ends_with('-') && !name.is_empty() {
            name.push('-');
        }
    }
    let name = name.trim_matches('-').to_string();
    if name.is_empty() { "mtg-set".into() } else { name }
}

/// What a repository the app creates says after the set's name in its
/// description; it marks invitations to sets, whose files can't be seen
/// before the invitation is accepted.
pub const SET_DESCRIPTION: &str = "a Magic set made with Card Set Creator (with AI integration)";

/// What [`SET_DESCRIPTION`] said before the app was renamed: the sets
/// shared until then still say it, and are still sets.
const OLD_SET_DESCRIPTIONS: [&str; 1] = ["a Magic set made with MTG AI Set Creator"];

/// Whether a repository's description says it holds a set.
fn says_set(description: &str) -> bool {
    std::iter::once(SET_DESCRIPTION).chain(OLD_SET_DESCRIPTIONS).any(|marker| description.contains(marker))
}

/// The description of the repository the app creates for a set.
pub fn set_description(set_name: &str) -> String {
    format!("{set_name} — {SET_DESCRIPTION}")
}

/// What the description of a shared collection's repository says, as
/// [`SET_DESCRIPTION`] of a set's.
pub const COLLECTION_DESCRIPTION: &str = "a Magic deck collection made with Card Set Creator (with AI integration)";
/// The same, before collections were called that.
const OLD_DESCRIPTION: &str = "a constructed Magic format made with Card Set Creator (with AI integration)";

/// The description of the repository the app creates for a set or collection
/// called `name`.
pub fn description(kind: Kind, name: &str) -> String {
    match kind {
        Kind::Set => set_description(name),
        Kind::Collection => format!("{name} — {COLLECTION_DESCRIPTION}"),
    }
}

/// What a repository's description says it holds.
fn says_kind(description: &str) -> Option<Kind> {
    match description {
        text if says_set(text) => Some(Kind::Set),
        text if [COLLECTION_DESCRIPTION, OLD_DESCRIPTION].iter().any(|said| text.contains(said)) => {
            Some(Kind::Collection)
        }
        _ => None,
    }
}

/// Creates a repository under the account.
pub fn create_repo(token: &str, name: &str, private: bool, description: &str) -> anyhow::Result<RepoInfo> {
    let body = json!({"name": name, "private": private, "description": description, "auto_init": false});
    let (code, value) = api("POST", "/user/repos", token, Some(body))?;
    if code == 422 {
        let taken = value.to_string().contains("already exists");
        if taken {
            bail!("You already have a repository named {name}: pick another name, or link that one");
        }
    }
    if !(200..300).contains(&code) {
        return Err(error(code, &value));
    }
    RepoInfo::parse(&value)
}

pub fn get_repo(token: &str, owner: &str, name: &str) -> anyhow::Result<RepoInfo> {
    let (code, value) = api("GET", &format!("/repos/{owner}/{name}"), token, None)?;
    if code == 404 {
        bail!("No repository {owner}/{name} that this account can see");
    }
    if code != 200 {
        return Err(error(code, &value));
    }
    RepoInfo::parse(&value)
}

/// A repository in "Open from GitHub…".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listing {
    pub owner: String,
    pub name: String,
    pub private: bool,
    pub description: String,
    /// When it last changed (ISO 8601).
    pub updated: String,
    /// A set (it has a `set.toml` at the top), a collection (a
    /// `format.toml`), or neither.
    pub kind: Option<Kind>,
}

/// The account's repositories (its own, and those it collaborates on),
/// newest first, each marked if it looks like a set.
pub fn list_repos(token: &str) -> anyhow::Result<Vec<Listing>> {
    let query = "query { viewer { repositories(first: 100, orderBy: {field: UPDATED_AT, direction: DESC}, \
                 affiliations: [OWNER, COLLABORATOR, ORGANIZATION_MEMBER]) { nodes { name owner { login } \
                 isPrivate description updatedAt object(expression: \"HEAD:set.toml\") { __typename } \
                 collection: object(expression: \"HEAD:collection.toml\") { __typename } \
                 format: object(expression: \"HEAD:format.toml\") { __typename } } } } }";
    let value = api_ok("POST", "/graphql", token, Some(json!({"query": query})))?;
    parse_listings(&value)
}

/// The account's sets (as [`list_repos`]): each repository's owner and
/// name, and the name and code its `set.toml` says. Those whose file
/// doesn't read, or says no code, are left out.
pub fn list_set_codes(token: &str) -> anyhow::Result<Vec<(String, String, String, String)>> {
    let query = "query { viewer { repositories(first: 100, orderBy: {field: UPDATED_AT, direction: DESC}, \
                 affiliations: [OWNER, COLLABORATOR, ORGANIZATION_MEMBER]) { nodes { name owner { login } \
                 object(expression: \"HEAD:set.toml\") { ... on Blob { text } } } } } }";
    parse_set_codes(&api_ok("POST", "/graphql", token, Some(json!({"query": query})))?)
}

fn parse_set_codes(value: &Value) -> anyhow::Result<Vec<(String, String, String, String)>> {
    if let Some(message) = value["errors"][0]["message"].as_str() {
        bail!("GitHub: {message}");
    }
    let nodes = value["data"]["viewer"]["repositories"]["nodes"].as_array();
    let nodes = nodes.ok_or_else(|| anyhow!("GitHub sent no repositories"))?;
    let set = |node: &Value| {
        let meta = card::SetMeta::from_toml(node["object"]["text"].as_str()?).ok()?;
        let text = |value: &Value| value.as_str().map(str::to_owned);
        let name = text(&node["name"])?;
        let code = Some(meta.code.trim().to_owned()).filter(|code| !code.is_empty())?;
        let title = if meta.name.trim().is_empty() { name.clone() } else { meta.name.trim().to_owned() };
        Some((text(&node["owner"]["login"])?, name, title, code))
    };
    Ok(nodes.iter().filter_map(set).collect())
}

/// What a repository's `node` of an answer holds.
fn kind_in(node: &Value) -> Option<Kind> {
    // One shared before `collection.toml` has only the other file.
    let collection = || ["collection", "format"].iter().any(|file| node[file].is_object());
    if node["object"].is_object() { Some(Kind::Set) } else { collection().then_some(Kind::Collection) }
}

/// What `owner/name` holds, by the files at its top.
pub fn repo_kind(token: &str, owner: &str, name: &str) -> anyhow::Result<Option<Kind>> {
    let query = "query($owner: String!, $name: String!) { repository(owner: $owner, name: $name) { \
                 object(expression: \"HEAD:set.toml\") { __typename } \
                 collection: object(expression: \"HEAD:collection.toml\") { __typename } \
                 format: object(expression: \"HEAD:format.toml\") { __typename } } }";
    let body = json!({"query": query, "variables": {"owner": owner, "name": name}});
    parse_repo_kind(&api_ok("POST", "/graphql", token, Some(body))?)
}

fn parse_repo_kind(value: &Value) -> anyhow::Result<Option<Kind>> {
    if let Some(message) = value["errors"][0]["message"].as_str() {
        bail!("GitHub: {message}");
    }
    Ok(kind_in(&value["data"]["repository"]))
}

fn parse_listings(value: &Value) -> anyhow::Result<Vec<Listing>> {
    if let Some(message) = value["errors"][0]["message"].as_str() {
        bail!("GitHub: {message}");
    }
    let nodes = value["data"]["viewer"]["repositories"]["nodes"]
        .as_array()
        .ok_or_else(|| anyhow!("GitHub sent no repositories"))?;
    Ok(nodes
        .iter()
        .map(|node| Listing {
            owner: node["owner"]["login"].as_str().unwrap_or_default().to_string(),
            name: node["name"].as_str().unwrap_or_default().to_string(),
            private: node["isPrivate"].as_bool().unwrap_or(false),
            description: node["description"].as_str().unwrap_or_default().to_string(),
            updated: node["updatedAt"].as_str().unwrap_or_default().to_string(),
            kind: kind_in(node),
        })
        .collect())
}

/// What inviting someone did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Invited {
    /// An invitation was sent; they accept it on GitHub or in the app.
    Sent,
    /// They could already push.
    AlreadyCollaborator,
}

pub fn invite(token: &str, owner: &str, name: &str, username: &str) -> anyhow::Result<Invited> {
    let username = username.trim().trim_start_matches('@');
    let path = format!("/repos/{owner}/{name}/collaborators/{username}");
    let (code, value) = api("PUT", &path, token, Some(json!({"permission": "push"})))?;
    match code {
        201 => Ok(Invited::Sent),
        204 => Ok(Invited::AlreadyCollaborator),
        404 => bail!("No GitHub user named {username} (or you can't invite people to {owner}/{name})"),
        _ => Err(error(code, &value)),
    }
}

/// The people who can push, by login.
pub fn collaborators(token: &str, owner: &str, name: &str) -> anyhow::Result<Vec<String>> {
    let value = api_ok("GET", &format!("/repos/{owner}/{name}/collaborators?per_page=100"), token, None)?;
    Ok(logins(&value, "login"))
}

/// An invitation not yet accepted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invitation {
    pub id: u64,
    /// Who was invited (sent), or to which repository (received).
    pub login: String,
    pub repo: String,
    pub inviter: String,
    /// What the repository says it holds ([`SET_DESCRIPTION`]):
    /// GitHub invites to any repository, and its `set.toml` can't be
    /// looked for until the invitation is accepted.
    pub kind: Option<Kind>,
}

fn parse_invitations(value: &Value) -> Vec<Invitation> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .map(|item| Invitation {
            id: item["id"].as_u64().unwrap_or(0),
            login: item["invitee"]["login"].as_str().unwrap_or_default().to_string(),
            repo: item["repository"]["full_name"].as_str().unwrap_or_default().to_string(),
            inviter: item["inviter"]["login"].as_str().unwrap_or_default().to_string(),
            kind: item["repository"]["description"].as_str().and_then(says_kind),
        })
        .collect()
}

/// The invitations to `owner/name` not yet accepted.
pub fn pending_invitations(token: &str, owner: &str, name: &str) -> anyhow::Result<Vec<Invitation>> {
    Ok(parse_invitations(&api_ok("GET", &format!("/repos/{owner}/{name}/invitations"), token, None)?))
}

/// Who has the repository: its collaborators and its pending
/// invitations, both asked at once (two requests side by side).
pub fn people(token: &str, owner: &str, name: &str) -> (anyhow::Result<Vec<String>>, anyhow::Result<Vec<Invitation>>) {
    std::thread::scope(|scope| {
        let pending = scope.spawn(|| pending_invitations(token, owner, name));
        let collaborators = collaborators(token, owner, name);
        let pending = pending.join().unwrap_or_else(|_| Err(anyhow::anyhow!("listing the invitations failed")));
        (collaborators, pending)
    })
}

/// A GitHub username as a person typed it: no spaces around, no `@`.
pub fn typed_login(typed: &str) -> String {
    typed.trim().trim_start_matches('@').to_string()
}

pub fn cancel_invitation(token: &str, owner: &str, name: &str, id: u64) -> anyhow::Result<()> {
    api_ok("DELETE", &format!("/repos/{owner}/{name}/invitations/{id}"), token, None).map(drop)
}

/// The invitations the account has received.
pub fn my_invitations(token: &str) -> anyhow::Result<Vec<Invitation>> {
    Ok(parse_invitations(&api_ok("GET", "/user/repository_invitations", token, None)?))
}

pub fn accept_invitation(token: &str, id: u64) -> anyhow::Result<()> {
    api_ok("PATCH", &format!("/user/repository_invitations/{id}"), token, None).map(drop)
}

fn logins(value: &Value, key: &str) -> Vec<String> {
    value.as_array().into_iter().flatten().filter_map(|item| item[key].as_str().map(String::from)).collect()
}

#[cfg(test)]
mod tests {

    #[test]
    fn typed_logins_lose_spaces_and_the_at() {
        assert_eq!(super::typed_login("  @anna "), "anna");
        assert_eq!(super::typed_login("anna-b"), "anna-b");
        assert_eq!(super::typed_login(" "), "");
    }
    use super::*;

    #[test]
    fn quotes_curl_config_values() {
        assert_eq!(quote(r#"{"a":"b\n"}"#), r#""{\"a\":\"b\\n\"}""#);
        assert_eq!(quote("x\ny"), "\"x\\ny\"");
    }

    #[test]
    fn names_repositories_after_sets() {
        assert_eq!(repo_name("Draft Night!"), "draft-night");
        assert_eq!(repo_name("  Æther  Revolt 2 "), "ther-revolt-2");
        assert_eq!(repo_name("!!!"), "mtg-set");
    }

    #[test]
    fn reads_the_device_flow() {
        let start = json!({"device_code": "dc", "user_code": "ABCD-1234", "verification_uri": "https://github.com/login/device", "expires_in": 899, "interval": 5});
        let code = parse_device_code(200, &start).unwrap();
        assert_eq!((code.user_code.as_str(), code.interval), ("ABCD-1234", 5));
        let disabled = json!({"error": "device_flow_disabled", "error_description": "Device Flow must be explicitly enabled for this App"});
        assert!(parse_device_code(400, &disabled).unwrap_err().to_string().contains("turn on Device Flow"));
        assert!(parse_device_code(404, &json!({})).unwrap_err().to_string().contains("client ID"));
        assert_eq!(parse_poll(&json!({"error": "authorization_pending"})).unwrap(), Poll::Pending);
        assert_eq!(parse_poll(&json!({"error": "slow_down"})).unwrap(), Poll::SlowDown);
        assert_eq!(
            parse_poll(&json!({"access_token": "gho_x", "scope": "repo"})).unwrap(),
            Poll::Token("gho_x".into())
        );
    }

    #[test]
    fn reads_repositories_and_invitations() {
        let graph = json!({"data": {"viewer": {"repositories": {"nodes": [
            {"name": "draft-night", "owner": {"login": "fc-io"}, "isPrivate": true, "description": null, "updatedAt": "2026-11-20T10:00:00Z", "object": {"__typename": "Blob"}},
            {"name": "dotfiles", "owner": {"login": "fc-io"}, "isPrivate": false, "description": "x", "updatedAt": "2026-11-19T10:00:00Z", "object": null},
            {"name": "nordic", "owner": {"login": "fc-io"}, "updatedAt": "2026-11-18T10:00:00Z", "object": null, "collection": {"__typename": "Blob"}}
        ]}}}});
        let repos = parse_listings(&graph).unwrap();
        let kinds: Vec<_> = repos.iter().map(|repo| repo.kind).collect();
        assert_eq!(kinds, [Some(Kind::Set), None, Some(Kind::Collection)]);
        let one = |repo: Value| parse_repo_kind(&json!({"data": {"repository": repo}})).unwrap();
        assert_eq!(one(json!({"object": null, "collection": {"__typename": "Blob"}})), Some(Kind::Collection));
        // From before collection.toml, by its files and by its description.
        let old = json!({"object": null, "collection": null, "format": {"__typename": "Blob"}});
        assert_eq!(one(old), Some(Kind::Collection));
        let old = "SWE — a constructed Magic format made with Card Set Creator (with AI integration)";
        assert_eq!(says_kind(old), Some(Kind::Collection));
        assert_eq!(one(json!({"object": {"__typename": "Blob"}, "collection": null})), Some(Kind::Set));
        assert_eq!(one(json!({"object": null, "collection": null})), None);
        assert_eq!(says_kind(&description(Kind::Collection, "SWE + NOR")), Some(Kind::Collection));
        assert_eq!(description(Kind::Set, "Draft Night"), set_description("Draft Night"));
        let invitations = json!([
            {"id": 7, "invitee": {"login": "anna"}, "inviter": {"login": "fc"}, "repository": {"full_name": "fc/draft-night", "description": set_description("Draft Night")}},
            {"id": 8, "invitee": {"login": "anna"}, "inviter": {"login": "bo"}, "repository": {"full_name": "bo/swipe", "description": null}}
        ]);
        // Shared before the rename, and after.
        assert!(says_set("Old Set — a Magic set made with MTG AI Set Creator"));
        assert!(says_set(&set_description("New Set")));
        assert!(!says_set("my dotfiles"));
        assert_eq!(
            parse_invitations(&invitations),
            [
                Invitation {
                    id: 7,
                    login: "anna".into(),
                    repo: "fc/draft-night".into(),
                    inviter: "fc".into(),
                    kind: Some(Kind::Set)
                },
                Invitation { id: 8, login: "anna".into(), repo: "bo/swipe".into(), inviter: "bo".into(), kind: None }
            ]
        );
        let repo = json!({"full_name": "fc/x", "private": true, "html_url": "https://github.com/fc/x", "permissions": {"push": true, "admin": false}});
        let repo = RepoInfo::parse(&repo).unwrap();
        assert!(repo.can_push && !repo.can_admin);
        assert_eq!(repo.full_name(), "fc/x");
    }
}
